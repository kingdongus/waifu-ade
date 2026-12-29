//! The field's drawing: every island with its clearings, pills, scenery and waifus, the lines of lineage and the letters in flight.
use super::{
    HubView, TitleKey, color, epoch_ms, gestures, lighting, one_line, part, pills, pixels, placement, resonance, size_px, sprites,
};
use crate::ui::{hex, parse_hex};
use companion_hub::hearth;
use companion_hub::mail::{self};
use companion_hub::scene::lineage_dots;
use companion_hub::world::{self, Member, Pt, island_depth};
use gpui::prelude::*;
use gpui::{AnyElement, Bounds, Context, Div, Hsla, Pixels, StyleRefinement, Window, canvas, div, fill, img, point, px};
use pills::{PillKey, project_title, worktree_pill};
use std::collections::HashMap;

/// A fully visible island needs no extra layout box for its fade.
fn faded(layer: impl IntoElement, opacity: f32) -> AnyElement {
    if opacity == 1. { layer.into_any_element() } else { div().absolute().size_full().opacity(opacity).child(layer).into_any_element() }
}

/// The clearing a companion is drawn in, and what its drawing shares with the rest of the field.
#[derive(Clone, Copy)]
pub(super) struct Clearing<'a> {
    /// The island and the clearing on it.
    pub(super) t: &'a world::Terrain,
    pub(super) c: &'a world::Camp,
    /// How far down the island's box the clearing's box starts.
    pub(super) camp_y: f64,
    /// The clearing's width.
    pub(super) arena: f64,
    /// The island's box in the window.
    pub(super) origin: Pt,
    pub(super) biome: &'a str,
    pub(super) projection: companion_hub::satellite::Projection,
    pub(super) reduced: bool,
    pub(super) combat_now: u64,
    /// The companion under the pointer's button.
    pub(super) dragging: Option<&'a str>,
}

/// One companion as drawn: what goes into its clearing, and what is painted above every island.
pub(super) struct Actor {
    /// What it adds to its clearing, in drawing order: a foe behind it, its outline, shadow,
    /// sprite and badges, with Ubermode's aura and sparks as elements among them.
    pub(super) items: Vec<sprites::Item>,
    /// Where it answers the pointer.
    pub(super) hit: Option<sprites::Hit>,
    /// An encounter's effects, in front of everybody in the clearing.
    pub(super) above: Vec<pixels::Quad>,
    pub(super) key: String,
    /// Where lineage links attach, and the plate colour.
    pub(super) anchor: (Pt, String),
    pub(super) label: sprites::Label,
}

impl HubView {
    /// The field (`FieldView` draws it): islands and their scenery, titles and pills, sprites, lineage
    /// links, letters and labels, all in the camera's frame. `prepare` ran in this frame's render.
    pub(super) fn field(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.field_renders += 1;
        self.images.begin(window);
        self.combat.drawn = 0;
        self.combat.effects = 0;
        self.combat.foes = 0;
        self.combat.crowded = 0;
        self.ambient.drawn = 0;
        self.spires.drawn = 0;
        self.spires.particles_drawn = 0;
        let mut eligible: Vec<_> = self
            .members
            .iter()
            .filter(|m| self.uber_fx.state.local(&m.key(), self.settings.reduced_motion) > 0.)
            .filter(|m| {
                self.companion_targets
                    .get(&m.terminal)
                    .is_none_or(|p| placement::near_view(*p, (self.viewport.width, self.viewport.height), [100., 200., 100., 200.]))
            })
            .map(|m| m.key())
            .collect();
        eligible.sort_by_key(|id| (self.uber_fx.target.as_ref() != Some(id), id.clone()));
        self.uber_fx.eligible = eligible.into_iter().take(8).collect();
        self.uber_fx.retain_visible(window);
        self.lifecycle.fragments = 0;
        self.companion_targets.clear();
        self.pills.begin();
        self.titles.begin();
        let combat_now = epoch_ms() as u64;
        let cam = self.camera;
        let s = cam.zoom;
        let u = |n: f64| px((n * s) as f32);
        let Some(layout) = self.layout.clone() else { return div().into_any_element() };
        let viewport = self.viewport;
        let reduced = self.settings.reduced_motion || cx.reduce_motion();
        let projection = self.satellites.projection;
        let mut map = div().absolute().left(px(-cam.x as f32)).top(px(-cam.y as f32)).w(u(layout.width)).h(u(layout.height));
        if !crate::skip("hearth") {
            map = map.child(
                self.hearth.ground_view.clone().cached(
                    StyleRefinement::default()
                        .absolute()
                        .left(u(-hearth::RADIUS))
                        .top(u(-hearth::RADIUS))
                        .w(u(hearth::RADIUS * 2.))
                        .h(u(hearth::RADIUS * 2. + 150.)),
                ),
            );
            let [rx, ry] = hearth::rootmind::top();
            map = map.child(
                self.hearth.rootmind_view.clone().cached(
                    StyleRefinement::default()
                        .absolute()
                        .left(u(rx))
                        .top(u(ry))
                        .w(u(768. * hearth::rootmind::SCALE))
                        .h(u(700. * hearth::rootmind::SCALE)),
                ),
            );
            map = map.child(
                self.hearth.view.clone().cached(
                    StyleRefinement::default()
                        .absolute()
                        .left(u(-hearth::RADIUS))
                        .top(u(-hearth::RADIUS))
                        .w(u(hearth::RADIUS * 2.0))
                        .h(u(hearth::RADIUS * 2.0 + 150.0)),
                ),
            );
            // An animated child invalidates its retained parent in GPUI. The V2
            // Beacon has its own sibling; foreground buildings do not overlap its
            // clearing (validated by the authored scene tests).
            {
                map = map.child(
                    self.hearth.beacon_view.clone().cached(
                        StyleRefinement::default()
                            .absolute()
                            .left(u(-hearth::RADIUS))
                            .top(u(-hearth::RADIUS))
                            .w(u(hearth::RADIUS * 2.))
                            .h(u(hearth::RADIUS * 2. + 150.)),
                    ),
                );
            }
        }
        if self.settings.ambient_life {
            map = map.child(self.ambient.draw(
                "@hearth",
                &self.repo.join("app/assets/ambient"),
                &mut self.images,
                s,
                Pt { x: -cam.x, y: -cam.y },
                viewport,
                reduced,
                None,
                window,
            ));
        }
        let mut labels: Vec<sprites::Label> = vec![];
        // Clearings in the order they are drawn: a later one is on top where two overlap.
        let mut clearings_drawn = 0;
        let mut hover_drawn = false;
        let mut anchors: HashMap<String, (Pt, String)> = HashMap::new();
        let mut combat_budgets = self.combat.budgets(combat_now);
        for t in &layout.projects {
            let plate_of = |m: &Member| self.roster.characters.get(&m.character).map(|c| c.plate.clone()).unwrap_or("#d9bd7a".into());
            if !cam.island_visible(t, viewport) {
                // Off screen: no island, but a link to a companion here still runs off the view's edge.
                for c in &t.camps {
                    for m in &c.members {
                        let w = self.walkers.get(&m.key());
                        let [bx, by, bw, bh] = w.map_or([20., 20., 32., 40.], |w| w.bounds(&self.bounds));
                        let at = Pt {
                            x: t.x - t.r + c.x - c.r + w.map_or(c.r, |w| w.x + placement::INSET + bx + bw / 2.),
                            y: t.y
                                + (c.y - t.r - c.r) * projection.0
                                + w.map_or(c.r * projection.0, |w| projection.actor_y(w.y, by + bh) + by + bh * 0.6),
                        };
                        anchors.insert(m.key(), (at, plate_of(m)));
                    }
                }
                continue;
            }
            if !self.plans.contains_key(&t.project) {
                continue;
            }
            let biome = self.biome_of(&t.project).clone();
            let combat_budget = combat_budgets.entry(t.project.clone()).or_default();
            let depth = island_depth(t.r);
            let mut field = div().absolute().left(u(t.x - t.r)).top(u(t.y - t.r)).w(u(t.r * 2.0)).h(u(t.r * 2.0 + depth));
            let origin = Pt { x: (t.x - t.r) * s - cam.x, y: (t.y - t.r) * s - cam.y };
            let scene_r = self.plans[&t.project].1.radius;
            let ground_alpha = self.lifecycle.ground(&t.project);
            let props_alpha = self.lifecycle.props(&t.project);
            // Keep retained scenery at a stable screen origin between geometry
            // samples, even while the logical terrain box eases every frame.
            let layer_style = || {
                StyleRefinement::default()
                    .absolute()
                    .left(u(t.r - scene_r))
                    .top(u(t.r - scene_r))
                    .w(u(scene_r * 2.))
                    .h(u(scene_r * 2. + island_depth(scene_r)))
            };
            if let Some(scenery) = self.scenery.get(&t.project).filter(|_| !crate::skip("scenery")) {
                field = field.child(faded(scenery.ground.clone().cached(layer_style()), ground_alpha));
                if let Some(streams) = self.landscape.streams(&t.project, t.r, s, combat_now, reduced) {
                    field = field.child(faded(streams, ground_alpha));
                }
                field = field.child(faded(scenery.background.clone().cached(layer_style()), props_alpha));
            }
            if !crate::skip("weather") {
                field = field.child(faded(self.weather_layer(t, reduced, window), ground_alpha));
            }
            if !crate::skip("spires") {
                let blockers: Vec<_> = self
                    .satellites
                    .plants(&t.project)
                    .into_iter()
                    .filter(|(_, _, alpha)| *alpha > 0.2)
                    .map(|(d, r, _)| resonance::Occluder {
                        asset: &d.asset,
                        at: Pt { x: t.r + d.placed.x - r, y: t.r + (d.placed.foot_y - r) * projection.0 + d.placed.y - d.placed.foot_y },
                        width: d.placed.w,
                        height: d.placed.h,
                        depth: d.placed.foot_y - r,
                        mirror: d.mirrored,
                    })
                    .collect();
                let emission = lighting::emission_enabled(&self.settings.lighting, &format!("spire:{}", t.project));
                field = field.child(faded(
                    self.spires.draw(
                        &t.project,
                        &biome.id,
                        &self.pillars_root,
                        &mut self.images,
                        Pt { x: t.r, y: t.r },
                        s,
                        origin,
                        projection.0,
                        emission,
                        reduced,
                        &blockers,
                        &self.scenery_root,
                        window,
                    ),
                    props_alpha,
                ));
            }
            if self.settings.ambient_life && !crate::skip("ambient") {
                field = field.child(faded(
                    self.ambient.draw(
                        &t.project,
                        &self.repo.join("app/assets/ambient"),
                        &mut self.images,
                        s,
                        origin,
                        viewport,
                        reduced,
                        Some((t.r, projection)),
                        window,
                    ),
                    props_alpha,
                ));
            }
            if crate::SELFTEST.load(std::sync::atomic::Ordering::Relaxed)
                && crate::SATELLITE_GUIDES.load(std::sync::atomic::Ordering::Relaxed)
            {
                field = field
                    .child(div().absolute().left(u(t.r - 7.)).top(u(t.r)).w(u(14.)).h(u(1.)).bg(hex(0x63d8c9)))
                    .child(div().absolute().left(u(t.r)).top(u(t.r - 7.)).w(u(1.)).h(u(14.)).bg(hex(0x63d8c9)));
                for (d, r, _) in self.satellites.plants(&t.project).into_iter().take(5) {
                    let p = projection.local(t.r, Pt { x: t.r + d.placed.foot_x - r, y: t.r + d.placed.foot_y - r });
                    let label = d.zone.split(':').skip(2).collect::<Vec<_>>().join(":");
                    field =
                        field.child(div().absolute().left(u(p.x)).top(u(p.y + 3.)).text_size(u(8.)).text_color(hex(0x63d8c9)).child(label));
                }
            }
            // The project's title over the island, with `+` for a new worktree.
            let plan = &self.plans[&t.project].1;
            let terrain_top = plan.outline.iter().map(|p| p[1] - plan.radius).fold(0., f64::min) * projection.0 + t.r;
            let title_top = placement::title_top(terrain_top, t.camps.iter().map(|c| t.r + (c.y - t.r - c.r) * projection.0));
            let title_busy = self.busy.contains(&format!("project-add:{}", t.project));
            let title = TitleKey {
                project: t.project.clone(),
                r: t.r,
                source: t.camps.iter().flat_map(|c| c.members.iter()).find(|m| m.can_launch()).cloned(),
                busy: title_busy,
                // A worktree a waifu on the field stands in is never offered, whatever the report says.
                cleanup: self
                    .clearings
                    .get(&t.project)
                    .map_or(0, |r| r.clearings.iter().filter(|c| c.candidate && !t.camps.iter().any(|camp| camp.path == c.path)).count()),
                open: title_busy || self.open_pill.as_ref().is_some_and(|open| open.is_title(&t.project)),
                zoom: s,
            };
            if !self.lifecycle.present(&t.project) {
                if let Some(scenery) = self.scenery.get(&t.project).filter(|_| !crate::skip("scenery")) {
                    field = field.child(faded(scenery.foreground.clone().cached(layer_style()), props_alpha));
                }
                field = field.child(self.lifecycle_effects(t, reduced));
                map = map.child(field);
                continue;
            }
            field = field.child(self.titles.element(
                &t.project,
                title,
                project_title,
                (u(t.r * 0.5), u(title_top)),
                (u(t.r), Some(u(24.0))),
                cx,
            ));
            let mut camps: Vec<_> = t.camps.iter().collect();
            camps.sort_by(|a, b| a.y.total_cmp(&b.y));
            for c in camps {
                let main = c.path == t.project;
                let arena = c.r * 2.0;
                let camp_y = t.r + (c.y - t.r - c.r) * projection.0;
                let mut camp = div().absolute().left(u(c.x - c.r)).top(u(camp_y)).w(u(arena)).h(u(arena * projection.0));
                let mut combat_fx: Vec<pixels::Quad> = vec![];
                let mut items: Vec<sprites::Item> = vec![];
                let mut hits: Vec<sprites::Hit> = vec![];
                let dragging = self.gestures.pressed().map(str::to_owned);
                // Back to front by the feet, the dragged one last. The order is worked out once per
                // member, not in every comparison.
                let mut depth: Vec<(bool, f64, &Member)> = c
                    .members
                    .iter()
                    .map(|m| {
                        let key = m.key();
                        let feet = self.walkers.get(&key).map_or(0., |w| {
                            let [_, y, _, h] = w.bounds(&self.bounds);
                            w.y + y + h
                        });
                        (Some(key) == dragging, feet, m)
                    })
                    .collect();
                depth.sort_by(|a, b| placement::back_to_front((a.0, a.1), (b.0, b.1)));
                let clearing = Clearing {
                    t,
                    c,
                    camp_y,
                    arena,
                    origin,
                    biome: &biome.id,
                    projection,
                    reduced,
                    combat_now,
                    dragging: dragging.as_deref(),
                };
                for (_, _, m) in depth {
                    if crate::skip("actors") {
                        break;
                    }
                    let Some(drawn) = self.actor(m, &clearing, combat_budget, window) else { continue };
                    items.extend(drawn.items);
                    hits.extend(drawn.hit);
                    combat_fx.extend(drawn.above);
                    anchors.insert(drawn.key, drawn.anchor);
                    labels.push(drawn.label);
                }
                // The companion of this clearing the pointer is believed to be over.
                let hovered = self.gestures.hovered().filter(|key| hits.iter().any(|hit| hit.key == *key)).map(str::to_owned);
                hover_drawn |= hovered.is_some();
                clearings_drawn += 1;
                camp = camp.children(sprites::layers(items)).child(sprites::hit_layer(hits, hovered, clearings_drawn, cx.weak_entity()));
                // The worktree's pill over its clearing, with `+` (a companion) and ☢ (delete; the main checkout is protected).
                if !combat_fx.is_empty() {
                    camp = camp.child(pixels::batch(combat_fx));
                }
                // Controls are scene UI: keep them above upright heads and out
                // of the fixed spire's silhouette, independently of the arena.
                let placement::Pill { width: pill_width, x: pill_x } = placement::pill(c.x, camp_y, arena, t.r);
                let add_busy = self.busy.contains(&format!("add:{}", c.path));
                let pill = PillKey {
                    project: t.project.clone(),
                    editor: self
                        .inline_rename
                        .as_ref()
                        .filter(|(path, _, _)| path == &c.path)
                        .map(|(_, state, error)| (state.clone(), error.clone())),
                    path: c.path.clone(),
                    name: c.name.clone(),
                    main,
                    ground: biome.ground.clone(),
                    gone: self.gone.contains(&c.path),
                    pr: self
                        .clearings
                        .get(&t.project)
                        .and_then(|r| r.clearing(&c.path))
                        .and_then(|cl| cl.pr.as_ref())
                        .map(|pr| (companion_state::clearings::badge(pr), pr.url.clone())),
                    source: c.members.iter().find(|m| m.can_launch()).cloned(),
                    add_busy,
                    open: add_busy
                        || self.open_pill.as_ref().is_some_and(|open| open.is_worktree(&t.project, &c.path))
                        || self.inline_rename.as_ref().is_some_and(|(path, _, _)| path == &c.path),
                    width: pill_width,
                    zoom: s,
                };
                // A camp is one worktree of one project: the same path can stand under two projects.
                if !crate::skip("pills") {
                    camp = camp.child(self.pills.element(
                        &format!("{}\n{}", t.project, c.path),
                        pill,
                        worktree_pill,
                        (u(pill_x - (c.x - c.r) - pill_width / 2.), u(-62.)),
                        (u(pill_width), None),
                        cx,
                    ));
                }
                field = field.child(camp);
            }
            if let Some(scenery) = self.scenery.get(&t.project).filter(|_| !crate::skip("scenery")) {
                field = field.child(faded(scenery.foreground.clone().cached(layer_style()), props_alpha));
            }
            field = field.child(self.lifecycle_effects(t, reduced));
            map = map.child(field);
        }
        // A hovered companion that was not drawn is hovered no longer; nothing shows it, so
        // nothing has to be drawn again for it.
        self.gestures.drawn(clearings_drawn, hover_drawn);
        let links = self.lineage_links(&anchors);
        map = map.child(part("links", links));
        if !self.mail.active.is_empty() {
            map = map.child(part("mail", self.mail_layer(&mut combat_budgets, combat_now, reduced, window)));
        }
        if !crate::skip("labels") {
            map = map.child(sprites::label_layer(labels, s));
        }
        map.into_any_element()
    }

    /// One companion in its clearing: the sprite with its outline, shadow, badges and hit box, an
    /// encounter around it, and the label and link anchor that are painted above every island.
    /// Nothing for a companion that has no walker yet or whose character is unknown.
    ///
    /// Drawing has effects beyond what is returned: it records where the companion is on screen
    /// (`companion_targets`, which a jump and the rewards aim at) and draws on the island's combat
    /// budget and the Ubermode effects' slots, so the order of calls matters.
    pub(super) fn actor(
        &mut self,
        m: &Member,
        at: &Clearing,
        combat_budget: &mut companion_hub::combat::Budget,
        window: &mut Window,
    ) -> Option<Actor> {
        let Clearing { t, c, camp_y, arena, origin, biome, projection, reduced, combat_now, dragging } = *at;
        let (cam, viewport, s) = (self.camera, self.viewport, self.camera.zoom);
        let u = |n: f64| px((n * s) as f32);
        let key = m.key();
        let w = self.walkers.get(&key)?;
        let ch = self.roster.characters.get(&m.character)?;
        let own = w.bounds(&self.bounds);
        let [bx, by, bw, bh] = own;
        let blocked = m.state.as_deref() == Some("blocked");
        // Keep one signal beside the quest badge. A pending decision takes priority over unread mail.
        let signal = if let Some(ask) = self.reports.pending().get(&m.terminal) {
            Some(if ask.questions.is_some() {
                "app/assets/ui/sprites/icons/quest-question.png"
            } else {
                "app/assets/ui/sprites/icons/attention-marker.png"
            })
        } else if matches!(m.state.as_deref(), Some("blocked" | "error")) {
            Some("app/assets/ui/sprites/icons/attention-marker.png")
        } else if m.news {
            Some("app/assets/ui/sprites/icons/speech-bubble.png")
        } else {
            self.notified.contains(&key).then_some("app/assets/icons/mail.png")
        };
        let questing = self.questing.contains(&key);
        let encounter = if !self.settings.combat_visuals || dragging == Some(key.as_str()) || crate::skip("encounters") {
            None
        } else {
            self.combat.draw(
                &key,
                &m.project,
                self.quest_efforts.get(&key).copied(),
                signal.is_some() || questing,
                biome,
                Pt { x: w.x + placement::INSET + bx + bw / 2., y: w.y + by + bh },
                Pt { x: w.x + placement::INSET + bx + bw / 2., y: w.y + by },
                companion_hub::combat::choreography::MotionSpace {
                    position: Pt { x: w.x, y: w.y },
                    bounds: own,
                    arena,
                    terrain: self.obstacle_spaces.get(&key).map(|(field, origin)| {
                        let start = Pt { x: origin.x + w.x + placement::INSET + bx + bw / 2., y: origin.y + w.y + by + bh };
                        (*field, start, companion_hub::obstacles::actor_clearance(&w.character, &self.bounds))
                    }),
                },
                combat_budget,
                &self.repo.join("app/assets/combat"),
                &mut self.images,
                s,
                Pt { x: origin.x + (c.x - c.r) * s, y: origin.y + camp_y * s },
                projection,
                combat_now,
                reduced,
                window,
            )
        };
        let frame = encounter.as_ref().map_or_else(|| if blocked { 0 } else { w.frame() }, |d| d.frame);
        let direction = encounter.as_ref().and_then(|d| d.facing).unwrap_or(&w.direction);
        let pose = encounter.as_ref().map_or(Pt::default(), |d| d.offset);
        // Hit the currently drawn frame, including its tiny lunge;
        // snapping to physical pixels never changes logical bounds.
        let drawn = self.bounds.get(&m.character).and_then(|b| b.get(&format!("{direction}-{frame}"))).copied();
        let hopping = (blocked && encounter.is_none() && !reduced).then_some(w.bounce);
        let stance = placement::stance(own, drawn, pose, hopping, self.gestures.carrying(&key), w.y, projection);
        let [bx, by, bw, bh] = stance.body;
        let (hop, held, lift, actor_y) = (stance.hop, stance.held, stance.lift(), stance.actor_y);
        // The actor, across the world and at the top of its clearing.
        let place = Pt { x: t.x - t.r + c.x - c.r + w.x, y: t.y - t.r + camp_y };
        self.companion_targets.insert(m.terminal.clone(), cam.world_point(stance.target(place)));
        let outline = if blocked {
            Some(parse_hex("#ff5c5c"))
        } else if self.selected(&key) {
            Some(parse_hex(&ch.plate))
        } else {
            None
        };
        let actor_width = ch.walk_size + 40.;
        // Everything below is placed in the clearing's box; the actor's own box starts here in it.
        let corner = Pt { x: w.x * s, y: actor_y * s };
        let in_camp = |x: f64, y: f64| Pt { x: corner.x + x * s, y: corner.y + y * s };
        let mut items: Vec<sprites::Item> = vec![];
        let (below, above) = encounter.map(|d| (d.below, d.above)).unwrap_or_default();
        items.extend(below.into_iter().map(|quad| sprites::Item::Paint(sprites::Paint::Quad(quad))));
        // An element of the actor's own (Ubermode only), in the box the actor had as an element.
        let own_element = |element: AnyElement| {
            sprites::Item::Element(
                div().absolute().left(u(w.x)).top(u(actor_y)).w(u(actor_width)).h(u(actor_width)).child(element).into_any_element(),
            )
        };
        if let Some(o) = outline {
            let oa: Hsla = o.into();
            let ring = |inset: f64, radius: f64, width: f64, alpha: f32| {
                let at = in_camp(placement::INSET + bx - inset, by - lift - inset);
                sprites::Item::Paint(sprites::Paint::Ring {
                    rect: [at.x, at.y, (bw + 2. * inset) * s, (bh + 2. * inset) * s],
                    radius: radius * s,
                    width: width * s,
                    color: Hsla { a: alpha, ..oa },
                })
            };
            items.push(ring(5., 8., 3., 0.35));
            items.push(ring(2., 5., 2., if blocked { (0.6 + 0.4 * (hop / 10.0)) as f32 } else { 0.9 }));
        }
        // Picked for an action on several: a gold ring outside the others.
        if self.is_picked(&key) {
            let at = in_camp(placement::INSET + bx - 9., by - lift - 9.);
            items.push(sprites::Item::Paint(sprites::Paint::Ring {
                rect: [at.x, at.y, (bw + 18.) * s, (bh + 18.) * s],
                radius: 12. * s,
                width: 2.5 * s,
                color: parse_hex("#e8c46a").into(),
            }));
        }
        let uber_gain = self.uber_fx.state.local(&key, reduced);
        let foot = stance.foot();
        let aura_scale = (ch.walk_size / 128.).clamp(0.45, 1.5);
        let visible_uber = self.uber_fx.eligible.contains(&key)
            && uber_gain > 0.
            && self.uber_fx.visible < 8
            && placement::near_view(
                Pt { x: origin.x + (c.x - c.r + w.x + foot.x) * s, y: origin.y + (camp_y + actor_y + foot.y) * s },
                (viewport.width, viewport.height),
                [100. * s, 20. * s, 100. * s, 200. * s],
            );
        if visible_uber {
            let fx = c.x - c.r + w.x + foot.x;
            let fy = camp_y + actor_y + foot.y;
            let polygon = self
                .landscape
                .ready
                .get(&t.project)
                .map(|terrain| {
                    terrain
                        .support
                        .iter()
                        .map(|p| {
                            [
                                ((p[0] + t.r - terrain.anchor[0] - fx) / aura_scale + 90.).round() as i32,
                                (((p[1] + t.r - terrain.anchor[1] - fy) / (projection.0 * aura_scale) + 90.) / 2.).round() as i32,
                            ]
                        })
                        .collect()
                })
                .unwrap_or_default();
            items.push(own_element(self.uber_fx.local(&key, foot, polygon, s, projection.0, aura_scale, reduced, window)));
        }
        // Rasters are snapped to device pixels from the actor's box in the window, then placed in the clearing.
        let actor_origin = Pt { x: origin.x + (c.x - c.r + w.x) * s, y: origin.y + (camp_y + actor_y) * s };
        let mut raster =
            |quad: Option<pixels::Quad>| items.extend(quad.map(|q| sprites::Item::Paint(sprites::Paint::Quad(q.shifted(corner)))));
        if self.gestures.menu_target() == Some(key.as_str()) {
            let ring = (bw + 18.).max(48.);
            raster(self.images.file_quad(
                &self.repo.join("app/assets/ui/sprites/completion/world/world_target_ring_48.png"),
                Pt { x: (placement::INSET + bx + bw / 2. - ring / 2.) * s, y: (by + bh - ring / 2.) * s },
                ring * s,
                actor_origin,
                window,
            ));
        }
        // The shadow texture is 24×6. Center it on the feet at every
        // sprite size; a fixed 3px inset leaves large actors floating.
        if !crate::skip("shadows") {
            let shadow_half_height = bw * 0.7 / 8.;
            raster(Some(self.images.shadow_quad(
                Pt { x: (placement::INSET + bx + bw * 0.15) * s, y: (by + bh - shadow_half_height) * s },
                bw * 0.7 * s,
                actor_origin,
                window,
            )));
        }
        let sprite = crate::ui::walk_path(&self.repo, &m.character, &format!("{direction}-{frame}"));
        let sprite_at = Pt { x: (placement::INSET + pose.x) * s, y: (-hop - held + pose.y) * s };
        if visible_uber {
            raster(
                self.images
                    .uber_rim_quad(&sprite, sprite_at, ch.walk_size * s, actor_origin, window)
                    .map(|quad| quad.faded((uber_gain * 0.7) as f32)),
            );
        }
        if !crate::skip("sprites") {
            raster(self.images.file_quad(&sprite, sprite_at, ch.walk_size * s, actor_origin, window));
        }
        if visible_uber {
            items.push(own_element(self.uber_fx.sparks(&key, foot, s, aura_scale, reduced)));
        }
        // On a quest: the quest log's icon, small, over the head (never under 7 px on screen).
        let mut icon = |path: &str, x: f64, y: f64, side: f64, images: &mut pixels::PixelImages| {
            let at = in_camp(x, y);
            items.extend(
                images.native_quad(&self.repo.join(path), at, [side * s, side * s]).map(|q| sprites::Item::Paint(sprites::Paint::Quad(q))),
            );
        };
        let center = placement::INSET + bx + bw / 2.;
        let top = by - lift - 3.;
        let quest_side = f64::max(12., 7. / s);
        let signal_side = f64::max(16., 10. / s);
        let gap = 2. / s;
        if questing {
            let shift = if signal.is_some() { (signal_side + gap) / 2. } else { 0. };
            icon(
                "app/assets/icons/menu/02_quest_journal_32.png",
                center - quest_side / 2. - shift,
                top - quest_side,
                quest_side,
                &mut self.images,
            );
        }
        if let Some(path) = signal {
            let shift = if questing { (quest_side + gap) / 2. } else { 0. };
            icon(path, center - signal_side / 2. + shift, top - signal_side, signal_side, &mut self.images);
        }
        let hit = (!crate::skip("hitboxes")).then(|| {
            let at = in_camp(placement::INSET + bx, by - held);
            sprites::Hit { rect: [at.x, at.y, bw * s, bh * s], key: key.clone(), member: m.clone() }
        });
        // World anchors and labels, painted above every island.
        let Pt { x: wx, y: wy } = stance.corner(place);
        let anchor = (stance.anchor(place), ch.plate.clone());
        // What her fight says comes first. Only the Hub follows fights, so only her pill can tell a wait
        // for a tool from work; her card and her chat say "Working" for both.
        let status = match self.combat.model.get(&key, combat_now).map(|e| e.state) {
            Some(companion_hub::combat::State::NeedsInput | companion_hub::combat::State::Blocked) => world::Status::NeedsYou,
            Some(companion_hub::combat::State::Waiting) => world::Status::Waiting,
            _ => world::Status::of(m.state.as_deref(), m.news),
        };
        let label = sprites::Label {
            left: wx * s,
            top: (wy + ch.walk_size + 2.) * s,
            width: actor_width * s,
            name: one_line(&ch.name),
            name_color: parse_hex(&ch.plate).into(),
            // A waifu with routines has a clock beside its state.
            status: if self.routined.contains(&(m.character.clone(), m.project.clone())) {
                format!("{} ◷", status.glyph()).into()
            } else {
                status.glyph().into()
            },
            status_color: hex(status.color()).into(),
        };
        Some(Actor { items, hit, above, key, anchor, label })
    }

    /// The button went down on a companion: it can be carried from where it stands, and a
    /// release on it is a click.
    pub(super) fn press_companion(&mut self, key: &str, at: gestures::At) {
        match self.walkers.get(key) {
            Some(w) => self.gestures.press_companion(key, at, Pt { x: w.x, y: w.y }),
            None => self.gestures.press_nothing(key),
        }
    }

    /// Lineage links between the companions standing at `anchors` (a point and the plate colour, by
    /// session): dotted, in the parent's colour, a bead running parent → child.
    pub(super) fn lineage_links(&self, anchors: &HashMap<String, (Pt, String)>) -> AnyElement {
        let s = self.camera.zoom;
        let now_ms = self.started.elapsed().as_millis() as f64;
        // A link to or from the selected companion is chunkier and opaque.
        let mut dots: Vec<(f64, f64, f64, f32, String)> = vec![];
        for m in &self.members {
            if m.parent.is_empty() || m.parent == m.key() {
                continue;
            }
            if let (Some((from, plate)), Some((to, _))) = (anchors.get(&m.parent), anchors.get(&m.key())) {
                let bold = self.selected(&m.parent) || self.selected(&m.key());
                for (x, y, sz, bead) in lineage_dots(*from, *to, now_ms, s, bold) {
                    dots.push((x, y, sz, if bead || bold { 1.0 } else { 0.4 }, plate.clone()));
                }
            }
        }
        canvas(
            |_, _, _| (),
            move |b: Bounds<Pixels>, _, window, _| {
                // Islands extend left and above the Hearth at (0, 0). The map's positive
                // layout box misses those dots, so order the layer over the whole visible field.
                if dots.is_empty() {
                    return;
                }
                window.paint_layer(window.content_mask().bounds, |window| {
                    for (x, y, sz, alpha, plate) in &dots {
                        let r =
                            Bounds::new(point(b.origin.x + px((x * s) as f32), b.origin.y + px((y * s) as f32)), size_px(sz * s, sz * s));
                        window.paint_quad(fill(r, color(plate, *alpha)).corner_radii(px((sz * s / 2.0) as f32)));
                    }
                })
            },
        )
        .absolute()
        .size_full()
        .into_any_element()
    }

    /// Letters in flight and the glow around who they are for: above the field,
    /// below the labels, no hit handlers.
    pub(super) fn mail_layer(
        &mut self,
        combat_budgets: &mut HashMap<String, companion_hub::combat::Budget>,
        combat_now: u64,
        reduced: bool,
        window: &mut Window,
    ) -> Div {
        let (cam, viewport, s) = (self.camera, self.viewport, self.camera.zoom);
        let anchors = self.mail_anchors();
        let mail_frame = mail::frame(&self.mail, &|p| anchors.lookup(p), epoch_ms(), reduced);
        let mut mail_layer = div().absolute().left(px(0.)).top(px(0.)).size_full();
        for g in &mail_frame.glows {
            if let Some(member) = self.members.iter().find(|m| m.key() == g.key) {
                let p = cam.world_point(Pt { x: g.x, y: g.y });
                if p.x >= 0.
                    && p.y >= 0.
                    && p.x <= viewport.width
                    && p.y <= viewport.height
                    && combat_budgets.entry(member.project.clone()).or_default().take(false)
                {
                    mail_layer = mail_layer.child(self.combat.signal(
                        &self.repo.join("app/assets/combat"),
                        &mut self.images,
                        Pt { x: g.x, y: g.y - g.h / 2. - 10. },
                        s,
                        Pt { x: -cam.x, y: -cam.y },
                        combat_now,
                        reduced,
                        window,
                    ));
                }
            }
            let mut art = div().absolute().left(px(0.)).top(px(0.));
            for (l, t, w, h, alpha) in mail::glow_rings(g, s) {
                art = art.child(
                    div()
                        .absolute()
                        .left(px(l as f32))
                        .top(px(t as f32))
                        .w(px(w as f32))
                        .h(px(h as f32))
                        .rounded_full()
                        .bg(color(&g.color, f32::from(alpha) / 255.0)),
                );
            }
            mail_layer = mail_layer.child(art);
        }
        let scale = mail::letter_size(s) / 16.;
        let letter_px = if reduced { 16. } else { 10. } * scale;
        for l in &mail_frame.letters {
            if !reduced {
                // The four flight frames occupy the last row. Keep the letter under the talons.
                let wing = (combat_now / 125 % 4) as u32;
                mail_layer = mail_layer.child(self.images.atlas(
                    &self.repo.join("app/assets/icons/mail-owl.png"),
                    8 + wing,
                    [4, 3],
                    l.left,
                    Pt { x: l.x * s - 9. * scale, y: l.y * s - 16. * scale },
                    18. * scale,
                    Pt { x: -cam.x, y: -cam.y },
                    window,
                ));
            }
            mail_layer = mail_layer.child(
                img(self.repo.join("app/assets/icons/mail.png"))
                    .absolute()
                    .left(px(companion_hub::js::round(l.x * s - letter_px / 2.0) as f32))
                    .top(px(companion_hub::js::round(l.y * s - letter_px / 2.0) as f32))
                    .w(px(letter_px as f32))
                    .h(px(letter_px as f32))
                    .opacity(l.opacity as f32),
            );
        }
        mail_layer
    }
}
