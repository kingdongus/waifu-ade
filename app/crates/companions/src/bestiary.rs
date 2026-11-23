//! Live-roster specimen collection. Never reveal unknown names through search or accessibility.
use crate::{DIM, Main, rpg::Skin, ui::hex};
use companion_hub::combat::{Enemies, Enemy};
use companion_state::metaprogression::{self, Progress, Snapshot};
use gpui::{AnyElement, Context, Entity, FocusHandle, RenderImage, ScrollHandle, SharedString, Task, Window, div, img, prelude::*, px};
use gpui_component::{
    checkbox::Checkbox,
    input::{Input, InputEvent, InputState},
};
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock},
    time::{Duration, Instant},
};
static ENEMIES: LazyLock<Enemies> =
    LazyLock::new(|| serde_json::from_str(include_str!("../../../assets/combat/enemies.json")).expect("enemy catalogue"));
type Key = (String, String);
#[derive(Default)]
pub(crate) struct ProgressCache {
    snapshot: Option<Snapshot>,
    error: Option<String>,
    loading: bool,
    loaded: Option<Instant>,
}
impl ProgressCache {
    pub(crate) fn actor_defeats(&self, id: &str) -> String {
        self.snapshot
            .as_ref()
            .map(|s| s.creatures.values().map(|p| p.slayers.get(id).copied().unwrap_or(0)).sum::<u64>().to_string())
            .unwrap_or_else(|| if self.error.is_some() { "Unavailable".into() } else { "Loading…".into() })
    }
}
pub(crate) struct BestiaryState {
    biome: String,
    tier: u8,
    undefeated: bool,
    query: Option<Entity<InputState>>,
    search: String,
    selected: Option<Key>,
    hit: bool,
    hit_task: Option<Task<()>>,
    pub(crate) scroll: ScrollHandle,
    pub(crate) detail_scroll: ScrollHandle,
    focuses: HashMap<Key, FocusHandle>,
    pub(crate) detail_focus: Option<FocusHandle>,
    /// The first control of the open creature's detail, as last drawn: where an arrow goes from the detail.
    pub(crate) detail_entry: Option<String>,
    rasters: HashMap<(String, u32, bool), Arc<RenderImage>>,
}
impl Default for BestiaryState {
    fn default() -> Self {
        Self {
            biome: "forest".into(),
            tier: 0,
            undefeated: false,
            query: None,
            search: String::new(),
            selected: None,
            hit: false,
            hit_task: None,
            scroll: ScrollHandle::new(),
            detail_scroll: ScrollHandle::new(),
            focuses: HashMap::new(),
            detail_focus: None,
            detail_entry: None,
            rasters: HashMap::new(),
        }
    }
}
fn button(id: impl Into<String>, label: impl Into<String>) -> gpui::Stateful<gpui::Div> {
    let label = label.into();
    crate::panels::button(id.into(), label.clone())
        .min_h(px(44.))
        .focusable()
        .tab_index(0)
        .role(gpui::Role::Button)
        .aria_label(label)
        .focus_visible(|d| d.border_2().border_color(hex(0xf3e7ca)))
}
fn black_mask(mut pixels: image::RgbaImage) -> image::RgbaImage {
    for p in pixels.pixels_mut() {
        p.0 = [0, 0, 0, p.0[3]];
    }
    pixels
}
fn fit(enemy: &Enemy) -> f64 {
    let mut left = enemy.anchor[0];
    let mut right = enemy.width as f64 - left;
    let mut top = enemy.anchor[1];
    let mut bottom = enemy.height as f64 - top;
    if let Some(hit) = &enemy.hit {
        left = left.max(hit.anchor[0]);
        right = right.max(hit.width as f64 - hit.anchor[0]);
        top = top.max(hit.anchor[1]);
        bottom = bottom.max(hit.height as f64 - hit.anchor[1]);
    }
    bottom = bottom.max(0.);
    (134. / left.max(right).max(1.)).min(195. / (top + bottom).max(1.)).min(207. / top.max(1.)).min(45. / bottom.max(1.))
}
impl BestiaryState {
    #[cfg(feature = "selftest")]
    pub(crate) fn focus_debug(&self, w: &Window, cx: &gpui::App) -> String {
        format!(
            "card={:?} detail={}",
            self.focuses.iter().find(|(_, f)| f.is_focused(w)).map(|(k, _)| k),
            self.detail_focus.as_ref().is_some_and(|f| f.contains_focused(w, cx))
        )
    }
    pub(crate) fn stop_preview(&mut self) {
        self.hit = false;
        self.hit_task = None;
    }
    fn includes(&self, b: &str, e: &Enemy, kills: u64, query: &str) -> bool {
        self.biome == b
            && (self.tier == 0 || self.tier == e.tier)
            && (!self.undefeated || kills == 0)
            && (query.is_empty() || (kills > 0 && e.name.to_lowercase().contains(&query.to_lowercase())))
    }
    #[cfg(feature = "selftest")]
    pub(crate) fn debug_state(&self, home: &std::path::Path) -> String {
        let counts = metaprogression::counts(home).unwrap_or_default();
        let shown: Vec<_> = ENEMIES
            .iter()
            .flat_map(|(b, es)| es.iter().map(move |e| (b, e)))
            .filter(|(b, e)| self.includes(b, e, counts.get(&(b.to_string(), e.id.clone())).copied().unwrap_or(0), &self.search))
            .collect();
        let revealed = shown.iter().filter(|(b, e)| counts.get(&(b.to_string(), e.id.clone())).copied().unwrap_or(0) > 0).count();
        format!(
            "biome={} tier={} undefeated={} shown={} revealed={} selected={:?} hit={} hit_cached={}",
            self.biome,
            self.tier,
            self.undefeated,
            shown.len(),
            revealed,
            self.selected,
            self.hit,
            self.rasters.keys().any(|(file, _, _)| file.contains("_hit"))
        )
    }
    #[allow(clippy::too_many_arguments)]
    fn stage(&mut self, repo: &std::path::Path, b: &str, e: &Enemy, width: f32, revealed: bool, hit: bool, w: &Window) -> AnyElement {
        let ratio = width as f64 / 384.;
        let scale = fit(e) * ratio;
        let (file, ew, eh, anchor) = if hit && revealed {
            e.hit.as_ref().map(|h| (h.file.as_str(), h.width, h.height, h.anchor)).unwrap_or((e.file.as_str(), e.width, e.height, e.anchor))
        } else {
            (e.file.as_str(), e.width, e.height, e.anchor)
        };
        let physical = (ew as f64 * scale * w.scale_factor() as f64).round().max(1.) as u32;
        let key = (file.to_string(), physical, revealed);
        if !self.rasters.contains_key(&key)
            && let Ok(source) = image::open(repo.join("app/assets/combat").join(file))
        {
            let pixels = if revealed { source.into_rgba8() } else { black_mask(source.into_rgba8()) };
            let mut raster = image::imageops::resize(
                &pixels,
                physical,
                (physical as f64 * eh as f64 / ew as f64).round().max(1.) as u32,
                image::imageops::FilterType::Nearest,
            );
            for p in raster.pixels_mut() {
                p.0.swap(0, 2);
            }
            if self.rasters.len() > 160 {
                self.rasters.clear();
            }
            self.rasters.insert(key.clone(), Arc::new(RenderImage::new(vec![image::Frame::new(raster)])));
        }
        div()
            .relative()
            .w(px(width))
            .h(px(width * 0.75))
            .flex_none()
            .overflow_hidden()
            .child(img(repo.join(format!("app/assets/bestiary/stages/{b}_384.png"))).size_full())
            .children(self.rasters.get(&key).map(|r| {
                img(r.clone())
                    .absolute()
                    .left(px(((192. - anchor[0] * fit(e)) * ratio) as f32))
                    .top(px(((237. - anchor[1] * fit(e)) * ratio) as f32))
                    .w(px((ew as f64 * scale) as f32))
                    .h(px((eh as f64 * scale) as f32))
            }))
            .into_any_element()
    }
}
fn keys() -> Vec<Key> {
    static IDS: LazyLock<Vec<Key>> =
        LazyLock::new(|| serde_json::from_str(include_str!("../../../assets/bestiary/entry_ids.json")).expect("stable bestiary numbering"));
    IDS.clone()
}
fn enemy(key: &Key) -> &'static Enemy {
    ENEMIES[&key.0].iter().find(|e| e.id == key.1).unwrap()
}
fn progress(snapshot: &Snapshot, key: &Key) -> Progress {
    snapshot.creatures.get(key).cloned().unwrap_or_default()
}
fn skulls(repo: &std::path::Path, tier: u8) -> gpui::Stateful<gpui::Div> {
    div()
        .id(format!("skulls-{tier}"))
        .role(gpui::Role::Image)
        .aria_label(format!("Difficulty: {tier} skulls"))
        .flex()
        .gap(px(crate::tokens::space::XS))
        .children((0..tier).map(|_| img(repo.join("app/assets/rewards/skull.png")).size(px(16.))))
}
impl Main {
    pub(crate) fn refresh_bestiary(&mut self, force: bool, cx: &mut Context<Self>) {
        if self.bestiary_progress.loading || (!force && self.bestiary_progress.loaded.is_some_and(|t| t.elapsed() < Duration::from_secs(2)))
        {
            return;
        }
        self.bestiary_progress.loading = true;
        self.bestiary_progress.loaded = Some(Instant::now());
        let home = self.app_home.clone();
        let job = cx.background_executor().spawn(async move { metaprogression::snapshot(&home) });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |m, cx| {
                m.bestiary_progress.loading = false;
                match result {
                    Ok(s) => {
                        m.bestiary_progress.snapshot = Some(s);
                        m.bestiary_progress.error = None;
                    }
                    Err(e) => m.bestiary_progress.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }
    fn open_specimen(&mut self, key: Key, w: &mut Window, cx: &mut Context<Self>) {
        self.bestiary.stop_preview();
        self.bestiary.selected = Some(key.clone());
        self.bestiary.detail_scroll.set_offset(gpui::point(px(0.), px(0.)));
        if let Some(f) = &self.bestiary.detail_focus {
            w.focus(f, cx);
        }
        if self.bestiary_progress.snapshot.as_ref().is_none_or(|s| progress(s, &key).total == 0) {
            cx.notify();
            return;
        }
        let home = self.app_home.clone();
        let job = cx.background_executor().spawn(async move { metaprogression::mark_seen(&home, &key.0, &key.1) });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |m, cx| {
                if let Err(e) = result {
                    m.bestiary_progress.error = Some(e);
                } else {
                    m.refresh_bestiary(true, cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn close_specimen(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.bestiary.stop_preview();
        if let Some(key) = self.bestiary.selected.take()
            && let Some(f) = self.bestiary.focuses.get(&key)
        {
            w.focus(f, cx);
        }
        cx.notify();
    }
    pub(crate) fn bestiary_panel(&mut self, list_w: f64, w: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.refresh_bestiary(false, cx);
        if self.bestiary.query.is_none() {
            let input = cx.new(|cx| InputState::new(w, cx).placeholder("Search discovered creatures…"));
            cx.subscribe(&input, |m, _, e: &InputEvent, cx| {
                if matches!(e, InputEvent::Change) {
                    m.bestiary.stop_preview();
                    cx.notify();
                }
            })
            .detach();
            self.bestiary.query = Some(input);
            self.bestiary.detail_focus = Some(cx.focus_handle());
        }
        let input = self.bestiary.query.as_ref().unwrap().clone();
        let query = input.read(cx).value().to_string();
        self.bestiary.search = query.clone();
        let mut root =
            div().id("bestiary-root").tab_group().size_full().min_h_0().flex().flex_col().gap(px(crate::tokens::space::M)).on_key_down(
                |e: &gpui::KeyDownEvent, w, cx| {
                    if e.keystroke.key == "tab" {
                        if e.keystroke.modifiers.shift {
                            w.focus_prev(cx);
                        } else {
                            w.focus_next(cx);
                        }
                        w.prevent_default();
                        cx.stop_propagation();
                    }
                },
            );
        if let Some(error) = &self.bestiary_progress.error {
            root = root.child(
                div().flex().flex_wrap().gap(px(crate::tokens::space::S)).child(format!("Could not refresh progress: {error}")).child(
                    self.reach("bestiary-retry", button("bestiary-retry", "Retry"), cx)
                        .on_click(cx.listener(|m, _, _, cx| m.refresh_bestiary(true, cx))),
                ),
            );
        }
        if let Some(error) = self.hub.read(cx).progress_error() {
            root = root.child(div().text_color(hex(0xffb5a0)).child(format!("Defeat record waiting to save: {error}")));
        }
        let Some(snapshot) = self.bestiary_progress.snapshot.clone() else {
            return root
                .child(if self.bestiary_progress.loading {
                    "Loading the bestiary…"
                } else {
                    "Progress is unavailable. Retry to load it."
                })
                .into_any_element();
        };
        let all = keys();
        let discovered = all.iter().filter(|k| progress(&snapshot, k).total > 0).count();
        let visible: Vec<_> =
            all.iter().filter(|k| self.bestiary.includes(&k.0, enemy(k), progress(&snapshot, k).total, &query)).cloned().collect();
        if self.bestiary.selected.as_ref().is_some_and(|k| !visible.contains(k)) {
            self.bestiary.selected = None;
            self.bestiary.stop_preview();
        }
        let width = list_w as f32 - 16.;
        let narrow = width <= 850.;
        let detail_width = if narrow { (width - 28.).min(500.) } else { 320. };
        root = root.child(
            div()
                .flex_none()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(crate::tokens::space::S))
                .child(div().text_size(px(crate::tokens::text::PANEL)).child(format!("Discovered {discovered} / {}", all.len())))
                .child(div().flex_1().min_w(px(180.)).child(Input::new(&input).cleanable(true).aria_label("Search discovered creatures"))),
        );
        let mut filters = div().flex_none().flex().flex_wrap().items_center().gap(px(crate::tokens::space::S));
        for tier in 0..=5 {
            let tier_id = format!("bestiary-tier-{tier}");
            filters = filters.child(
                self.reach(&tier_id, button(tier_id.clone(), if tier == 0 { "All" } else { "" }), cx)
                    .flex()
                    .items_center()
                    .justify_center()
                    .aria_label(if tier == 0 { "All difficulties".into() } else { format!("Difficulty: {tier} skulls") })
                    .when(tier > 0, |d| d.child(skulls(&self.repo, tier)))
                    .aria_selected(self.bestiary.tier == tier)
                    .when(self.bestiary.tier == tier, |d| d.border_2().border_color(hex(0xe7ddbd)))
                    .on_click(cx.listener(move |m, _, _, cx| {
                        m.bestiary.tier = tier;
                        m.bestiary.stop_preview();
                        cx.notify();
                    })),
            );
        }
        filters =
            filters.child(Checkbox::new("bestiary-undefeated").label("Undiscovered only").checked(self.bestiary.undefeated).on_click(
                cx.listener(|m, on: &bool, _, cx| {
                    m.bestiary.undefeated = *on;
                    m.bestiary.stop_preview();
                    cx.notify();
                }),
            ));
        root = root.child(filters);
        let catalogue = self.hub.read(cx).catalogue();
        let mut rail = div()
            .id("bestiary-biomes")
            .flex_none()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(crate::tokens::space::S))
            .when(narrow, |d| d.w_full().h(px(52.)).flex_row().overflow_x_scroll())
            .when(!narrow, |d| d.w(px(180.)).h_full());
        for b in &catalogue.biomes {
            let total = ENEMIES.get(&b.id).map_or(0, Vec::len);
            let count = all.iter().filter(|k| k.0 == b.id && progress(&snapshot, k).total > 0).count();
            let id = b.id.clone();
            let selected = id == self.bestiary.biome;
            let biome_id = format!("bestiary-biome-{id}");
            rail = rail.child(
                self.reach(&biome_id, button(biome_id.clone(), format!("{}  {count}/{total}", b.name)), cx)
                    .flex_none()
                    .whitespace_nowrap()
                    .text_size(px(crate::tokens::text::BODY))
                    .aria_selected(selected)
                    .when(selected, |d| d.border_2().border_color(hex(0xe7ddbd)))
                    .on_click(cx.listener(move |m, _, _, cx| {
                        m.bestiary.biome = id.clone();
                        m.bestiary.selected = None;
                        m.bestiary.stop_preview();
                        m.bestiary.scroll.set_offset(gpui::point(px(0.), px(0.)));
                        cx.notify();
                    })),
            );
        }
        let grid_space = if narrow { width } else { width - 180. - detail_width - 2. * crate::tokens::space::L };
        let columns = if narrow {
            ((grid_space + crate::tokens::space::M) / 172.).floor().max(1.)
        } else if grid_space >= 504. {
            3.
        } else {
            2.
        };
        let card_w = ((grid_space - (columns - 1.) * crate::tokens::space::M) / columns).clamp(120., 210.);
        let mut grid = div()
            .id("bestiary-grid")
            .track_scroll(&self.bestiary.scroll)
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_wrap()
            .items_start()
            .content_start()
            .gap(px(crate::tokens::space::M));
        // The keyboard comes into the Bestiary on its first creature.
        if let (Some(nav), Some(first)) = (&self.building_nav, visible.first()) {
            nav.home(crate::keynav::FREE, &format!("specimen-{}-{}", first.0, first.1));
        }
        for key in &visible {
            let e = enemy(key);
            let p = progress(&snapshot, key);
            let shown = p.total > 0;
            let number = all.iter().position(|k| k == key).unwrap() + 1;
            let name = if shown { e.name.clone() } else { "???".into() };
            let focus = self.bestiary.focuses.entry(key.clone()).or_insert_with(|| cx.focus_handle().tab_index(0).tab_stop(true)).clone();
            let open = key.clone();
            let keyboard_open = key.clone();
            let selected = self.bestiary.selected.as_ref() == Some(key);
            let stage = self.bestiary.stage(&self.repo, &key.0, e, card_w - 20., shown, false, w);
            let specimen_id = format!("specimen-{}-{}", key.0, key.1);
            grid = grid.child(
                self.reach_with(&specimen_id, &focus, div().id(SharedString::from(specimen_id.clone())).relative())
                    .w(px(card_w))
                    .flex_none()
                    .p(px(10.))
                    .flex()
                    .flex_col()
                    .gap(px(crate::tokens::space::S))
                    .border_2()
                    .border_color(if selected { hex(0xe7ddbd) } else { gpui::rgba(0) })
                    .track_focus(&focus)
                    .tab_index(0)
                    .role(gpui::Role::Button)
                    .aria_label(format!("Entry {number}: {name}, {} skulls, {} defeats", e.tier, p.total))
                    .aria_selected(selected)
                    .cursor_pointer()
                    .hover(|d| d.border_color(hex(0xb6ab92)))
                    .focus_visible(|d| d.border_color(hex(0xfff4d5)))
                    .on_click(cx.listener(move |m, ev: &gpui::ClickEvent, w, cx| {
                        if !ev.is_keyboard() {
                            m.open_specimen(open.clone(), w, cx)
                        }
                    }))
                    .on_key_down(cx.listener(move |m, e: &gpui::KeyDownEvent, w, cx| {
                        if matches!(e.keystroke.key.as_str(), "enter" | "space") {
                            m.open_specimen(keyboard_open.clone(), w, cx);
                            cx.stop_propagation();
                        }
                    }))
                    .child(self.rpg.chrome(Skin::PartyCard))
                    .child(div().relative().child(stage))
                    .child(div().relative().min_h(px(42.)).text_size(px(crate::tokens::text::EMPHASIS)).child(name))
                    .child(
                        div()
                            .relative()
                            .flex()
                            .flex_wrap()
                            .gap(px(crate::tokens::space::S))
                            .child(skulls(&self.repo, e.tier))
                            .child(format!("{} defeated", p.total)),
                    )
                    .child(
                        div()
                            .relative()
                            .text_size(px(crate::tokens::text::CAPTION))
                            .text_color(hex(DIM))
                            .child(format!("#{number:03}{}", if p.new { " · New" } else { "" })),
                    ),
            );
        }
        if visible.is_empty() {
            grid = grid.child(companion_hub::copy::no_match("creatures", "search or difficulty"));
        }
        let detail = self.specimen_detail(&snapshot, &all, &visible, detail_width, narrow, w, cx);
        let mut content = div().flex_1().min_h_0().flex().gap(px(crate::tokens::space::L)).when(narrow, |d| d.flex_col());
        if !narrow || self.bestiary.selected.is_none() {
            content = content.child(rail);
        }
        if !narrow || self.bestiary.selected.is_none() {
            content = content.child(grid);
        }
        if !narrow || self.bestiary.selected.is_some() {
            content = content.child(detail);
        }
        root.child(content).into_any_element()
    }
    #[allow(clippy::too_many_arguments)]
    fn specimen_detail(
        &mut self,
        snapshot: &Snapshot,
        all: &[Key],
        visible: &[Key],
        width: f32,
        narrow: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.bestiary.detail_entry = None;
        let pane = div()
            .id("bestiary-detail")
            .relative()
            .track_focus(self.bestiary.detail_focus.as_ref().unwrap())
            .w(px(width))
            .when(narrow, |d| d.w_full().flex_1())
            .min_h_0()
            .overflow_hidden()
            .flex()
            .flex_col()
            .gap(px(crate::tokens::space::M))
            .p(px(12.))
            .on_key_down(cx.listener(|m, e: &gpui::KeyDownEvent, w, cx| {
                if e.keystroke.key == "escape" {
                    m.close_specimen(w, cx);
                    cx.stop_propagation();
                }
            }))
            .child(self.rpg.chrome(Skin::Panel));
        let mut detail = div()
            .id("bestiary-detail-scroll")
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.bestiary.detail_scroll)
            .flex()
            .flex_col()
            .gap(px(crate::tokens::space::M));
        let Some(key) = self.bestiary.selected.clone() else {
            return pane.child(div().relative().child("Choose a specimen to inspect its habitat and defeat records.")).into_any_element();
        };
        let e = enemy(&key);
        let p = progress(snapshot, &key);
        let revealed = p.total > 0;
        let number = all.iter().position(|k| k == &key).unwrap() + 1;
        let actor_name = |id: &str| {
            self.roster
                .characters
                .get(id)
                .map(|c| c.name.clone())
                .or_else(|| snapshot.actors.get(id).cloned())
                .unwrap_or_else(|| id.to_string())
        };
        let first_actor = if p.first_at.is_none() {
            "Not recorded".into()
        } else {
            p.first_actor.as_deref().map(actor_name).unwrap_or("Unattributed".into())
        };
        let mut slayers: Vec<_> = p.slayers.iter().map(|(id, n)| (id.clone(), actor_name(id), *n)).collect();
        slayers.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.cmp(&b.0)));
        detail = detail
            .child(div().relative().text_size(px(crate::tokens::text::PANEL)).child(if revealed { e.name.clone() } else { "???".into() }))
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(crate::tokens::space::S))
                    .child(format!("{} · #{number:03}", key.0.replace('_', " ")))
                    .child(skulls(&self.repo, e.tier)),
            )
            .child(div().relative().child(self.bestiary.stage(&self.repo, &key.0, e, width - 24., revealed, self.bestiary.hit, w)));
        if revealed {
            let duration = if self.settings.reduced_motion { 120 } else { 160 };
            detail = detail
                .child(
                    {
                        self.bestiary.detail_entry.get_or_insert_with(|| "bestiary-hit".into());
                        self.reach("bestiary-hit", button("bestiary-hit", "Preview hit"), cx)
                    }
                    .on_click(cx.listener(move |m, _, _, cx| {
                        m.bestiary.stop_preview();
                        m.bestiary.hit = true;
                        m.bestiary.hit_task = Some(cx.spawn(async move |this, cx| {
                            cx.background_executor().timer(Duration::from_millis(duration)).await;
                            let _ = this.update(cx, |m, cx| {
                                m.bestiary.hit = false;
                                cx.notify();
                            });
                        }));
                        cx.notify();
                    })),
                )
                .child(div().relative().child(format!("Lifetime defeats: {}", p.total)))
                .child(div().relative().child(format!("First defeated: {}", p.first_at.map(date).unwrap_or("Not recorded".into()))))
                .child(div().relative().child(format!("First defeated by: {first_actor}")))
                .child(div().relative().text_size(px(crate::tokens::text::SECTION)).child("Defeated by"));
            for (id, name, count) in slayers {
                detail = detail.child(
                    div()
                        .relative()
                        .flex()
                        .items_center()
                        .gap(px(crate::tokens::space::S))
                        .child(crate::ui::portrait(&self.repo, &id, "idle", 28., true))
                        .child(div().flex_1().min_w_0().child(name))
                        .child(div().flex_none().child(count.to_string())),
                );
            }
            detail = detail.child(div().relative().child(format!("Unattributed: {}", p.unattributed)));
        } else {
            detail = detail.child(div().relative().child("Defeat this creature to reveal its name and records."));
        }
        let index = visible.iter().position(|k| k == &key).unwrap_or(0);
        let mut navigation = div().relative().flex_none().w_full().flex().justify_between().gap(px(crate::tokens::space::S));
        for (label, next) in [("← Previous", index.checked_sub(1)), ("Next →", (index + 1 < visible.len()).then_some(index + 1))] {
            let target = next.map(|i| visible[i].clone());
            // At either end of the list the button leads nowhere: not a place for the keyboard.
            let id = format!("bestiary-nav-{label}");
            let nav_button = if target.is_some() {
                self.bestiary.detail_entry.get_or_insert_with(|| id.clone());
                self.reach(&id, button(id.clone(), label), cx)
            } else {
                button(id.clone(), label)
            };
            navigation = navigation.child(nav_button.when(target.is_none(), |d| d.opacity(0.4).tab_stop(false)).on_click(cx.listener(
                move |m, _, w, cx| {
                    if let Some(key) = &target {
                        m.open_specimen(key.clone(), w, cx);
                    }
                },
            )));
        }
        pane.child(detail).child(navigation).into_any_element()
    }
}
fn date(at: u64) -> String {
    companion_chat::time::full_local_label(at)
}

/// Authored menu icon states at the display's native density.
pub(crate) fn menu_icon(repo: &std::path::Path, size: u32, hover: bool, window: &Window) -> AnyElement {
    let state = if hover { "hover" } else { "normal" };
    let density = if window.scale_factor() > 1. { "@2x" } else { "" };
    img(repo.join(format!("app/assets/bestiary/assets/icons/bestiary_skull_{state}_{size}{density}.png")))
        .size(px(size as f32))
        .into_any_element()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_numbers_cover_the_live_roster_once() {
        let ids = keys();
        assert_eq!(ids.len(), 420);
        assert_eq!(ids.iter().collect::<std::collections::BTreeSet<_>>().len(), 420);
        for key in ids {
            assert_eq!(enemy(&key).id, key.1);
        }
    }
    #[test]
    fn hidden_names_never_match_search() {
        let s = BestiaryState::default();
        let e = &ENEMIES["forest"][0];
        assert!(s.includes("forest", e, 0, ""));
        assert!(!s.includes("forest", e, 0, &e.name));
        assert!(s.includes("forest", e, 1, &e.name));
    }
    #[test]
    fn stages_fit_both_states() {
        for es in ENEMIES.values() {
            for e in es {
                let s = fit(e);
                for (w, h, a) in std::iter::once((e.width, e.height, e.anchor)).chain(e.hit.iter().map(|h| (h.width, h.height, h.anchor))) {
                    assert!(192. - a[0] * s >= 0.);
                    assert!(192. + (w as f64 - a[0]) * s <= 384.);
                    assert!(237. - a[1] * s >= 0.);
                    assert!(237. + (h as f64 - a[1]) * s <= 288.);
                }
            }
        }
    }
    #[test]
    fn silhouette_preserves_only_alpha() {
        let p = image::RgbaImage::from_raw(1, 1, vec![255, 120, 30, 73]).unwrap();
        assert_eq!(black_mask(p).into_raw(), vec![0, 0, 0, 73]);
    }
}
