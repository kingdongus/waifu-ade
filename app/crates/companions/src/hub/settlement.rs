//! Hearth rendering and interaction. Composition is authored data, activity is
//! the pure Hub model; panel dispatch remains with Main.
use crate::hub::{BG, GOLD, HubEvent, HubView, epoch_ms, idle_illumination, lighting, rgba, size_px};
use crate::ui::hex;
use companion_hub::hearth;
use companion_hub::hearth::{Activity, Composition, Energy, RADIUS, Target, effects};
use companion_hub::world::{Camera, Pt};
use gpui::prelude::*;
use gpui::{AnyElement, App, Bounds, Entity, MouseButton, Pixels, SharedString, WeakEntity, Window, canvas, div, fill, point, px};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
mod framing;
mod guides;
mod pointer;
mod rootmind;
mod sanctuary;

pub(super) struct Hearth {
    pub view: Entity<HearthView>,
    pub ground_view: Entity<HearthGroundView>,
    pub(super) rootmind_view: Entity<rootmind::RootmindView>,
    pub(super) beacon_view: Entity<BeaconView>,
    growth: hearth::growth::Controller,
    growth_art: hearth::growth::Art,
    dirty: bool,
    /// What the retained settlement was last drawn from.
    drawn: Option<framing::Drawn>,
    /// The window's scale as of the last drawing, for the Beacon's pixel positions between drawings.
    display_scale_seen: f32,
    /// What the Beacon's view last drew (see `beacon_look`): it is drawn again when this changes.
    beacon_look: Vec<u64>,
    pub redraws: u64,
    pub renders: u64,
    pub ground_renders: u64,
    pub(super) composition: Rc<Composition>,
    pub(super) art: Rc<hearth::art::Catalogue>,
    images: super::pixels::PixelImages,
    /// The ground view's own rasters. A cache ages with each drawing of a view that uses it, so two
    /// views sharing one would free each other's rasters while those are still shown.
    ground_images: super::pixels::PixelImages,
    beacon_images: super::pixels::PixelImages,
    pub(super) pointer: pointer::Pointer,
    focuses: HashMap<Target, gpui::FocusHandle>,
    badges: HashMap<Target, usize>,
    active: HashSet<Target>,
    focus_bottom: f64,
    pub(super) activity: Activity,
    pub energy: Energy,
    /// The column of light over the Beacon, as strong as the party is busy.
    pub(super) beam: hearth::skybeam::SkyBeam,
    /// How many of the flow's arrivals at the Beacon have run up the beam as a pulse.
    pub(super) beam_receptions: u64,
    /// Motes of the swirl in the last drawing (self-test).
    pub(super) swirl_drawn: usize,
}

/// The settlement is cached independently of walking sprites and energy flights.
pub(super) struct HearthView {
    hub: WeakEntity<HubView>,
}
pub(super) struct HearthGroundView {
    hub: WeakEntity<HubView>,
}
pub(super) struct BeaconView {
    hub: WeakEntity<HubView>,
}
impl Render for BeaconView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.hub.update(cx, |h, _| h.sanctuary_beacon(window)).unwrap_or_else(|_| div().into_any_element())
    }
}
impl Render for HearthGroundView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.hub
            .update(cx, |h, _| {
                h.hearth.ground_renders += 1;
                h.sanctuary_ground(window)
            })
            .unwrap_or_else(|_| div().into_any_element())
    }
}
impl Render for HearthView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.hub
            .update(cx, |h, cx| {
                h.hearth.renders += 1;
                h.hearth_field(window, cx)
            })
            .unwrap_or_else(|_| div().into_any_element())
    }
}

impl Hearth {
    pub(super) fn growth_frame(&self, now: u64) -> hearth::growth::Frame {
        self.growth.frame(now, &self.growth_art.growth)
    }
    pub(super) fn stage(&self) -> usize {
        self.growth.frame(epoch_ms() as u64, &self.growth_art.growth).to
    }
    pub(super) fn shaft(&self, now: u64) -> effects::Shaft {
        let b = self.composition.buildings.iter().find(|b| b.target == Target::Beacon).unwrap();
        let core = self.growth_art.core(self.growth.frame(now, &self.growth_art.growth), b.at, b.scale);
        effects::Shaft { foot: core, tip: core, half_width: 0. }
    }
    pub(super) fn ambient_habitat(&self) -> companion_hub::ambient::Habitat {
        companion_hub::ambient::Habitat::hearth(&self.composition, &self.art)
    }
    pub fn activity_count(&self) -> usize {
        self.activity.count()
    }
    pub(super) fn pixel_cache_bytes(&self) -> usize {
        self.images.bytes() + self.ground_images.bytes() + self.beacon_images.bytes()
    }
    pub(super) fn pixel_resamples(&self) -> u64 {
        self.images.resamples + self.ground_images.resamples + self.beacon_images.resamples
    }
    /// A named spot on a building, in world coordinates, from the same opaque sprite bounds the
    /// renderer uses. `zoom` is the camera's: a label sits a fixed number of pixels below its building.
    fn spot(&self, target: Target, spot: &str, zoom: f64) -> Option<Pt> {
        let b = self.composition.buildings.iter().find(|b| b.target == target)?;
        let (sprite, scale) = self.art.building(&self.composition, b, self.stage());
        let [l, t, r, bottom] = sprite.bounds_at(b.at, scale);
        let pixel = |x, y| Pt { x: b.at[0] + (x - sprite.anchor[0]) * scale, y: b.at[1] + (y - sprite.anchor[1]) * scale };
        Some(match spot {
            _ if target == Target::Rootmind && !matches!(spot, "padding" | "label") => pixel(385., 230.),
            "base" if target == Target::Beacon => pixel(64.5, 238.5),
            "stem" | "stem-lower" if target == Target::Beacon => {
                let p = self.growth_art.stages[self.stage()].core_px;
                pixel(p[0], p[1] + if spot == "stem-lower" { 3. } else { 0. })
            }
            // On the ascendant crown only: the four earlier stages are clear here.
            "extension" if target == Target::Beacon => pixel(59.5, 51.5),
            "lower-left" if target == Target::DispatchHall => pixel(28.5, 170.5),
            "padding" => Pt { x: l - 2.0, y: (t + bottom) / 2.0 },
            "label" => Pt { x: (l + r) / 2.0, y: bottom + 14.0 / zoom },
            "roof" => Pt { x: (l + r) / 2.0, y: t + (bottom - t) * 0.12 },
            "base" => Pt { x: (l + r) / 2.0, y: bottom - 2.0 },
            "gap-left" => pixel(40.5, 100.5),
            "gap-right" => pixel(120.5, 100.5),
            "extension" => pixel(40.5, 125.5),
            "stem" => pixel(80.5, 110.5),
            "stem-lower" => pixel(80.5, 114.5),
            _ => Pt { x: (l + r) / 2.0, y: (t + bottom) / 2.0 },
        })
    }

    /// The toolbar's counts and open panels, shown on the buildings.
    fn set_navigation(&mut self, mut badges: HashMap<Target, usize>, active: HashSet<Target>) {
        // These buildings stay visually quiet; the toolbar still carries counts.
        badges.remove(&Target::QuestBoard);
        badges.remove(&Target::Tavern);
        badges.remove(&Target::SignalBell);
        if self.badges != badges || self.active != active {
            self.badges = badges;
            self.active = active;
            self.dirty = true;
        }
    }

    /// Take in who is busy: the Beacon grows toward the stage that many companions make, and the
    /// settlement is drawn again when what it shows changed. `busy` is nothing while the core is down.
    fn sync_activity(&mut self, activity: Activity, busy: Option<usize>, now: u64, reduced_motion: bool) {
        let before = self.stage();
        self.growth.update(busy, now, reduced_motion, &self.growth_art.growth);
        self.beam.update(busy, now as f64 / 1000., reduced_motion);
        let changed = self.activity != activity;
        if changed || before != self.stage() {
            if before != self.stage() || self.activity.stage() != activity.stage() {
                self.pointer.art_changed();
            }
            self.activity = activity;
            self.dirty = true;
        }
    }

    /// Whether the Hearth needs frames: energy in flight, the Beacon settling into a stage, or
    /// (unless motion is reduced) companions at work or the Hearth in view.
    fn animating(&self, now: u64, reduced_motion: bool, visible: bool) -> bool {
        self.energy.live(now)
            || self.growth.settling(now, &self.growth_art.growth)
            || self.beam.moving(now as f64 / 1000.)
            || (!reduced_motion && (self.activity.count() > 0 || visible))
    }

    /// Whether the retained settlement has to be drawn again for `now`. If so, `now` is recorded as
    /// what it is drawn from: asked again with the same `now`, the answer is no.
    fn take_outdated(&mut self, now: framing::Drawn) -> bool {
        let outdated = self.dirty || self.drawn != Some(now);
        if outdated {
            self.dirty = false;
            self.drawn = Some(now);
            self.redraws += 1;
        }
        outdated
    }

    pub fn new(cx: &mut Context<HubView>) -> Self {
        let art = Rc::new(hearth::art::Catalogue::bundled());
        let sanctuary = Rc::new(hearth::sanctuary::bundled());
        let hub = cx.weak_entity();
        Self {
            view: cx.new(|_| HearthView { hub: hub.clone() }),
            ground_view: cx.new(|_| HearthGroundView { hub: hub.clone() }),
            rootmind_view: cx.new(|cx| rootmind::RootmindView::new(hub.clone(), cx)),
            beacon_view: cx.new(|_| BeaconView { hub }),
            growth: Default::default(),
            growth_art: hearth::growth::Art::bundled(),
            dirty: true,
            drawn: None,
            display_scale_seen: 0.0,
            beacon_look: vec![],
            redraws: 0,
            renders: 0,
            ground_renders: 0,
            composition: sanctuary.clone(),
            art,
            images: super::pixels::PixelImages::default(),
            ground_images: super::pixels::PixelImages::default(),
            beacon_images: super::pixels::PixelImages::default(),
            pointer: Default::default(),
            focuses: Target::ALL.into_iter().map(|t| (t, cx.focus_handle())).collect(),
            badges: HashMap::new(),
            active: HashSet::new(),
            focus_bottom: 0.,
            activity: Activity::default(),
            energy: Energy::default(),
            beam: hearth::skybeam::SkyBeam::default(),
            beam_receptions: 0,
            swirl_drawn: 0,
        }
    }
}

impl HubView {
    /// The middle of the Hall of Legends as drawn now (detailed or compact art at this zoom and stage), in
    /// this view's pixels: where finished quests' coins and skulls land.
    pub(super) fn hall_of_legends_point(&self) -> Option<Pt> {
        self.hearth.spot(Target::HallOfLegends, "centre", self.camera.zoom).map(|p| self.camera.world_point(p))
    }

    fn step_hearth_focus(&mut self, target: Target, direction: isize, window: &mut Window, cx: &mut Context<Self>) {
        let i = Target::ALL.iter().position(|&t| t == target).unwrap() as isize;
        let next = i + direction;
        if (0..Target::ALL.len() as isize).contains(&next) {
            window.focus(&self.hearth.focuses[&Target::ALL[next as usize]], cx);
        } else {
            cx.emit(HubEvent::HearthToolbarFocus);
        }
        self.hearth.view.update(cx, |_, cx| cx.notify());
        self.hearth.redraws += 1;
        self.redraw(cx);
        cx.stop_propagation();
    }

    pub fn focus_hearth_target(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        self.hearth.dirty = true;
        self.focus_hearth(cx);
        window.focus(&self.hearth.focuses[&target], cx);
    }
    /// Self-test coordinates use the same opaque sprite bounds as the renderer.
    pub fn hearth_target(&self, target: Target, spot: &str) -> Option<Pt> {
        self.hearth.spot(target, spot, self.camera.zoom).map(|p| self.camera.world_point(p))
    }

    /// Report both pointer state and what the cached settlement last painted.
    pub fn rootmind_debug(&self, cx: &App) -> String {
        self.hearth.rootmind_view.read(cx).debug()
    }

    pub fn hearth_hover_debug(&self) -> String {
        self.hearth.pointer.debug()
    }

    pub fn focus_hearth(&mut self, cx: &mut Context<Self>) {
        self.camera = self.hearth_camera();
        self.following.placed();
        self.redraw(cx);
    }
    pub fn hearth_focused(&self) -> bool {
        self.camera == self.hearth_camera()
    }
    fn hearth_camera(&self) -> Camera {
        framing::home_camera(self.viewport, self.hearth.focus_bottom)
    }
    /// Reserve toolbar/camera-control space only when explicitly returning home.
    /// A menu toggle must never move the user's camera.
    pub fn set_hearth_inset(&mut self, bottom: f64) {
        self.hearth.focus_bottom = bottom;
    }

    pub fn set_hearth_navigation(&mut self, badges: HashMap<Target, usize>, active: HashSet<Target>) {
        self.hearth.set_navigation(badges, active);
    }

    pub(super) fn sync_hearth_activity(&mut self, cx: &App) {
        let activity = Activity::from_members(&self.members);
        let busy = self.core.read(cx).down.is_none().then_some(activity.count());
        self.hearth.sync_activity(activity, busy, epoch_ms() as u64, self.settings.reduced_motion);
    }

    pub(super) fn hearth_animating(&self) -> bool {
        self.hearth.animating(epoch_ms() as u64, self.settings.reduced_motion, self.hearth_visible())
    }

    pub(super) fn prepare_hearth(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let zoom = self.camera.zoom;
        let focused = self.hearth.focuses[&Target::Rootmind].is_focused(window);
        self.hearth.rootmind_view.update(cx, |v, cx| {
            if v.focused != focused || v.zoom != zoom {
                v.zoom = zoom;
                v.focused = focused;
                cx.notify();
            }
        });
        self.hearth.display_scale_seen = window.scale_factor();
        // Noticed while drawing, the Beacon's new look lands in the next frame: make sure there is one.
        if self.sync_beacon(cx) {
            if self.frames.pending {
                self.frames.redraw_due = true;
            } else {
                window.request_animation_frame();
            }
        }
        let now = framing::Drawn {
            camera: self.camera,
            viewport: self.viewport,
            connected: self.core.read(cx).down.is_none(),
            display_scale: window.scale_factor(),
            lighting: (self.settings.lighting.enabled, self.settings.lighting.ambient_only, self.settings.idle_illumination),
            zooming: crate::hub::pixels::zooming(),
        };
        if self.hearth.take_outdated(now) {
            self.hearth.view.update(cx, |_, cx| cx.notify());
            self.hearth.ground_view.update(cx, |_, cx| cx.notify());
            window.request_animation_frame();
        }
    }

    pub(super) fn hearth_visible(&self) -> bool {
        framing::visible(&self.camera, &self.viewport)
    }

    fn hearth_field(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if !self.hearth_visible() {
            self.hearth.pointer.out_of_view();
            return div().into_any_element();
        }
        let mut buildings = self.hearth.composition.buildings.clone();
        buildings.sort_by(|a, b| a.at[1].total_cmp(&b.at[1]));
        self.hearth.pointer.set_paint_order(buildings.iter().map(|b| b.target));
        let hovered = self.hearth.pointer.hovered();
        let s = self.camera.zoom;
        let stage = self.hearth.stage();
        let composition = self.hearth.composition.clone();
        let art = self.hearth.art.clone();
        let scene = scene(&composition, &art, stage, hovered);
        // What the self-test reports as outlined is what is drawn outlined.
        self.hearth.pointer.settlement_drawn(scene.iter().filter(|placed| placed.outlined).filter_map(|placed| placed.target));
        self.hearth.images.begin(window);
        let mut island = div().relative().size_full();
        let root = self.repo.join("app/assets/hearth");
        for placed in &scene {
            let at = Pt { x: (RADIUS + placed.at[0]) * s, y: (RADIUS + placed.at[1]) * s };
            let origin = Pt { x: -RADIUS * s - self.camera.x, y: -RADIUS * s - self.camera.y };
            island = island.child(if placed.occlusion_mask {
                let at = Pt { x: at.x - placed.sprite.anchor[0] * placed.scale * s, y: at.y - placed.sprite.anchor[1] * placed.scale * s };
                self.hearth.images.darkness(
                    &root.join(&placed.sprite.path),
                    at,
                    placed.sprite.size[0] as f64 * placed.scale * s,
                    origin,
                    window,
                )
            } else if placed.unlit {
                let at = Pt { x: at.x - placed.sprite.anchor[0] * placed.scale * s, y: at.y - placed.sprite.anchor[1] * placed.scale * s };
                self.hearth.images.unlit(
                    &root.join(&placed.sprite.path),
                    at,
                    placed.sprite.size[0] as f64 * placed.scale * s,
                    origin,
                    window,
                )
            } else if placed.mirror_x {
                self.hearth.images.atlas(
                    &root.join(&placed.sprite.path),
                    0,
                    [1, 1],
                    true,
                    Pt {
                        x: at.x - (placed.sprite.size[0] as f64 - placed.sprite.anchor[0]) * placed.scale * s,
                        y: at.y - placed.sprite.anchor[1] * placed.scale * s,
                    },
                    placed.sprite.size[0] as f64 * placed.scale * s,
                    origin,
                    window,
                )
            } else if idle_illumination::enabled(&self.settings) {
                let top = Pt { x: at.x - placed.sprite.anchor[0] * placed.scale * s, y: at.y - placed.sprite.anchor[1] * placed.scale * s };
                let material =
                    idle_illumination::hearth_material(&self.repo, &placed.sprite.path, placed.at, placed.sprite.anchor, placed.scale);
                let mut item = div().absolute().size_0();
                if placed.outlined {
                    item = item.child(self.hearth.images.outline(
                        &root.join(&placed.sprite.path),
                        None,
                        top,
                        placed.sprite.size[0] as f64 * placed.scale * s,
                        origin,
                        window,
                    ));
                }
                item.child(self.hearth.images.idle(
                    &root.join(&placed.sprite.path),
                    material,
                    top,
                    placed.sprite.size[0] as f64 * placed.scale * s,
                    origin,
                    window,
                ))
                .into_any_element()
            } else if placed.outlined {
                self.hearth.images.outlined_element(&root, &placed.sprite, at, placed.scale * s, origin, window)
            } else {
                self.hearth.images.element(&root, &placed.sprite, at, placed.scale * s, origin, window)
            });
            if lighting::emission_enabled(
                &self.settings.lighting,
                &format!(
                    "sanctuary:{}",
                    composition.buildings.iter().find(|b| b.sprite == placed.sprite.path).map(|b| b.target.id()).unwrap_or("")
                ),
            ) && let Some((rect, _)) = companion_hub::lighting::resting_entrance(&placed.sprite.path)
            {
                let top = Pt { x: at.x - placed.sprite.anchor[0] * placed.scale * s, y: at.y - placed.sprite.anchor[1] * placed.scale * s };
                island = island.child(div().absolute().size_0().opacity(0.25).child(self.hearth.images.entrance(
                    &root.join(&placed.sprite.path),
                    rect,
                    top,
                    placed.sprite.size[0] as f64 * placed.scale * s,
                    origin,
                    window,
                )));
            }
        }

        // Isolated native acceptance scene: a real companion sprite next to the
        // existing tree, windows and lamps. No terminal or world actor is spawned.
        if self.lighting_scene && crate::SELFTEST.load(std::sync::atomic::Ordering::Relaxed) {
            let origin = Pt { x: -RADIUS * s - self.camera.x, y: -RADIUS * s - self.camera.y };
            island = island.child(self.hearth.images.file(
                &self.repo.join("app/assets/walks/mina/down-0.png"),
                Pt { x: (RADIUS - 205.) * s, y: (RADIUS - 125.) * s },
                72. * s,
                origin,
                window,
            ));
        }
        // Keep the current unhighlighted art as the interaction source. The
        // Beacon's wide pedestal must not make empty space beside its spire
        // interactive. Every building uses its silhouette so transparent corners
        // cannot steal neighboring buildings’ clicks or hover transitions.
        // Labels and hover glow remain outside the hit shape.
        let site = Site {
            composition: &composition,
            art: &art,
            root: &root,
            stage,
            hovered,
            count: self.hearth.activity.count(),
            connected: self.core.read(cx).down.is_none(),
        };
        for b in &buildings {
            // The label goes under the hit area.
            let drawn = self.building(b, &site, window, cx);
            island = island.children(drawn.label).child(drawn.hit);
        }
        island.tab_group().into_any_element()
    }

    /// One building's hit area (its silhouette, focus and keys) and, when it is hovered or has a
    /// count, the label under it.
    fn building(&mut self, b: &hearth::Building, site: &Site, window: &mut Window, cx: &mut Context<Self>) -> BuildingDrawn {
        let Site { composition, art, root, stage, hovered, count, connected } = *site;
        let s = self.camera.zoom;
        let u = |n: f64| px((n * s) as f32);
        let target = b.target;
        let (sprite, scale) = art.building(composition, b, stage);
        let [l, t, r, bottom] = sprite.bounds_at(b.at, scale);
        let w = (r - l) * s;
        let h = (bottom - t) * s;
        let focus = self.hearth.focuses[&target].clone();
        let down_focus = focus.clone();
        let title = if target == Target::Rootmind { "Memories".into() } else { format!("{} · {}", target.name(), target.action()) };
        // Keep live activity available to assistive technology and the inspector.
        let accessible = if target == Target::Beacon {
            if connected {
                format!("The Beacon · {count} working · {} · click to inspect", self.hearth.growth_art.stages[stage].name.as_str())
            } else {
                "The Beacon · reconnecting to the core".into()
            }
        } else {
            title.clone()
        };
        let badge = self.hearth.badges.get(&target).copied().filter(|n| *n > 0);
        let regions = if target == Target::Rootmind {
            Rc::new(hearth::rootmind::hit_regions())
        } else {
            self.hearth.images.hit_regions(&root.join(&sprite.path))
        };
        let hit_bounds = Rc::new(std::cell::Cell::new(Bounds::<Pixels>::default()));
        let contains = {
            let regions = regions.clone();
            let bounds = hit_bounds.clone();
            let [left, top, _, _] = sprite.opaque_bounds.map(f64::from);
            move |p: gpui::Point<Pixels>| {
                let origin = bounds.get().origin;
                let x = f64::from(p.x - origin.x) / (scale * s) + left;
                let y = f64::from(p.y - origin.y) / (scale * s) + top;
                framing::in_silhouette(&regions, x, y)
            }
        };
        let down_contains = contains.clone();
        let mut hit = div()
            .id(SharedString::from(format!("hearth-{}", target.id())))
            .absolute()
            .left(u(RADIUS + l))
            .top(u(RADIUS + t))
            .w(px(w as f32))
            .h(px(h as f32))
            .when(target == Target::Rootmind, |d| {
                d.border_2().border_color(gpui::transparent_black()).rounded_full().focus_visible(|s| s.border_color(hex(GOLD)))
            })
            .track_focus(&focus)
            .key_context("Hearth")
            .tab_index(Target::ALL.iter().position(|&t| t == target).unwrap() as isize)
            .aria_label(accessible)
            .role(gpui::Role::Button)
            .on_mouse_down(MouseButton::Left, move |ev, window, cx| {
                if down_contains(ev.position) {
                    window.focus(&down_focus, cx);
                    cx.stop_propagation();
                } else {
                    // track_focus otherwise focuses the whole rectangle,
                    // lighting the Beacon even after a click through a gap.
                    window.prevent_default();
                }
            })
            // One click owner lets a press/release cross silhouette strips.
            // Starting OR ending in transparent space cannot activate it.
            .on_click(cx.listener(move |_, ev: &gpui::ClickEvent, _, cx| {
                let inside = match ev {
                    gpui::ClickEvent::Mouse(ev) => {
                        contains(ev.down.position)
                            && contains(ev.up.position)
                            && (target != Target::Rootmind
                                || (f64::from(ev.up.position.x - ev.down.position.x)
                                    .hypot(f64::from(ev.up.position.y - ev.down.position.y)))
                                    < 6.)
                    }
                    gpui::ClickEvent::Touch(ev) => contains(ev.position),
                    gpui::ClickEvent::Keyboard(_) => true,
                };
                if inside {
                    cx.stop_propagation();
                    cx.emit(HubEvent::Hearth(target));
                }
            }))
            .on_action(cx.listener(move |h, _: &crate::HearthNext, window, cx| h.step_hearth_focus(target, 1, window, cx)))
            .on_action(cx.listener(move |h, _: &crate::HearthPrevious, window, cx| h.step_hearth_focus(target, -1, window, cx)))
            .on_key_down(cx.listener(move |_, ev: &gpui::KeyDownEvent, _, cx| match ev.keystroke.key.as_str() {
                "enter" | "space" => {
                    if crate::SELFTEST.load(std::sync::atomic::Ordering::Relaxed) {
                        println!("hearth-key: {} {}", target.id(), ev.keystroke.key);
                    }
                    cx.emit(HubEvent::Hearth(target));
                    cx.stop_propagation();
                }
                "escape" => {
                    cx.emit(HubEvent::HearthToolbarFocus);
                    cx.stop_propagation();
                }
                _ => {}
            }));
        {
            hit = hit.child(canvas(move |bounds, _, _| hit_bounds.set(bounds), |_, _, _, _| ()).absolute().size_full());
            let device = f64::from(window.scale_factor());
            let [left, top, _, _] = sprite.opaque_bounds;
            for (i, strip) in regions.iter().enumerate() {
                let [x, y, w, h] = framing::strip_box(*strip, [left, top], scale * s, device);
                hit = hit.child(
                    div()
                        .id(SharedString::from(format!("{}-hit-{stage}-{i}", target.id())))
                        .absolute()
                        .left(px(x as f32))
                        .top(px(y as f32))
                        .w(px(w as f32))
                        .h(px(h as f32))
                        .cursor_pointer()
                        .hover_listener_mode(gpui::HoverListenerMode::InputModalityIndependent)
                        .on_hover(cx.listener(move |h, over: &bool, _, cx| {
                            if h.hearth.stage() != stage {
                                return;
                            }
                            let changed = if *over { h.hearth.pointer.enter(target, i) } else { h.hearth.pointer.leave(target, i) };
                            if changed {
                                h.hearth.dirty = true;
                                h.redraw(cx);
                            }
                        })),
                );
            }
        }
        let show_label = hovered == Some(target);
        let label = (show_label || badge.is_some()).then(|| {
            div()
                .absolute()
                .top(u(RADIUS + bottom))
                .left(px(((RADIUS + l) * s - 16.0) as f32))
                .w(px(w as f32 + 32.0))
                .mt(px(3.))
                .flex()
                .justify_center()
                .items_center()
                .gap(px(crate::tokens::space::XS))
                .when(show_label, |d| {
                    d.child(
                        div()
                            .flex_none()
                            .whitespace_nowrap()
                            .px(px(6.))
                            .py(px(2.))
                            .rounded(px(3.))
                            .bg(hex(0x141c19))
                            .text_size(px((13.0 * s).clamp(11.0, 16.0) as f32))
                            .text_color(hex(GOLD))
                            .when(target == Target::Rootmind, |d| {
                                d.flex().items_center().gap(px(crate::tokens::space::S)).child(crate::memories::icon(&self.repo, 20))
                            })
                            .child(title),
                    )
                })
                .children(badge.map(|n| {
                    div()
                        .px(px(5.))
                        .py(px(1.))
                        .rounded_full()
                        .bg(hex(GOLD))
                        .text_color(hex(BG))
                        .text_size(px(crate::tokens::text::CAPTION))
                        .child(n.to_string())
                }))
                .into_any_element()
        });
        BuildingDrawn { label, hit: hit.into_any_element() }
    }

    /// A hidden Hub gets no mouse-leave: the building under the pointer when it went (a click on the
    /// Archive opens a tab over it) would stay outlined.
    pub(super) fn forget_hearth_hover(&mut self) {
        if self.hearth.pointer.forget() {
            self.hearth.dirty = true;
        }
    }
}

/// Everything the settlement is made of at this Beacon stage, in the order it is drawn: rear
/// layers first, then back to front by the ground anchor. The Beacon is not among it (it is drawn
/// by its own view); the hovered building is outlined.
fn scene(composition: &Composition, art: &hearth::art::Catalogue, stage: usize, hovered: Option<Target>) -> Vec<PlacedArt> {
    let mut scene: Vec<PlacedArt> = composition
        .decorations
        .iter()
        .filter(|d| d.stage <= stage)
        .filter_map(|d| {
            art.0.get(&d.asset).map(|sprite| PlacedArt {
                sprite: sprite.clone(),
                at: d.at,
                scale: d.scale,
                outlined: false,
                target: None,
                layer: d.layer,
                unlit: d.unlit,
                occlusion_mask: d.occlusion_mask,
                mirror_x: d.mirror_x,
            })
        })
        .collect();
    for b in &composition.buildings {
        if matches!(b.target, Target::Beacon | Target::Rootmind) {
            continue;
        }
        let (sprite, scale) = art.building(composition, b, stage);
        let outlined = hovered == Some(b.target);
        scene.push(PlacedArt {
            sprite: sprite.clone(),
            at: b.at,
            scale,
            outlined,
            target: Some(b.target),
            layer: 0,
            unlit: false,
            occlusion_mask: false,
            mirror_x: false,
        });
    }
    for (id, local, _, _, _) in idle_illumination::DEVICES {
        let height = if id == "resonance_bowl" { 32 } else { 48 };
        scene.push(PlacedArt {
            sprite: hearth::art::Sprite {
                path: format!("../idle_illumination/hearth/assets/{id}.png"),
                size: [48, height],
                anchor: [24., f64::from(height - 1)],
                opaque_bounds: [0, 0, 48, height],
            },
            at: hearth::sanctuary::world(local),
            scale: hearth::sanctuary::SCALE,
            outlined: false,
            target: None,
            layer: 0,
            unlit: false,
            occlusion_mask: false,
            mirror_x: false,
        });
    }
    scene.sort_by(|a, b| a.layer.cmp(&b.layer).then(a.at[1].total_cmp(&b.at[1])));
    scene
}

fn patch(window: &mut Window, o: gpui::Point<Pixels>, s: f64, rect: [f64; 4], colour: u32, alpha: f32, round: bool) {
    let [x, y, w, h] = rect;
    // Snap both edges, keeping the native pixel grid crisp without texture filtering.
    let left = (f64::from(o.x) + x * s).round();
    let top = (f64::from(o.y) + y * s).round();
    let right = (f64::from(o.x) + (x + w) * s).round();
    let bottom = (f64::from(o.y) + (y + h) * s).round();
    let q = fill(
        Bounds::new(point(px(left as f32), px(top as f32)), size_px((right - left).max(1.0), (bottom - top).max(1.0))),
        rgba(colour, alpha),
    );
    window.paint_quad(if round { q.corner_radii(px((w * s) as f32)) } else { q });
}

/// What every building of one settlement drawing is drawn with.
#[derive(Clone, Copy)]
struct Site<'a> {
    composition: &'a Composition,
    art: &'a hearth::art::Catalogue,
    /// The folder of the Hearth's art.
    root: &'a std::path::Path,
    stage: usize,
    hovered: Option<Target>,
    /// Companions at work, and whether the core answers: both are in the Beacon's description.
    count: usize,
    connected: bool,
}

/// One building as drawn. The label is painted under the hit area.
struct BuildingDrawn {
    label: Option<AnyElement>,
    hit: AnyElement,
}

#[derive(Clone)]
struct PlacedArt {
    sprite: hearth::art::Sprite,
    at: [f64; 2],
    scale: f64,
    outlined: bool,
    /// The building this is, for the art of one.
    target: Option<Target>,
    layer: i8,
    unlit: bool,
    occlusion_mask: bool,
    mirror_x: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bundled() -> (Composition, hearth::art::Catalogue) {
        (hearth::sanctuary::bundled(), hearth::art::Catalogue::bundled())
    }

    #[test]
    fn the_settlement_is_drawn_rear_layers_first_then_back_to_front() {
        let (composition, art) = bundled();
        for stage in 0..composition.stages.len() {
            let scene = scene(&composition, &art, stage, None);
            assert!(scene.len() > composition.buildings.len(), "buildings, decorations and lamps");
            for pair in scene.windows(2) {
                assert!(
                    (pair[0].layer, pair[0].at[1]) <= (pair[1].layer, pair[1].at[1]),
                    "{} before {}",
                    pair[0].sprite.path,
                    pair[1].sprite.path
                );
            }
            assert!(scene.iter().all(|placed| !placed.outlined));
        }
    }

    #[test]
    fn only_the_hovered_building_is_outlined_and_never_the_beacon() {
        let (composition, art) = bundled();
        let outlined = |hovered| scene(&composition, &art, 0, Some(hovered)).into_iter().filter(|p| p.outlined).collect::<Vec<_>>();
        let tavern = composition.buildings.iter().find(|b| b.target == Target::Tavern).unwrap();
        let drawn = outlined(Target::Tavern);
        assert_eq!(drawn.len(), 1);
        assert_eq!(drawn[0].sprite.path, tavern.sprite);
        // The Beacon is drawn, and outlined, by its own view.
        assert!(outlined(Target::Beacon).is_empty());
    }

    #[test]
    fn decorations_appear_with_their_beacon_stage() {
        let (composition, art) = bundled();
        let counts: Vec<usize> = (0..composition.stages.len()).map(|stage| scene(&composition, &art, stage, None).len()).collect();
        assert!(counts.windows(2).all(|pair| pair[0] <= pair[1]), "{counts:?}");
    }
}
