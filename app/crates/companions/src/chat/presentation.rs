//! Native controls for the supplied Hearth chat design; no preview transport or sample data.
use super::*;
use gpui::{Div, Stateful};

/// A control of the chat: the flat button.
pub(super) fn control(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Stateful<Div> {
    // The keyboard reaches a chat's controls.
    crate::controls::flat(id, label).tab_index(0)
}
impl ChatView {
    pub(crate) fn sync_local_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (actor, spawn, ..) = self.term_info(cx);
        let scope = actor.zip(spawn).map(|(a, s)| (a, format!("{}:{s}", self.terminal)));
        if self.draft_scope == scope {
            return;
        }
        if self.draft_scope.is_some() {
            self.flush_draft(cx);
            self.set_draft("", window, cx);
            self.attachments.clear();
        }
        self.draft_scope = scope.clone();
        self.draft_saved = None;
        if let Some((actor, session)) = scope {
            match companion_state::chat_drafts::draft(&companion_state::waifu_home(), &actor, &session) {
                Ok(Some(payload)) => match serde_json::from_str::<companion_state::workspace_view::SavedSession>(&payload) {
                    Ok(saved) => {
                        // An explicit workspace restore or freshly typed draft wins over older storage.
                        if self.draft(cx).is_empty() && self.attachments.is_empty() {
                            self.restore_session(&saved, window, cx);
                        }
                        // What was queued for this session, in a chat closed since or before the app quit.
                        if self.queue.is_empty() && !saved.queue.is_empty() {
                            self.queue = saved.queue.clone();
                            self.queue_paused = saved.queue_paused;
                            self.queue_spawn = Some(saved.spawn.clone());
                        }
                        self.draft_saved = Some(payload);
                    }
                    Err(e) => self.error = Some(format!("Could not restore draft: {e}")),
                },
                Ok(None) => {}
                Err(e) => self.error = Some(format!("Could not restore draft: {e}")),
            }
        }
    }
    pub(crate) fn flush_draft(&mut self, cx: &mut Context<Self>) -> bool {
        let Some((actor, session)) = &self.draft_scope else {
            return true;
        };
        // Under the session's own key, with that session's spawn, also when another has taken the terminal
        // since (a chat kept out of view does not move to the new one until it is shown).
        let spawn = session.rsplit_once(':').map_or("", |(_, spawn)| spawn).to_owned();
        let saved = self.saved_session(&spawn, cx);
        let Ok(payload) = serde_json::to_string(&saved) else {
            return false;
        };
        if self.draft_saved.as_ref() == Some(&payload) {
            return true;
        }
        match companion_state::chat_drafts::save_draft(&companion_state::waifu_home(), actor, session, &payload) {
            Ok(()) => {
                self.draft_saved = Some(payload);
                true
            }
            Err(e) => {
                self.error = Some(format!("Could not save draft: {e}"));
                cx.notify();
                false
            }
        }
    }
    pub(crate) fn set_presentation(
        &mut self,
        uber: bool,
        reduced: bool,
        placement: ChatPlacement,
        context: String,
        cx: &mut Context<Self>,
    ) {
        if self.uber != uber || self.reduced_motion != reduced || self.context != context || self.placement != placement {
            self.uber = uber;
            self.reduced_motion = reduced;
            self.context = context;
            self.placement = placement;
            cx.notify();
        }
    }

    pub(super) fn pick_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Attach files".into()),
        });
        let scope = self.draft_scope.clone();
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                let _ = this.update_in(cx, |v, window, cx| {
                    if v.draft_scope == scope {
                        v.attach_files(&paths, window, cx);
                    }
                });
            }
        })
        .detach();
    }

    pub(super) fn attach_files(&mut self, paths: &[PathBuf], window: &mut Window, cx: &mut Context<Self>) {
        let original = self.draft(cx);
        let mut draft = original.clone();
        for path in paths {
            if !path.is_file() {
                self.error = Some(format!("Could not attach {}. Choose a file.", path.display()));
                continue;
            }
            if !image::ImageFormat::from_path(path).is_ok_and(|format| format.reading_enabled()) {
                crate::file_selection::append_reference(&mut draft, path);
                continue;
            }
            if self.attachments.len() >= companion_chat::text::MAX_IMAGES {
                self.error = Some(format!("Up to {} images per message.", companion_chat::text::MAX_IMAGES));
                continue;
            }
            let result = (|| -> Result<ImageAttachment, String> {
                let image = image::open(path).map_err(|e| e.to_string())?;
                let dir = companion_state::waifu_home().join("attachments/companion");
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                let name = format!("{}.png", uuid_v4());
                let target = dir.join(&name);
                image.save_with_format(&target, image::ImageFormat::Png).map_err(|e| e.to_string())?;
                Ok(ImageAttachment {
                    path: target.to_string_lossy().into(),
                    preview: format!("attachments/companion/{name}"),
                    width: Some(image.width()),
                    height: Some(image.height()),
                    number: None,
                })
            })();
            match result {
                // Named on a line of its own where the files dropped with it are, in the order they came.
                Ok(mut a) => {
                    let number = self.next_image_number();
                    a.number = Some(number);
                    self.attachments.push(a);
                    if !draft.is_empty() && !draft.ends_with('\n') {
                        draft.push('\n');
                    }
                    draft.push_str(&super::composer::image_ref(number));
                }
                Err(e) => self.error = Some(format!("Could not attach image: {e}")),
            }
        }
        if draft != original {
            self.set_draft(&draft, window, cx);
        }
        self.flush_draft(cx);
        self.focus_input(window, cx);
        cx.notify();
    }

    pub(super) fn message_actions(&self, item: &Item, cx: &mut Context<Self>) -> AnyElement {
        let focus =
            self.action_focus.borrow_mut().entry(item.id.clone()).or_insert_with(|| cx.focus_handle().tab_index(0).tab_stop(true)).clone();
        let copy_id = item.id.clone();
        let copy = control(format!("copy-{copy_id}"), "")
            .aria_label("Copy")
            .size(px(32.))
            .min_h(px(32.))
            .p(px(6.))
            .flex()
            .items_center()
            .justify_center()
            .border_0()
            .bg(gpui::transparent_black())
            .tooltip(|w, cx| gpui_component::tooltip::Tooltip::new("Copy").build(w, cx))
            .child(img(self.repo.join("app/assets/chat/assets/icons/copy_40.png")).size(px(20.)))
            .track_focus(&focus)
            .on_click(cx.listener(move |v, _, _, cx| v.copy(&copy_id, cx)));
        // A message of the user's can become a snippet: what was written, without the note on attached images.
        let save = (item.kind == ItemKind::You && item.sender.is_none()).then(|| {
            let text = item.text.split(companion_chat::text::IMAGE_NOTE).next().unwrap_or("").trim().to_string();
            control(format!("snippet-{}", item.id), "")
                .aria_label("Save as snippet")
                .size(px(32.))
                .min_h(px(32.))
                .flex()
                .items_center()
                .justify_center()
                .border_0()
                .bg(gpui::transparent_black())
                .text_size(px(crate::tokens::text::BODY))
                .text_color(hex(companion_chat::colors::DIM))
                .hover(|d| d.text_color(hex(companion_chat::colors::TEXT)))
                .tooltip(|w, cx| gpui_component::tooltip::Tooltip::new("Save as snippet").build(w, cx))
                .children(crate::probe::mark(&format!("snippet-{}", item.id)))
                .child("{ }")
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(ChatEvent::SaveSnippet(text.clone()))))
        });
        div().h(px(36.)).flex_none().flex().items_center().child(copy).children(save).into_any_element()
    }
    pub(super) fn header(&self, cid: &str, ch: &Character, alive: bool, cx: &mut Context<Self>) -> AnyElement {
        let narrow = self.size.0 <= 720.;
        let stack_actions = self.size.0 <= 540.;
        let status = if !alive {
            "Disconnected"
        } else if self.interrupting {
            "Stopping"
        } else {
            companion_hub::world::Status::of(self.status_word(cx).as_deref(), false).label()
        };
        let context = self.context.clone();
        let identity = div()
            .flex_1()
            .min_w_0()
            .flex()
            .gap(px(crate::tokens::space::M))
            .items_center()
            .when(self.placement == ChatPlacement::SpawnedBesideParent, |row| {
                let label = "Back to spawned waifus";
                row.child(
                    crate::controls::hint(control("lineage-back", "←").size(px(32.)).px(px(0.)).aria_label(label), label)
                        .relative()
                        .children(crate::probe::mark("lineage-back"))
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(ChatEvent::Close))),
                )
            })
            .child(self.bordered_portrait(cid, ch, self.current_face(cx), if narrow { 40. } else { 78. }, !cx.reduce_motion(), true))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(crate::tokens::space::XS))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(crate::tokens::space::S))
                            .items_center()
                            .child(div().text_size(px(crate::tokens::text::SECTION)).text_color(hex(0xe9e6f0)).child(ch.name.clone()))
                            .child(div().text_size(px(crate::tokens::text::BODY)).text_color(hex(0x91d3af)).child(status)),
                    )
                    .child(
                        div()
                            .id("chat-context")
                            .text_size(px(crate::tokens::text::BODY))
                            .text_color(hex(0xb4acc2))
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(context.clone()).build(w, cx))
                            .child(self.context.clone()),
                    )
                    // Its routines: the next run, and a pause for the rest of today.
                    .children(self.routine_line.clone().map(|line| {
                        let paused = line.paused;
                        div()
                            .flex()
                            .items_center()
                            .gap(px(crate::tokens::space::S))
                            .text_size(px(crate::tokens::text::BODY))
                            .text_color(hex(0xb4acc2))
                            .min_w_0()
                            .child(div().min_w_0().whitespace_nowrap().overflow_hidden().child(if paused {
                                format!("◷ {} · paused until tomorrow", line.text)
                            } else {
                                format!("◷ {}", line.text)
                            }))
                            .child(
                                div()
                                    .id("chat-routines-pause")
                                    .flex_none()
                                    .cursor_pointer()
                                    .text_color(hex(0xe8c46a))
                                    .hover(|d| d.underline())
                                    .relative()
                                    .children(crate::probe::mark("chat-routines-pause"))
                                    .child(if paused { "Resume" } else { "Pause until tomorrow" })
                                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(ChatEvent::PauseRoutines(!paused)))),
                            )
                    })),
            );
        // In a window, the buttons stand at the top right, where the folded bar has them: folding and unfolding
        // do not move them from under the pointer.
        let pinned_top = self.placement == ChatPlacement::Floating && !stack_actions;
        // A remote waifu is locked and dismissed on its own Mac.
        let remote = self.terminal.contains('/');
        let locked = self.locked(cx);
        let actions = div()
            .flex()
            .flex_wrap()
            .gap(px(crate::tokens::space::S))
            .items_center()
            .flex_none()
            .child(
                crate::ui::icon_only(control("chat-jump", ""), crate::ui::ActionIcon::Locate, "Locate on its island")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(ChatEvent::Jump))),
            )
            .child(
                crate::ui::uber_button("chat-uber", &self.repo, self.uber)
                    .tab_index(0)
                    .on_key_down(cx.listener(|_, event: &gpui::KeyDownEvent, _, cx| {
                        if !event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                            cx.emit(ChatEvent::Uber);
                            cx.stop_propagation();
                        }
                    }))
                    // Enter and Space act as they go down: not again as they come up.
                    .on_click(cx.listener(|_, ev: &gpui::ClickEvent, _, cx| {
                        if !ev.is_keyboard() {
                            cx.emit(ChatEvent::Uber)
                        }
                    })),
            )
            .when(!remote, |row| {
                row.child(
                    crate::ui::lock_button(control("chat-lock", ""), locked)
                        .relative()
                        .children(crate::probe::mark("chat-lock"))
                        .on_click(cx.listener(move |_, _, _, cx| cx.emit(ChatEvent::Lock(!locked)))),
                )
                .child({
                    let button = crate::ui::dismiss_button(control("chat-dismiss", ""), locked)
                        .relative()
                        .children(crate::probe::mark("chat-dismiss"));
                    if locked { button } else { button.on_click(cx.listener(|_, _, _, cx| cx.emit(ChatEvent::Dismiss))) }
                })
            })
            .child(
                control("chat-detach", "⧉")
                    .aria_label(if self.placement != ChatPlacement::Floating { "Detach to Hub" } else { "Open in a tab" })
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(ChatEvent::Detach))),
            )
            .child(
                crate::controls::hint(control("chat-minimize", "−").aria_label("Minimize chat"), "Minimize")
                    .relative()
                    .children(crate::probe::mark("chat-minimize"))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(ChatEvent::Minimize))),
            )
            .child(
                crate::controls::hint(control("chat-close", "×").aria_label("Close chat"), "Close")
                    .relative()
                    .children(crate::probe::mark("chat-close"))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(ChatEvent::Close))),
            );
        div()
            .flex_none()
            .flex()
            .when(stack_actions, |d| d.flex_col())
            .when(!stack_actions && !pinned_top, |d| d.items_center())
            .when(pinned_top, |d| d.items_start())
            .gap(px(crate::tokens::space::S))
            .pb(px(10.))
            .border_b_1()
            .border_color(hex(0x484153))
            .on_mouse_down(MouseButton::Left, cx.listener(|_, ev: &gpui::MouseDownEvent, _, cx| cx.emit(ChatEvent::Drag(ev.position))))
            .child(identity)
            .child(actions)
            .into_any_element()
    }
}
