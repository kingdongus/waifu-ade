use super::*;
use crate::{GOLD, ui::portrait_path};
use gpui::{Div, Stateful, img};
use gpui_component::{input::Input, text::TextView};

pub(crate) fn icon(repo: &std::path::Path, size: u32) -> AnyElement {
    // A 2× export stays crisp on retina while drawing at its specified logical size.
    img(repo.join(format!("app/assets/ui/memories/assets/icons/memories_{size}@2x.png"))).size(px(size as f32)).into_any_element()
}
fn count_label(count: usize) -> String {
    format!("{count} {}", if count == 1 { "memory" } else { "memories" })
}
fn heading(m: &Memory) -> String {
    if !m.title.trim().is_empty() {
        return m.title.clone();
    }
    m.body.lines().map(str::trim).find(|s| !s.is_empty()).unwrap_or("Untitled memory").chars().take(120).collect()
}
fn date(m: &Memory) -> Option<String> {
    let time = if m.updated > 0 { m.updated } else { m.created };
    (time > 0).then(|| companion_chat::time::turn_label(time, crate::chat::now_ms(), companion_chat::time::local_utc_offset_min()))
}
fn verification(m: &Memory) -> Div {
    let unverified = m.status == "proposed";
    let label = if unverified {
        "◇ Unverified"
    } else if m.author == "agent" {
        "✓ Auto-verified"
    } else {
        "✓ Verified"
    };
    div()
        .flex_none()
        .px(px(7.))
        .py(px(3.))
        .rounded(px(4.))
        .border_1()
        .border_color(hex(if unverified { 0xd9ad64 } else { 0x496355 }))
        .bg(hex(if unverified { 0x403226 } else { 0x25372f }))
        .text_size(px(crate::tokens::text::BODY))
        .text_color(hex(if unverified { 0xffd893 } else { 0xadd7bd }))
        .child(label)
}
fn row(id: String, selected: bool) -> Stateful<Div> {
    div()
        .id(id)
        .focusable()
        .tab_index(0)
        .role(gpui::Role::Button)
        .aria_selected(selected)
        .w_full()
        .min_h(px(64.))
        .flex_none()
        .px(px(12.))
        .py(px(9.))
        .flex()
        .items_center()
        .gap(px(crate::tokens::space::M))
        .border_1()
        .border_color(hex(if selected { 0xe3d7a3 } else { 0x484154 }))
        .bg(hex(if selected { 0x363a32 } else { 0x211f30 }))
        .hover(|s| s.bg(hex(0x35313b)))
        .focus_visible(|s| s.border_2().border_color(hex(0xeee9dd)))
        .cursor_pointer()
}
impl MemoryView {
    fn actor_name(&self, id: &str) -> String {
        self.roster.characters.get(id).map(|c| c.name.clone()).unwrap_or_else(|| "Unavailable waifu".into())
    }
    fn portrait(&self, id: &str, size: f32) -> AnyElement {
        img(portrait_path(&self.repo, id, "idle", false)).size(px(size)).flex_none().object_fit(gpui::ObjectFit::Cover).into_any_element()
    }
    fn ordered(&self, id: &str) -> Vec<Memory> {
        let mut rows = self.entries.get(id).cloned().unwrap_or_default();
        if rows.iter().any(|m| m.updated > 0 || m.created > 0) {
            rows.sort_by(|a, b| {
                let a = if a.updated > 0 { a.updated } else { a.created };
                let b = if b.updated > 0 { b.updated } else { b.created };
                if self.oldest { a.cmp(&b) } else { b.cmp(&a) }
            });
        }
        rows
    }
    fn choose(&mut self, id: &str, cx: &mut Context<Self>) {
        self.character = id.into();
        self.default_project = None;
        self.selected = None;
        self.narrow_list = true;
        self.narrow_roster = false;
        self.search_detail = false;
        cx.notify();
    }
    fn open_memory(&mut self, m: &Memory, global: bool, w: &mut Window, cx: &mut Context<Self>) {
        self.return_focus = w.focused(cx);
        self.selected = Some((m.character.clone(), m.id.clone()));
        self.search_detail = global;
        if !global {
            self.snapshot = self.ordered(&m.character).iter().map(|m| m.id.clone()).collect();
        }
        self.detail_scroll.set_offset(gpui::point(px(0.), px(0.)));
        cx.notify();
    }
    fn back(&mut self, cx: &mut Context<Self>) {
        self.selected = None;
        self.restore_focus = self.return_focus.take();
        cx.notify();
    }
    fn owner(&self, id: &str) -> Div {
        let count = self.entries.get(id).map_or(0, Vec::len);
        let pending = self.entries.get(id).map_or(0, |rows| rows.iter().filter(|m| m.status == "proposed").count());
        div()
            .flex()
            .items_center()
            .gap(px(crate::tokens::space::M))
            .pb(px(12.))
            .border_b_1()
            .border_color(hex(0x484154))
            .child(self.portrait(id, if self.width < 760. { 36. } else { 48. }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .font_family(crate::tokens::HEADING_FONT)
                            .text_size(px(if self.width < 760. { crate::tokens::text::SECTION } else { crate::tokens::text::PANEL }))
                            .text_color(hex(GOLD))
                            .child(self.actor_name(id)),
                    )
                    .child(div().text_size(px(crate::tokens::text::BODY)).text_color(hex(DIM)).child(format!(
                        "Personal memories · {}{}",
                        count_label(count),
                        if pending > 0 { format!(" · {pending} unverified") } else { String::new() }
                    ))),
            )
    }
    pub(super) fn browser(&mut self, _w: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let query = self.query.read(cx).value().trim().to_lowercase();
        let global = !query.is_empty();
        let actor_query = self.actor_query.read(cx).value().trim().to_lowercase();
        let mut actors: Vec<_> = self.roster.characters.iter().map(|(id, c)| (id.clone(), c.name.clone())).collect();
        actors.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()).then(a.0.cmp(&b.0)));
        let narrow = self.width < 760.;
        let show_content = (self.narrow_list || global) && !self.narrow_roster;
        let mut root = div()
            .size_full()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(crate::tokens::space::M))
            .text_color(hex(TEXT))
            .child(Input::new(&self.query).aria_label("Search memories across all waifus").cleanable(true));
        if let Some(error) = &self.error {
            root = root.child(div().text_color(hex(crate::tokens::ERROR)).child(error.clone()));
        }
        let mut roster = div()
            .flex()
            .flex_col()
            .gap(px(crate::tokens::space::S))
            .min_h_0()
            .h_full()
            .child(div().flex().items_center().text_color(hex(GOLD)).child(format!("Waifus · {}", actors.len())).child(crate::ui::info(
                "memories-about",
                "Memories stay with their waifu. Only verified, relevant memories enter new sessions.",
            )))
            .child(Input::new(&self.actor_query).aria_label("Search waifus").cleanable(true));
        let mut list = div()
            .id("memory-actors")
            .track_scroll(&self.roster_scroll)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(crate::tokens::space::XS));
        for (id, name) in actors.iter().filter(|(_, name)| name.to_lowercase().contains(&actor_query)) {
            let count = if self.loading {
                "Loading…".into()
            } else if self.failures.contains_key(id) {
                "Could not load memories".into()
            } else {
                count_label(self.entries.get(id).map_or(0, Vec::len))
            };
            let click = id.clone();
            let key = id.clone();
            list = list.child(
                self.nav
                    .attach(
                        crate::keynav::FREE,
                        &format!("memory-actor-{id}"),
                        row(format!("memory-actor-{id}"), self.character == *id).relative(),
                        cx,
                    )
                    .aria_label(format!("{name}, {count}"))
                    .child(self.portrait(id, 40.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .font_family(crate::tokens::HEADING_FONT)
                                    .text_size(px(crate::tokens::text::SECTION))
                                    .text_color(hex(GOLD))
                                    .child(name.clone()),
                            )
                            .child(div().text_size(px(crate::tokens::text::BODY)).text_color(hex(DIM)).child(count)),
                    )
                    .on_click(cx.listener(move |v, ev: &gpui::ClickEvent, _, cx| {
                        if !ev.is_keyboard() {
                            v.choose(&click, cx)
                        }
                    }))
                    .on_key_down(cx.listener(move |v, e: &gpui::KeyDownEvent, _, cx| {
                        if matches!(e.keystroke.key.as_str(), "enter" | "space") {
                            v.choose(&key, cx);
                            cx.stop_propagation();
                        }
                    })),
            );
        }
        roster = roster.child(list);
        let owner = self.selected.as_ref().map(|(c, _)| c.clone()).unwrap_or_else(|| self.character.clone());
        let mut content = div().flex().flex_col().min_h_0().h_full().gap(px(crate::tokens::space::M));
        if narrow && show_content && self.selected.is_none() {
            content = content.child(self.button("memory-back-actors".into(), "← Back to waifus".into(), cx).on_click(cx.listener(
                |v, _, _, cx| {
                    v.narrow_roster = true;
                    v.selected = None;
                    cx.notify();
                },
            )));
        }
        if self.selected.is_some() || !global && !owner.is_empty() {
            content = content.child(self.owner(&owner));
        }
        if self.loading {
            content = content.child(div().text_color(hex(DIM)).child("Loading memories…"));
        }
        if !self.failures.is_empty() && (global || self.failures.contains_key(&owner)) {
            content = content
                .child(
                    div().text_color(hex(crate::tokens::ERROR)).child(
                        self.failures
                            .get(&owner)
                            .cloned()
                            .unwrap_or_else(|| "Some waifus could not be loaded. Search results may be incomplete.".into()),
                    ),
                )
                .child(self.button("memory-retry".into(), "Retry".into(), cx).on_click(cx.listener(|v, _, _, cx| v.reload(cx))));
        }
        if let Some((actor, id)) = self.selected.clone() {
            content = content.child(
                self.button(
                    "memory-back".into(),
                    if self.search_detail { "← Back to results".into() } else { "← Back to all memories".into() },
                    cx,
                )
                .on_click(cx.listener(|v, _, _, cx| v.back(cx))),
            );
            let m = self.entries.get(&actor).and_then(|rows| rows.iter().find(|m| m.id == id)).cloned();
            let actions = m.as_ref().map(|m| self.actions(m, cx));
            let mut detail = div().id("memory-detail-scroll").track_scroll(&self.detail_scroll).flex_1().min_h_0().overflow_y_scroll();
            if let Some(m) = m {
                let body = div()
                    .max_w(px(760.))
                    .p(px(if narrow { 12. } else { 24. }))
                    .flex()
                    .flex_col()
                    .gap(px(if narrow { crate::tokens::space::S } else { crate::tokens::space::L }))
                    .child(
                        div()
                            .font_family(crate::tokens::HEADING_FONT)
                            .text_size(px(crate::tokens::text::PANEL))
                            .text_color(hex(GOLD))
                            .child(heading(&m)),
                    )
                    .child(div().flex().flex_wrap().items_center().gap(px(crate::tokens::space::S)).child(verification(&m)).child(
                        div().text_size(px(crate::tokens::text::BODY)).text_color(hex(DIM)).child(format!(
                            "{}{}",
                            self.actor_name(&actor),
                            date(&m).map(|d| format!(" · {d}")).unwrap_or_default()
                        )),
                    ))
                    .child(
                        div()
                            .border_t_1()
                            .border_color(hex(0x484154))
                            .pt(px(16.))
                            .text_size(px(crate::tokens::text::SECTION))
                            .line_height(gpui::relative(1.6))
                            .child(
                                TextView::markdown(gpui::SharedString::from(format!("memory-body-{actor}-{id}")), m.body.clone())
                                    .selectable(true),
                            ),
                    );
                detail = detail.child(body);
            } else if !self.loading {
                detail = detail.child("This memory is unavailable. Return to the list or refresh.");
            }
            content = content.child(detail).children(actions);
            if !self.search_detail
                && let Some(index) = self.snapshot.iter().position(|i| i == &id)
            {
                let mut nav = div().flex().justify_between().gap(px(crate::tokens::space::M));
                for (label, next) in
                    [("← Previous", index.checked_sub(1)), ("Next →", (index + 1 < self.snapshot.len()).then_some(index + 1))]
                {
                    let target = next.and_then(|i| self.snapshot.get(i)).cloned();
                    let actor = actor.clone();
                    // At either end of the list the button leads nowhere: not a place for the keyboard.
                    let nav_button = if target.is_some() {
                        self.button(format!("memory-nav-{label}"), label.into(), cx)
                    } else {
                        button(format!("memory-nav-{label}"), label.into())
                    };
                    nav = nav.child(
                        nav_button
                            .opacity(if target.is_some() { 1. } else { 0.4 })
                            .tab_index(if target.is_some() { 0 } else { -1 })
                            .aria_description(if target.is_some() {
                                "Navigate this waifu’s memories"
                            } else {
                                "Unavailable at the boundary of this list"
                            })
                            .on_click(cx.listener(move |v, _, _, cx| {
                                if let Some(id) = &target {
                                    v.selected = Some((actor.clone(), id.clone()));
                                    v.detail_scroll.set_offset(gpui::point(px(0.), px(0.)));
                                    cx.notify();
                                }
                            })),
                    );
                }
                content = content.child(nav);
            }
        } else {
            let mut rows = if global {
                let mut rows: Vec<_> = self
                    .entries
                    .values()
                    .flatten()
                    .filter(|m| format!("{} {}", m.title, m.body).to_lowercase().contains(&query))
                    .cloned()
                    .collect();
                rows.sort_by(|a, b| b.updated.cmp(&a.updated).then(a.character.cmp(&b.character)).then(a.id.cmp(&b.id)));
                rows
            } else {
                self.ordered(&self.character)
            };
            if global {
                content = content.child(
                    div()
                        .font_family(crate::tokens::HEADING_FONT)
                        .text_size(px(crate::tokens::text::PANEL))
                        .text_color(hex(GOLD))
                        .child(format!("Search results · {}", rows.len())),
                );
            } else if self.character.is_empty() {
                content = content.child("Choose a waifu to explore their memories.");
            } else if !self.roster.characters.contains_key(&self.character) {
                content = content.child("This waifu is unavailable. Choose another waifu from the roster.");
            } else {
                let mut tools = div()
                    .flex()
                    .flex_wrap()
                    .gap(px(crate::tokens::space::S))
                    .child(self.button("memory-new".into(), "New memory".into(), cx).on_click(cx.listener(|v, _, w, cx| {
                        let mut m = memories::draft(&v.character);
                        m.project = v.default_project.clone();
                        v.edit(m, w, cx);
                    })))
                    .child(self.button("memory-refresh".into(), "Refresh".into(), cx).on_click(cx.listener(|v, _, _, cx| v.reload(cx))));
                if rows.iter().any(|m| date(m).is_some()) {
                    tools = tools.child(
                        self.button("memory-sort".into(), if self.oldest { "Oldest first".into() } else { "Latest first".into() }, cx)
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.oldest = !v.oldest;
                                cx.notify();
                            })),
                    );
                }
                content = content.child(tools);
            }
            let scroll =
                if global { self.search_scroll.clone() } else { self.list_scroll.entry(self.character.clone()).or_default().clone() };
            let mut items = div()
                .id("memory-list-scroll")
                .track_scroll(&scroll)
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(px(crate::tokens::space::XS));
            if rows.is_empty()
                && !self.loading
                && (global || self.roster.characters.contains_key(&self.character))
                && !self.failures.contains_key(&owner)
            {
                items =
                    items.child(if global { companion_hub::copy::no_match("memories", "search") } else { "No memories yet.".to_string() });
            }
            for m in rows.drain(..) {
                let click = m.clone();
                let key = m.clone();
                let row_id = format!("memory-row-{}-{}", m.character, m.id);
                let mut r = self.nav.attach(crate::keynav::FREE, &row_id, row(row_id.clone(), false).relative(), cx).aria_label(format!(
                    "{} · {}",
                    heading(&m),
                    self.actor_name(&m.character)
                ));
                if global {
                    r = r.child(self.portrait(&m.character, 40.));
                }
                let mut text = div().flex_1().min_w_0().flex().flex_col().gap(px(crate::tokens::space::XS)).child(
                    div()
                        .font_family(crate::tokens::HEADING_FONT)
                        .text_size(px(crate::tokens::text::SECTION))
                        .text_color(hex(GOLD))
                        .child(heading(&m)),
                );
                if global {
                    text = text
                        .child(div().text_size(px(crate::tokens::text::BODY)).text_color(hex(DIM)).child(self.actor_name(&m.character)));
                }
                if let Some(date) = date(&m) {
                    text = text.child(div().text_size(px(crate::tokens::text::BODY)).text_color(hex(DIM)).child(date));
                }
                items = items.child(
                    r.child(text)
                        .child(verification(&m))
                        .child("›")
                        .on_click(cx.listener(move |v, ev: &gpui::ClickEvent, w, cx| {
                            if !ev.is_keyboard() {
                                v.open_memory(&click, global, w, cx)
                            }
                        }))
                        .on_key_down(cx.listener(move |v, e: &gpui::KeyDownEvent, w, cx| {
                            if matches!(e.keystroke.key.as_str(), "enter" | "space") {
                                v.open_memory(&key, global, w, cx);
                                cx.stop_propagation();
                            }
                        })),
                );
            }
            content = content.child(items);
        }
        let mut panes = div().flex_1().min_h_0().flex().gap(px(crate::tokens::space::L));
        if !narrow || !show_content {
            panes = panes.child(
                div()
                    .w(if narrow { gpui::relative(1.) } else { gpui::relative(0.3) })
                    .min_w(px(if narrow { 0. } else { 240. }))
                    .h_full()
                    .child(crate::rpg::RpgUi::shared().panel().size_full().p(px(12.)).child(roster)),
            );
        }
        if !narrow || show_content {
            panes = panes
                .child(div().flex_1().min_w_0().h_full().child(crate::rpg::RpgUi::shared().panel().size_full().p(px(16.)).child(content)));
        }
        root.child(panes).into_any_element()
    }
    fn actions(&self, m: &Memory, cx: &Context<Self>) -> Div {
        let edit = m.clone();
        let remove = m.clone();
        let promote = m.clone();
        let approve = m.clone();
        let mut actions = div().flex().flex_wrap().gap(px(crate::tokens::space::S)).child(
            self.button(format!("memory-edit-{}", m.id), "Edit".into(), cx)
                .on_click(cx.listener(move |v, _, w, cx| v.edit(edit.clone(), w, cx))),
        );
        if m.status == "proposed" {
            actions = actions.child(self.button(format!("memory-approve-{}", m.id), "Verify".into(), cx).on_click(cx.listener(
                move |v, _, _, cx| {
                    let mut m = approve.clone();
                    m.status = "approved".into();
                    m.author = "user".into();
                    v.save(m, cx);
                },
            )));
        } else {
            actions = actions.child(
                self.button(format!("memory-promote-{}", m.id), "Draft Key Item".into(), cx)
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(Promote(promote.clone())))),
            );
        }
        if let Some(source) = m.source.clone() {
            actions = actions.child(
                self.button(format!("memory-source-{}", m.id), "Source session".into(), cx)
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(OpenSource(source.clone())))),
            );
        }
        // Rejecting or deleting stands apart from the rest. The space goes with the button, so it holds
        // when the row wraps.
        actions = actions.child(
            crate::controls::danger(self.button(
                format!("memory-delete-{}", m.id),
                if m.status == "proposed" { "Reject".into() } else { "Delete".into() },
                cx,
            ))
            .ml(px(crate::controls::DANGER_GAP))
            .on_click(cx.listener(move |v, _, _, cx| match memories::delete(&v.home, &remove) {
                Ok(()) => v.reload(cx),
                Err(e) => {
                    v.error = Some(e);
                    cx.notify();
                }
            })),
        );
        actions
    }
}
