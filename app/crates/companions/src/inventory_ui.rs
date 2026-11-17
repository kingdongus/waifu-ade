//! Compact artifact library. The editor and picker are inline views, not nested modal dialogs.
use super::*;
use companion_hub::world::basename;
use gpui::{Role, SharedString, StyledImage, img};
use gpui_component::{
    IndexPath,
    input::Input,
    select::{Select, SelectEvent, SelectItem, SelectState},
};

#[derive(Clone)]
pub(super) struct ScopeChoice {
    id: String,
    title: String,
}
impl SelectItem for ScopeChoice {
    type Value = String;
    fn title(&self) -> SharedString {
        self.title.clone().into()
    }
    fn value(&self) -> &String {
        &self.id
    }
}
fn title(item: &KeyItem) -> String {
    if item.title.trim().is_empty() { "Untitled Key Item".into() } else { item.title.clone() }
}
fn scope_label(item: &KeyItem, detail: bool) -> String {
    if item.global {
        "◎ Global".into()
    } else if item.projects.is_empty() {
        "◇ Dormant".into()
    } else if !detail && item.projects.len() > 1 {
        format!("▧ {} project{}", item.projects.len(), if item.projects.len() == 1 { "" } else { "s" })
    } else {
        format!("▸ {}", item.projects.iter().map(|p| basename(p)).collect::<Vec<_>>().join(", "))
    }
}
fn artifact_path(id: &str, pixels: u32) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/ui/key_items/assets/artifacts").join(format!("{id}_{pixels}.png"))
}
impl InventoryView {
    pub(super) fn artifact(&self, item: &KeyItem, size: f32, window: &Window) -> AnyElement {
        let id = item.artwork.id.as_deref().unwrap_or("");
        let pixels = (size * if window.scale_factor() > 1. { 2. } else { 1. }) as u32;
        let path = artifact_path(id, pixels);
        if key_items::artifacts().iter().any(|a| a.id == id) && path.is_file() {
            div().size(px(size)).flex_none().child(img(path).size(px(size)).object_fit(gpui::ObjectFit::Contain)).into_any_element()
        } else {
            div().size(px(size)).flex_none().text_size(px(size * 0.6)).text_color(hex(DIM)).child("◇").into_any_element()
        }
    }
    pub(super) fn filtered(&self, cx: &gpui::App) -> Vec<KeyItem> {
        let query = self.query.read(cx).value().trim().to_lowercase();
        self.data
            .items
            .iter()
            .filter(|i| {
                (self.scope.as_ref().is_none_or(|p| i.applies_to(p)))
                    && (!self.global_only || i.global)
                    && (!self.dormant_only || !i.global && i.projects.is_empty())
                    && format!("{} {}", i.title, i.body).to_lowercase().contains(&query)
            })
            .cloned()
            .collect()
    }
    fn filter_control(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let chosen = if self.global_only {
            "global"
        } else if self.dormant_only {
            "dormant"
        } else {
            self.scope.as_deref().unwrap_or("all")
        };
        let signature = format!("{:?}:{chosen}", self.projects);
        if !self.filter.as_ref().is_some_and(|(s, _)| s == &signature) {
            let mut choices = vec![
                ScopeChoice { id: "all".into(), title: "All scopes".into() },
                ScopeChoice { id: "global".into(), title: "Global only".into() },
                ScopeChoice { id: "dormant".into(), title: "Dormant".into() },
            ];
            choices.extend(self.projects.iter().map(|p| ScopeChoice { id: p.clone(), title: basename(p).into() }));
            let index = choices.iter().position(|c| c.id == chosen).map(IndexPath::new);
            let state = cx.new(|cx| SelectState::new(choices, index, window, cx).searchable(true));
            cx.subscribe(&state, |v, _, event: &SelectEvent<Vec<ScopeChoice>>, cx| {
                if let SelectEvent::Confirm(Some(id)) = event {
                    v.global_only = id == "global";
                    v.dormant_only = id == "dormant";
                    v.scope = (!matches!(id.as_str(), "all" | "global" | "dormant")).then(|| id.clone());
                    v.narrow_detail = false;
                    cx.notify();
                }
            })
            .detach();
            self.filter = Some((signature, state));
        }
        div()
            .w(px(200.))
            .child(Select::new(&self.filter.as_ref().unwrap().1).w_full().accessibility_label("Filter Key Items by scope"))
            .into_any_element()
    }
    pub(super) fn browser(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let items = self.filtered(cx);
        if !items.iter().any(|i| Some(&i.id) == self.selected.as_ref()) {
            self.selected = items.first().map(|i| i.id.clone());
            self.narrow_detail = false;
        }
        let selected = items.iter().find(|i| Some(&i.id) == self.selected.as_ref()).cloned();
        let mut toolbar = div()
            .flex()
            .flex_wrap()
            .gap(px(crate::tokens::space::S))
            .items_center()
            .child(div().flex_1().min_w(px(160.)).child(Input::new(&self.query).cleanable(true)))
            .child(self.filter_control(window, cx));
        for (kind, label) in [("note", "+ Note"), ("file", "+ File reference")] {
            toolbar = toolbar.child(button(format!("key-add-{kind}"), label.into()).on_click(cx.listener(move |v, _, w, cx| {
                v.edit(
                    KeyItem {
                        id: format!("item-{}", crate::chat::now_ms()),
                        title: String::new(),
                        body: String::new(),
                        kind: kind.into(),
                        global: false,
                        projects: vec![],
                        source: None,
                        artwork: Default::default(),
                    },
                    w,
                    cx,
                );
            })));
        }
        let narrow = self.width <= 600.;
        let mut list = div()
            .id("key-list")
            .track_scroll(&self.list_scroll)
            .h_full()
            .min_h_0()
            .overflow_y_scroll()
            .p(px(6.))
            .flex()
            .flex_col()
            .gap(px(crate::tokens::space::XS));
        for item in &items {
            let id = item.id.clone();
            let keyid = id.clone();
            let a11y = id.clone();
            let activate = cx.listener(move |v, _: &(), _, cx| {
                v.selected = Some(a11y.clone());
                v.detail_scroll.set_offset(gpui::point(px(0.), px(0.)));
                v.narrow_detail = true;
                cx.notify();
            });
            let current = Some(&id) == self.selected.as_ref();
            let row = div()
                .id(format!("key-row-{id}"))
                .focusable()
                .tab_index(0)
                .role(Role::Button)
                .aria_label(title(item))
                .aria_selected(current)
                .flex_none()
                .w_full()
                .min_h(px(64.))
                .px(px(12.))
                .py(px(9.))
                .flex()
                .items_center()
                .gap(px(crate::tokens::space::M))
                .border_1()
                .border_color(hex(if current { GOLD } else { 0x484154 }))
                .bg(hex(if current { 0x363a32 } else { 0x211f30 }))
                .hover(|s| s.bg(hex(0x35313b)).border_color(hex(0xa49b7b)))
                .focus_visible(|s| s.border_2().border_color(hex(0xeee9dd)))
                .cursor_pointer()
                .child(self.artifact(item, 40., window))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(crate::tokens::space::XS))
                        .child(
                            div()
                                .font_family(crate::tokens::HEADING_FONT)
                                .text_size(px(crate::tokens::text::SECTION))
                                .text_color(hex(GOLD))
                                .child(title(item)),
                        )
                        .child(div().text_size(px(crate::tokens::text::BODY)).text_color(hex(DIM)).child(scope_label(item, false)))
                        .when(self.edited.contains(&item.id), |d| {
                            d.child(div().text_size(px(crate::tokens::text::BODY)).text_color(hex(GOLD)).child("● Edited"))
                        }),
                )
                .on_click(cx.listener(move |v, _, _, cx| {
                    v.selected = Some(id.clone());
                    v.detail_scroll.set_offset(gpui::point(px(0.), px(0.)));
                    v.narrow_detail = true;
                    cx.notify();
                }))
                .on_key_down(cx.listener(move |v, e: &gpui::KeyDownEvent, _, cx| {
                    if matches!(e.keystroke.key.as_str(), "enter" | "space") {
                        v.selected = Some(keyid.clone());
                        v.detail_scroll.set_offset(gpui::point(px(0.), px(0.)));
                        v.narrow_detail = true;
                        cx.stop_propagation();
                        cx.notify();
                    }
                }))
                .on_a11y_action(gpui::AccessibleAction::Click, move |_, w, cx| activate(&(), w, cx));
            list = list.child(row);
        }
        if items.is_empty() {
            list = list.child(
                div()
                    .p(px(16.))
                    .text_color(hex(DIM))
                    .child(format!("{} Or add an item.", companion_hub::copy::no_match("Key Items", "search or scope"))),
            );
        }
        let mut detail = div().flex_none().p(px(24.)).flex().flex_col().gap(px(crate::tokens::space::L));
        if narrow {
            detail = detail.child(button("key-back".into(), "← Back to items".into()).on_click(cx.listener(|v, _, _, cx| {
                v.narrow_detail = false;
                cx.notify();
            })));
        }
        if let Some(item) = selected {
            if !key_items::artifacts().iter().any(|a| Some(a.id.as_str()) == item.artwork.id.as_deref()) {
                detail = detail.child(div().text_color(hex(DIM)).child("Artwork unavailable. Choose Change artifact to reassign it."));
            }
            let edit = item.clone();
            let remove = item.id.clone();
            detail = detail
                .child(
                    div().flex().items_start().gap(px(crate::tokens::space::L)).child(self.artifact(&item, 48., window)).child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(crate::tokens::space::S))
                            .child(
                                div()
                                    .font_family(crate::tokens::HEADING_FONT)
                                    .text_size(px(crate::tokens::text::PANEL))
                                    .text_color(hex(GOLD))
                                    .child(title(&item)),
                            )
                            .child(
                                button("change-artifact".into(), "Change artifact".into())
                                    .min_h(px(32.))
                                    .py(px(2.))
                                    .on_click(cx.listener(|v, _, w, cx| v.start_picker(w, cx))),
                            )
                            .child(div().text_size(px(crate::tokens::text::EMPHASIS)).child(scope_label(&item, true)))
                            .children(item.projects.iter().filter(|p| !std::path::Path::new(p).exists()).map(|p| {
                                div()
                                    .text_size(px(crate::tokens::text::BODY))
                                    .text_color(hex(DIM))
                                    .child(format!("Unavailable project: {p}"))
                            })),
                    ),
                )
                .child(div().text_size(px(crate::tokens::text::BODY)).text_color(hex(DIM)).child(if item.kind == "file" {
                    "File reference · contents are not copied"
                } else {
                    "Note"
                }))
                .child(div().text_size(px(crate::tokens::text::SECTION)).line_height(gpui::relative(1.65)).child(item.body.clone()))
                .child(
                    div()
                        .flex()
                        .gap(px(crate::tokens::space::M))
                        .child(
                            button("key-edit".into(), "Edit".into()).on_click(cx.listener(move |v, _, w, cx| v.edit(edit.clone(), w, cx))),
                        )
                        // Deleting stands apart from editing.
                        .child(
                            crate::controls::danger(button("key-delete".into(), "Delete".into()))
                                .ml(px(crate::controls::DANGER_GAP))
                                .on_click(cx.listener(move |v, _, _, cx| {
                                    let old = v.data.clone();
                                    let mut next = old.clone();
                                    next.items.retain(|i| i.id != remove);
                                    if v.persist(next, cx) {
                                        v.undo = Some(old);
                                        v.notice = Some("Item removed. Undo is available below.".into());
                                    }
                                })),
                        ),
                );
        } else {
            detail = detail.child(div().text_color(hex(DIM)).child("Select a Key Item to see its contents and scopes."));
        }
        let panes =
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .border_1()
                .border_color(hex(0x686078))
                .when(!narrow || !self.narrow_detail, |d| {
                    d.child(
                        div()
                            .w(if narrow { gpui::relative(1.) } else { gpui::relative(0.4) })
                            .min_w(px(if narrow { 0. } else { 300. }))
                            .h_full()
                            .child(list),
                    )
                })
                .when(!narrow || self.narrow_detail, |d| {
                    d.child(div().flex_1().min_w_0().h_full().child(
                        div().id("key-details").track_scroll(&self.detail_scroll).h_full().min_h_0().overflow_y_scroll().child(detail),
                    ))
                });
        let mut result = div().flex_1().min_h_0().flex().flex_col().gap(px(crate::tokens::space::M)).child(toolbar).child(panes).child(
            div().text_size(px(crate::tokens::text::BODY)).text_color(hex(DIM)).child(format!(
                "{} of {} items",
                items.len(),
                self.data.items.len()
            )),
        );
        if self.undo.is_some() {
            result = result.child(button("key-undo".into(), "Undo removal".into()).on_click(cx.listener(|v, _, _, cx| {
                if let Some(mut old) = v.undo.clone() {
                    old.revision = v.data.revision;
                    v.persist(old, cx);
                }
            })));
        }
        result.into_any_element()
    }
    pub(super) fn picker_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let current = self.editing.clone().or_else(|| self.data.items.iter().find(|i| Some(&i.id) == self.selected.as_ref()).cloned());
        let Some(current) = current else {
            self.picking = false;
            return div().into_any_element();
        };
        let query = self.picker_query.read(cx).value().to_lowercase();
        let mut choices: Vec<_> = key_items::artifacts()
            .iter()
            .map(|a| {
                let used = self.data.items.iter().filter(|i| i.id != current.id && i.artwork.id.as_deref() == Some(&a.id)).count();
                (a, used)
            })
            .collect();
        choices.sort_by_key(|(a, n)| (*n, a.id.clone()));
        let mut grid = div()
            .id("artifact-grid")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_wrap()
            .items_start()
            .gap(px(crate::tokens::space::S));
        let matches: Vec<_> = choices.into_iter().filter(|(a, _)| a.name.to_lowercase().contains(&query)).collect();
        if matches.is_empty() {
            grid = grid.child(div().p(px(12.)).child(companion_hub::copy::no_match("artwork", "search")));
        }
        for (a, used) in matches {
            let id = a.id.clone();
            let mut preview = current.clone();
            preview.artwork.id = Some(id.clone());
            grid = grid.child(
                button(format!("choose-{id}"), a.name.clone())
                    .w(px(135.))
                    .flex_col()
                    .gap(px(crate::tokens::space::S))
                    .child(self.artifact(&preview, 40., window))
                    .child(div().text_size(px(crate::tokens::text::CAPTION)).child(format!(
                        "{} · {}",
                        if used == 0 { "Unused".into() } else { format!("Used {used}×") },
                        if current.artwork.id.as_deref() == Some(&id) { "Current" } else { "" }
                    )))
                    .on_click(cx.listener(move |v, _, _, cx| {
                        let art = key_items::Artwork { id: Some(id.clone()), version: Some(1), assignment: Some("manual".into()) };
                        if let Some(d) = &mut v.editing {
                            d.artwork = art;
                            v.finish_picker();
                        } else {
                            let mut next = v.data.clone();
                            if let Some(i) = next.items.iter_mut().find(|i| Some(&i.id) == v.selected.as_ref()) {
                                i.artwork = art;
                            }
                            if v.persist(next, cx) {
                                if let Some(id) = &v.selected {
                                    v.edited.insert(id.clone());
                                }
                                v.finish_picker();
                            }
                        }
                        cx.notify();
                    })),
            );
        }
        div()
            .size_full()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(crate::tokens::space::M))
            .child(
                div()
                    .font_family(crate::tokens::HEADING_FONT)
                    .text_size(px(crate::tokens::text::PANEL))
                    .text_color(hex(GOLD))
                    .child("Choose an artifact"),
            )
            .child(Input::new(&self.picker_query).cleanable(true))
            .child(grid)
            .children(self.error.clone().map(|s| div().text_color(hex(crate::tokens::ERROR)).child(s)))
            .child(button("artifact-cancel".into(), "Cancel".into()).on_click(cx.listener(|v, _, _, cx| {
                v.finish_picker();
                cx.notify();
            })))
            .on_key_down(cx.listener(|v, e: &gpui::KeyDownEvent, _, cx| {
                if e.keystroke.key == "escape" {
                    v.finish_picker();
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .into_any_element()
    }
}
