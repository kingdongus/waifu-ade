//! Native controls for the supplied Hearth chat design; no preview transport or sample data.
use super::*;
use gpui::{Div, Role, Stateful};

// Match the Awake indicator, with its tint/glow prepared once rather than per render.
fn awake_sigil(repo: &std::path::Path) -> Option<Arc<gpui::RenderImage>> {
    static ICON: std::sync::OnceLock<Option<Arc<gpui::RenderImage>>> = std::sync::OnceLock::new();
    ICON.get_or_init(|| {
        let mut source = image::open(repo.join("app/assets/uber/ui/awake_sigil.png")).ok()?.into_rgba8();
        for p in source.pixels_mut() {
            p[0] = 0xf0;
            p[1] = 0xdf;
            p[2] = 0xc2;
        }
        let mut glow = image::imageops::blur(&source, 2.);
        image::imageops::overlay(&mut glow, &source, 0, 0);
        for p in glow.pixels_mut() {
            p.0.swap(0, 2);
        }
        Some(Arc::new(gpui::RenderImage::new(vec![image::Frame::new(glow)])))
    })
    .clone()
}

pub(super) fn control(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Stateful<Div> {
    let label = label.into();
    div()
        .id(id.into())
        .role(Role::Button)
        .aria_label(label.clone())
        .tab_index(0)
        .flex_none()
        .min_h(px(34.))
        .px(px(9.))
        .py(px(5.))
        .rounded(px(4.))
        .border_1()
        .border_color(hex(0x6a607b))
        .bg(hex(0x262233))
        .text_color(hex(0xe9e6f0))
        .text_size(px(13.))
        .font_family(UI_FONT)
        .cursor_pointer()
        .hover(|d| d.border_color(hex(0xeee0ad)).bg(hex(0x322d3d)))
        .focus(|d| d.border_color(hex(0xeee0ad)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(label)
}
impl ChatView {
    pub(super) fn sync_local_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
            match companion_state::chat_pins::draft(&companion_state::waifu_home(), &actor, &session) {
                Ok(Some(payload)) => match serde_json::from_str::<companion_state::workspace_view::SavedSession>(&payload) {
                    Ok(saved) => {
                        // An explicit workspace restore or freshly typed draft wins over older storage.
                        if self.draft(cx).is_empty() && self.attachments.is_empty() {
                            self.restore_session(&saved, window, cx);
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
        let saved = self.saved_session(self.term_info(cx).1.as_deref().unwrap_or(""), cx);
        let Ok(payload) = serde_json::to_string(&saved) else {
            return false;
        };
        if self.draft_saved.as_ref() == Some(&payload) {
            return true;
        }
        match companion_state::chat_pins::save_draft(&companion_state::waifu_home(), actor, session, &payload) {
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
    pub(crate) fn set_presentation(&mut self, uber: bool, reduced: bool, in_tab: bool, context: String, cx: &mut Context<Self>) {
        if self.uber != uber || self.reduced_motion != reduced || self.context != context || self.in_tab != in_tab {
            self.uber = uber;
            self.reduced_motion = reduced;
            self.context = context;
            self.in_tab = in_tab;
            cx.notify();
        }
    }

    pub(super) fn pick_images(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Attach images".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                let _ = this.update(cx, |v, cx| {
                    for path in paths {
                        if v.attachments.len() >= 4 {
                            v.error = Some("Up to four images per message.".into());
                            break;
                        }
                        let result = (|| -> Result<ImageAttachment, String> {
                            let image = image::open(&path).map_err(|e| e.to_string())?;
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
                            })
                        })();
                        match result {
                            Ok(a) => v.attachments.push(a),
                            Err(e) => v.error = Some(format!("Could not attach image: {e}")),
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }
    pub(super) fn sync_pins(&mut self, cx: &mut Context<Self>) {
        let (actor, spawn, ..) = self.term_info(cx);
        let scope = actor.zip(spawn).map(|(a, s)| (a, format!("{}:{s}", self.terminal)));
        if self.pin_scope == scope {
            return;
        }
        self.pins.clear();
        self.pin_items.clear();
        if let Some((actor, session)) = &scope {
            match companion_state::chat_pins::read(&companion_state::waifu_home(), actor, session) {
                Ok(pins) => {
                    self.pins = pins;
                    match companion_state::chat_pins::snapshots(&companion_state::waifu_home(), actor, session) {
                        Ok(items) => self.pin_items = items.into_iter().map(|i| (i.id.clone(), i)).collect(),
                        Err(e) => self.error = Some(format!("Could not load bookmark snapshots: {e}")),
                    }
                }
                Err(e) => self.error = Some(format!("Could not load bookmarks: {e}")),
            }
        }
        self.pin_scope = scope;
    }
    fn toggle_pin(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some((actor, session)) = &self.pin_scope else { return };
        let pinned = !self.pins.contains(id);
        let Some(item) = self.items.iter().find(|i| i.id == id).cloned().or_else(|| self.pin_items.get(id).cloned()) else {
            return;
        };
        match companion_state::chat_pins::save(&companion_state::waifu_home(), actor, session, &item, pinned) {
            Ok(()) => {
                if pinned {
                    self.pins.insert(id.into());
                    self.pin_items.insert(id.into(), item);
                } else {
                    self.pins.remove(id);
                    self.pin_items.remove(id);
                }
            }
            Err(e) => self.error = Some(format!("Could not save bookmark: {e}")),
        }
        cx.notify();
    }
    pub(super) fn message_actions(&self, item: &Item, cx: &mut Context<Self>) -> AnyElement {
        let focus =
            self.action_focus.borrow_mut().entry(item.id.clone()).or_insert_with(|| cx.focus_handle().tab_index(0).tab_stop(true)).clone();
        let (copy_id, pin_id, key_item) = (item.id.clone(), item.id.clone(), item.clone());
        let icon = |id: String, label: &'static str, path: &str| {
            control(id, "")
                .aria_label(label)
                .size(px(32.))
                .min_h(px(32.))
                .p(px(6.))
                .flex()
                .items_center()
                .justify_center()
                .border_0()
                .bg(gpui::transparent_black())
                .tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(label).build(w, cx))
                .child(img(self.repo.join(path)).size(px(20.)))
        };
        let pinned = self.pins.contains(&item.id);
        div()
            .h(px(36.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                icon(format!("copy-{}", item.id), "Copy", "app/assets/chat/assets/icons/copy_40.png")
                    .on_click(cx.listener(move |v, _, _, cx| v.copy(&copy_id, cx))),
            )
            .child(
                icon(
                    format!("pin-{}", item.id),
                    if pinned { "Unpin message" } else { "Pin message" },
                    "app/assets/chat/assets/icons/pin_40.png",
                )
                .track_focus(&focus)
                .when(pinned, |d| d.bg(hex(0x554660)))
                .on_click(cx.listener(move |v, _, _, cx| v.toggle_pin(&pin_id, cx))),
            )
            .child(
                icon(format!("key-item-{}", item.id), "Save to project Key Items", "app/assets/ui/key_items/assets/ui/key_items.png")
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(ChatEvent::KeyItems(Some(Box::new(key_item.clone())))))),
            )
            .into_any_element()
    }
    pub(super) fn header(&self, cid: &str, ch: &Character, alive: bool, cx: &mut Context<Self>) -> AnyElement {
        let narrow = self.size.0 <= 720.;
        let stack_actions = self.size.0 <= 540.;
        let status = if !alive {
            "Disconnected"
        } else if self.interrupting {
            "Stopping"
        } else {
            // A live session that has reported nothing yet is at rest.
            match companion_hub::world::Status::of(self.status_word(cx).as_deref(), false) {
                companion_hub::world::Status::Unknown => companion_hub::world::Status::Resting,
                known => known,
            }
            .label()
        };
        let context = self.context.clone();
        let identity = div()
            .flex_1()
            .min_w_0()
            .flex()
            .gap(px(12.))
            .items_center()
            .child(self.bordered_portrait(cid, ch, self.current_face(cx), if narrow { 40. } else { 78. }, !cx.reduce_motion()))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(8.))
                            .items_center()
                            .child(div().text_size(px(if narrow { 17. } else { 19. })).text_color(hex(0xe9e6f0)).child(ch.name.clone()))
                            .child(div().text_size(px(12.)).text_color(hex(0x91d3af)).child(status)),
                    )
                    .child(
                        div()
                            .id("chat-context")
                            .text_size(px(12.))
                            .text_color(hex(0xb4acc2))
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(context.clone()).build(w, cx))
                            .child(self.context.clone()),
                    ),
            );
        let actions = div()
            .flex()
            .flex_wrap()
            .gap(px(6.))
            .items_center()
            .flex_none()
            .child(
                control("chat-uber", "")
                    .aria_label(if self.uber { "Ubermode on · click to turn off" } else { "Ubermode off · click to turn on" })
                    .size(px(34.))
                    .p(px(4.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(self.uber, |d| d.bg(hex(0x542b3b)).border_color(hex(super::UBER_EDGE)))
                    .children(
                        awake_sigil(&self.repo).map(|icon| div().opacity(if self.uber { 1. } else { 0.4 }).child(img(icon).size(px(24.)))),
                    )
                    .tooltip({
                        let on = self.uber;
                        move |w, cx| {
                            gpui_component::tooltip::Tooltip::new(if on {
                                "Ubermode on · click to turn off"
                            } else {
                                "Ubermode off · click to turn on"
                            })
                            .build(w, cx)
                        }
                    })
                    .on_key_down(cx.listener(|_, event: &gpui::KeyDownEvent, _, cx| {
                        if !event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                            cx.emit(ChatEvent::Uber);
                            cx.stop_propagation();
                        }
                    }))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(ChatEvent::Uber))),
            )
            .child(
                crate::ui::icon_only(control("chat-jump", ""), crate::ui::ActionIcon::Locate, "Locate on its island")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(ChatEvent::Jump))),
            )
            .child(
                control("chat-detach", "⧉")
                    .aria_label(if self.in_tab { "Detach to Hub" } else { "Open in a tab" })
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(ChatEvent::Detach))),
            )
            .child(
                control("chat-minimize", "−").aria_label("Minimize chat").on_click(cx.listener(|_, _, _, cx| cx.emit(ChatEvent::Minimize))),
            )
            .child(control("chat-close", "×").aria_label("Close chat").on_click(cx.listener(|_, _, _, cx| cx.emit(ChatEvent::Close))));
        div()
            .flex_none()
            .flex()
            .when(stack_actions, |d| d.flex_col())
            .when(!stack_actions, |d| d.items_center())
            .gap(px(10.))
            .pb(px(10.))
            .border_b_1()
            .border_color(hex(0x484153))
            .on_mouse_down(MouseButton::Left, cx.listener(|_, ev: &gpui::MouseDownEvent, _, cx| cx.emit(ChatEvent::Drag(ev.position))))
            .child(identity)
            .child(actions)
            .into_any_element()
    }
    pub(super) fn pins_panel(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.pins_open {
            return None;
        }
        let mut entries: Vec<_> = self.pin_items.values().cloned().collect();
        entries.sort_by_key(|i| i.ts);
        Some(
            div()
                .id("chat-pins")
                .role(Role::Dialog)
                .tab_group()
                .on_key_down(cx.listener(|v, ev: &gpui::KeyDownEvent, w, cx| {
                    if ev.keystroke.key == "escape" {
                        v.pins_open = false;
                        w.focus(&v.pin_focus, cx);
                        cx.stop_propagation();
                        cx.notify();
                    }
                }))
                .aria_label("Pinned messages")
                .flex_none()
                .max_h(px(210.))
                .overflow_y_scroll()
                .bg(hex(0x221e30))
                .p(px(10.))
                .border_1()
                .border_color(hex(0x88798d))
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(control("chat-pins-close", "Close pinned messages").track_focus(&self.pins_close_focus).on_click(cx.listener(
                    |v, _, w, cx| {
                        v.pins_open = false;
                        w.focus(&v.pin_focus, cx);
                        cx.notify();
                    },
                )))
                .when(entries.is_empty(), |d| d.child("No pinned messages in the loaded history."))
                .children(entries.into_iter().map(|item| {
                    let id = item.id.clone();
                    control(format!("pinned-{}", id), item.text.chars().take(100).collect::<String>().replace('\n', " ")).on_click(
                        cx.listener(move |v, _, w, cx| {
                            if !v.items.iter().any(|i| i.id == id)
                                && let Some(item) = v.pin_items.get(&id).cloned()
                            {
                                v.items.push(item);
                                v.items.sort_by_key(|i| i.ts);
                                v.rows = None;
                            }
                            v.jump_message = Some(id.clone());
                            v.focus_message = Some(id.clone());
                            v.stick = false;
                            v.pins_open = false;
                            w.focus(&v.pin_focus, cx);
                            cx.notify();
                        }),
                    )
                }))
                .into_any_element(),
        )
    }
}
