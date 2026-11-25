//! The UI adapter owns extent easing and persistence; work/accounting is untouched.
use crate::hub::{HubView, epoch_ms, idle_illumination, navigation};
use companion_hub::ecology::{self, Growth};
use companion_hub::hearth;
use companion_hub::islands::Plan;
use companion_hub::satellite::{Description, Projection};
use companion_hub::scene::WalkBounds;
use companion_hub::world::{Layout, Pt};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Instant;

#[derive(Clone, Serialize, Deserialize)]
struct Home {
    x: f64,
    y: f64,
}
#[derive(Clone)]
struct Destination {
    home: Home,
    radius: f64,
}
#[derive(Serialize, Deserialize)]
struct Island {
    shape: Description,
    homes: BTreeMap<String, Home>,
}
#[derive(Default, Serialize, Deserialize)]
pub(super) struct Satellites {
    islands: BTreeMap<String, Island>,
    #[serde(skip)]
    pub moving: bool,
    #[serde(skip)]
    pub obstacles: HashMap<String, String>,
    #[serde(skip)]
    flora: HashMap<String, BTreeMap<String, Plant>>,
    #[serde(skip)]
    targets: HashMap<String, Destination>,
    #[serde(skip)]
    pub projection: Projection,
    #[serde(skip)]
    requested: HashMap<String, f64>,
    #[serde(skip)]
    ecology_revision: HashMap<String, u64>,
    #[serde(skip)]
    ecology_tick: u64,
    #[serde(skip)]
    pub ecology_us: u64,
    #[serde(skip)]
    sizing: HashMap<String, companion_hub::lifecycle::SizeController>,
}
struct Plant {
    art: companion_hub::islands::Decoration,
    radius: f64,
    from: f32,
    target: f32,
    at: Instant,
    growth: Option<Growth>,
    support_gain: f32,
    key: [u8; 4],
}
impl Plant {
    fn alpha(&self) -> f32 {
        let t = (self.at.elapsed().as_secs_f32() / 0.28).min(1.);
        self.from + (self.target - self.from) * t
    }
}
impl Satellites {
    pub fn sync_flora(&mut self, id: &str, plan: &Plan, reduced: bool) {
        let first = !self.flora.contains_key(id);
        let pool = self.flora.entry(id.into()).or_default();
        // Unsupported plants leave before terrain withdrawal, without a ghost fade.
        pool.retain(|_, p| plan.decorations.iter().any(|d| d.zone == p.art.zone && d.asset == p.art.asset));
        let now = epoch_ms() as u64;
        let e = ecology::input(*self.requested.get(id).unwrap_or(&plan.radius));
        for d in &plan.decorations {
            let p = pool.entry(d.zone.clone()).or_insert_with(|| Plant {
                art: d.clone(),
                radius: plan.radius,
                from: if first || reduced { 1. } else { 0. },
                target: 1.,
                at: Instant::now(),
                support_gain: 1.,
                growth: {
                    let family = ecology::family(&d.asset);
                    let thresholds = family
                        .map(|f| {
                            let t = ecology::catalogue().biomes[&plan.habitat].thresholds;
                            if f.frames.len() == 2 { vec![t[0], t[2]] } else { t.to_vec() }
                        })
                        .or_else(|| {
                            ecology::companion_threshold(&plan.habitat, d.ecosystem_origin.as_deref().unwrap_or(&d.asset)).map(|t| vec![t])
                        });
                    if d.role == "landmark" {
                        None // Established landmark scale/opacity is independent of shell demand.
                    } else {
                        thresholds.map(|thresholds| {
                            let ceiling = if family.is_some() && d.role != "feature" {
                                1 + (companion_hub::js::hash_seed(&d.zone) % 2) as usize
                            } else {
                                thresholds.len()
                            }
                            .min(thresholds.len())
                            .min(d.growth_ceiling.unwrap_or(3));
                            Growth::new(&d.zone, thresholds, ceiling, e, first, now)
                        })
                    }
                },
                key: [0; 4],
            });
            p.support_gain = if d.role == "landmark" {
                1.
            } else {
                let foot = [d.placed.foot_x, d.placed.foot_y];
                let supports =
                    companion_hub::ecosystem::prop(&d.asset).map(|p| p.supports.clone()).unwrap_or_else(|| vec![[0., 0., 14., 14.]]);
                let mut margin = f64::INFINITY;
                for [cx, cy, rx, ry] in supports {
                    for i in 0..24 {
                        let a = i as f64 / 24. * std::f64::consts::TAU;
                        let q = [foot[0] + cx + rx * a.cos(), foot[1] + cy + ry * a.sin()];
                        for (a, b) in plan.outline.iter().zip(plan.outline.iter().cycle().skip(1)).take(plan.outline.len()) {
                            let dx = b[0] - a[0];
                            let dy = b[1] - a[1];
                            let t = (((q[0] - a[0]) * dx + (q[1] - a[1]) * dy) / (dx * dx + dy * dy).max(0.001)).clamp(0., 1.);
                            margin = margin.min((q[0] - a[0] - t * dx).hypot(q[1] - a[1] - t * dy));
                        }
                    }
                }
                ((margin - 6.) / 24.).clamp(0., 1.) as f32
            };
            if p.target == 0. {
                p.from = p.alpha();
                p.target = 1.;
                p.at = Instant::now();
            }
            if let Some(g) = &mut p.growth {
                let ordinary_ceiling = if ecology::family(&d.asset).is_some() && d.role != "feature" {
                    1 + (companion_hub::js::hash_seed(&d.zone) % 2) as usize
                } else {
                    g.thresholds.len()
                };
                g.ceiling = ordinary_ceiling.min(d.growth_ceiling.unwrap_or(3));
                if g.stage > g.ceiling {
                    g.limit(g.ceiling, now, true);
                }
            }
            p.art = d.clone();
            p.radius = plan.radius;
            p.key = p.growth.as_ref().map_or([0; 4], |g| g.key(now));
            if reduced {
                p.from = p.target;
            }
        }
        pool.retain(|_, p| p.target > 0. || p.alpha() > 0.);
    }
    pub fn plants(&self, id: &str) -> Vec<(&companion_hub::islands::Decoration, f64, f32)> {
        let mut out: Vec<_> = self
            .flora
            .get(id)
            .into_iter()
            .flat_map(|p| p.values())
            .filter(|p| p.alpha() > 0.)
            .map(|p| {
                (
                    &p.art,
                    p.radius,
                    p.alpha()
                        * p.support_gain
                        * if ecology::family(&p.art.asset).is_none() {
                            p.growth.as_ref().map_or(1., |g| 1. - g.weights(epoch_ms() as u64)[0])
                        } else {
                            1.
                        },
                )
            })
            .collect();
        out.sort_by(|(a, r, _), (b, s, _)| (a.placed.foot_y - r).total_cmp(&(b.placed.foot_y - s)));
        out
    }
    pub fn fade_key(&self, id: &str) -> u64 {
        if self.flora.get(id).is_some_and(|p| p.values().any(|p| p.from != p.target && p.at.elapsed().as_secs_f32() < 0.32)) {
            epoch_ms() as u64 / 33 + 1
        } else {
            *self.ecology_revision.get(id).unwrap_or(&0)
        }
    }
    pub fn mixture(&self, project: &str, candidate: &str) -> Option<(&'static ecology::Family, [u8; 4])> {
        let plant = self.flora.get(project)?.get(candidate)?;
        Some((ecology::family(&plant.art.asset)?, plant.growth.as_ref()?.key(epoch_ms() as u64)))
    }
    pub fn ecology_debug(&self) -> String {
        let now = epoch_ms() as u64;
        let plants: Vec<_> = self.flora.values().flat_map(|p| p.values()).collect();
        format!(
            " ecology_candidates={} ecology_fades={} ecology_us={} ecosystem_migrated={} ecosystem_landmarks={}",
            plants.len(),
            plants.iter().filter(|p| p.growth.as_ref().is_some_and(|g| g.fading(now))).count(),
            self.ecology_us,
            plants.iter().filter(|p| p.art.ecosystem_origin.is_some()).count(),
            plants.iter().filter(|p| p.art.role == "landmark" && p.growth.as_ref().is_some_and(|g| g.stage > 0)).count()
        )
    }
    pub fn step_ecology(&mut self, reduced: bool) -> bool {
        let started = Instant::now();
        let now = epoch_ms() as u64;
        if now.saturating_sub(self.ecology_tick) < 80 {
            return false;
        }
        self.ecology_tick = now;
        let mut changed = false;
        for (id, pool) in &mut self.flora {
            let radius = *self.requested.get(id).unwrap_or(&240.);
            let e = ecology::input(radius);
            let mut active = pool.values().filter(|p| p.growth.as_ref().is_some_and(|g| g.fading(now))).count();
            let mut keys: Vec<_> = pool.keys().cloned().collect();
            if !keys.is_empty() {
                let shift = (now / 80) as usize % keys.len();
                keys.rotate_left(shift);
            }
            let mut dirty = false;
            for key in keys {
                let p = pool.get_mut(&key).unwrap();
                if let Some(g) = &mut p.growth {
                    let was = g.fading(now);
                    g.update(
                        e,
                        now,
                        (p.art.placed.foot_x - p.radius).hypot(p.art.placed.foot_y - p.radius) < radius * 0.96,
                        reduced,
                        active < 4,
                    );
                    if !was && g.fading(now) {
                        active += 1;
                    }
                    let key = g.key(now);
                    dirty |= p.key != key;
                    p.key = key;
                }
            }
            if dirty {
                *self.ecology_revision.entry(id.clone()).or_default() += 1;
                changed = true;
            }
        }
        self.ecology_us = started.elapsed().as_micros() as u64;
        changed
    }

    pub fn load(home: &std::path::Path) -> Self {
        let mut state: Self = std::fs::read_to_string(home.join("satellite-terrain.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        let mut migrated = false;
        for island in state.islands.values_mut() {
            if island.shape.landmark.is_none() {
                island.shape.landmark = Some(companion_hub::ecosystem::LandmarkSlot::new(island.shape.seed));
                migrated = true;
            }
        }
        if migrated {
            state.save(home);
        }
        state.islands.retain(|_, s| s.shape.valid() && s.homes.values().all(|p| p.x.is_finite() && p.y.is_finite()));
        if crate::SELFTEST.load(std::sync::atomic::Ordering::Relaxed)
            && let Ok(d) = std::env::var("WAIFU_SATELLITE_DEPTH").unwrap_or_default().parse::<f64>()
            && (0.55..=0.65).contains(&d)
        {
            state.projection = Projection(d);
        }
        state
    }
    /// What is written down: every island but the debug ones, which are gone with the session.
    fn saved(&self) -> serde_json::Result<Vec<u8>> {
        if !self.islands.keys().any(|project| super::debug_islands::is_debug(project)) {
            return serde_json::to_vec(self);
        }
        let mut value = serde_json::to_value(self)?;
        if let Some(islands) = value.get_mut("islands").and_then(|i| i.as_object_mut()) {
            islands.retain(|project, _| !super::debug_islands::is_debug(project));
        }
        serde_json::to_vec(&value)
    }
    fn save(&self, home: &std::path::Path) {
        if let Ok(data) = self.saved() {
            let tmp = home.join("satellite-terrain.json.tmp");
            if std::fs::create_dir_all(home).and_then(|_| std::fs::write(&tmp, data)).is_ok() {
                let _ = std::fs::rename(tmp, home.join("satellite-terrain.json"));
            }
        }
    }
    pub fn reseed(&mut self, project: &str, home: &std::path::Path) -> std::io::Result<()> {
        let old = self.islands.remove(project);
        let seed = old.as_ref().map_or(0, |i| i.shape.seed);
        let mut shape = Description::new(&format!("{project}:reseed:{seed}:{}", epoch_ms()));
        if shape.seed == seed {
            shape = Description::with_family(seed.wrapping_add(1), shape.family);
        }
        self.islands.insert(project.into(), Island { shape, homes: BTreeMap::new() });
        let result = (|| {
            std::fs::create_dir_all(home)?;
            let data = self.saved()?;
            let temp = home.join("satellite-terrain.json.tmp");
            std::fs::write(&temp, data)?;
            std::fs::rename(temp, home.join("satellite-terrain.json"))
        })();
        if result.is_err() {
            self.islands.remove(project);
            if let Some(old) = old {
                self.islands.insert(project.into(), old);
            }
        } else {
            self.flora.remove(project);
            self.ecology_revision.remove(project);
        }
        result
    }
    pub fn arrange(&self, mut layout: Layout, centres: &mut HashMap<String, Pt>) -> Layout {
        let mut reserve = layout.clone();
        for t in &mut reserve.projects {
            t.r = t
                .camps
                .iter()
                .map(|c| {
                    self.targets
                        .get(&c.path)
                        .map_or((c.x - t.r).hypot(c.y - t.r) + c.r + 28., |d| d.home.x.hypot(d.home.y) + d.radius + 28.)
                })
                .fold(t.r, f64::max);
        }
        reserve = hearth::arrange(reserve, centres);
        for (t, r) in layout.projects.iter_mut().zip(&reserve.projects) {
            t.x = r.x;
            t.y = r.y;
        }
        layout.width = reserve.width;
        layout.height = reserve.height;
        layout
    }
    pub fn retain_flora(&mut self, live: &HashSet<String>) {
        self.flora.retain(|id, _| live.contains(id));
    }
    pub fn establish_landmark(&mut self, project: &str, biome: &str, home: &std::path::Path) {
        let changed =
            self.islands.get_mut(project).and_then(|i| i.shape.landmark.as_mut()).is_some_and(|s| s.established.insert(biome.into()));
        if changed {
            self.save(home);
        }
    }
    pub fn description(&self, project: &str) -> &Description {
        &self.islands[project].shape
    }
    pub fn reconcile(&mut self, mut desired: Layout, old: Option<&Layout>, home: &std::path::Path, bounds: &WalkBounds) -> Layout {
        let mut dirty = false;
        self.targets.clear();
        self.requested.retain(|k, _| desired.projects.iter().any(|t| &t.project == k));
        self.ecology_revision.retain(|k, _| desired.projects.iter().any(|t| &t.project == k));

        for t in &mut desired.projects {
            let island = self.islands.entry(t.project.clone()).or_insert_with(|| {
                dirty = true;
                Island {
                    shape: Description::new(&if crate::SELFTEST.load(std::sync::atomic::Ordering::Relaxed) {
                        std::env::var("WAIFU_ECOLOGY_SEED").map_or(t.project.clone(), |seed| format!("ecology-review:{seed}:{}", t.project))
                    } else {
                        t.project.clone()
                    }),
                    homes: BTreeMap::new(),
                }
            });
            let previous = old.and_then(|l| l.projects.iter().find(|p| p.project == t.project));
            let desired_r = t.r;
            // Keep established slots whenever they still fit. Growing a clearing
            // may require moving its target outward; the live boundary and its
            // occupants follow gradually below, never jumping to the target.
            let mut reserved: Vec<(Home, f64)> = vec![];
            for c in &mut t.camps {
                let radius = c.r;
                let clearance = c
                    .members
                    .iter()
                    .map(|m| companion_hub::obstacles::actor_clearance(&m.character, bounds))
                    .fold(companion_hub::obstacles::ACTOR_CLEARANCE, f64::max);
                let minimum_radius =
                    c.members.iter().map(|m| companion_hub::scene::standing_radius(&m.character, bounds) + 8.).fold(0., f64::max);
                let preferred = island.homes.get(&c.path).cloned().unwrap_or(Home { x: c.x - desired_r, y: c.y - desired_r });
                let clear = |p: &Home| {
                    p.x.hypot(p.y) >= radius + companion_hub::resonance::SANCTUARY
                        && self
                            .obstacles
                            .get(&t.project)
                            .and_then(|biome| companion_hub::obstacles::Field::of(biome, island.shape.seed))
                            .is_none_or(|f| {
                                f.clear(Pt { x: p.x, y: p.y }, clearance.max(64.))
                                    && f.route(Pt::default(), Pt { x: p.x, y: p.y }, clearance)
                            })
                        && reserved.iter().all(|(q, r)| (p.x - q.x).hypot(p.y - q.y) >= radius + r + 24.)
                };
                let mut target = preferred.clone();
                if !clear(&target) {
                    let angle = preferred.y.atan2(preferred.x);
                    // Prefer the current direction. Only move around the origin
                    // when another clearing occupies the radial route.
                    'search: for ring in 0..256 {
                        for k in 0..72 {
                            let step = if k % 2 == 0 { k as f64 / 2. } else { -(k as f64 + 1.) / 2. };
                            let a = angle + step / 72. * std::f64::consts::TAU;
                            let r =
                                preferred.x.hypot(preferred.y).max(radius + companion_hub::resonance::SANCTUARY + 12.) + ring as f64 * 24.;
                            let candidate = Home { x: r * a.cos(), y: r * a.sin() };
                            if clear(&candidate) {
                                target = candidate;
                                break 'search;
                            }
                        }
                    }
                }
                if !island.homes.contains_key(&c.path) {
                    island.homes.insert(c.path.clone(), target.clone());
                    dirty = true;
                }
                reserved.push((target.clone(), radius));
                self.targets.insert(c.path.clone(), Destination { home: target.clone(), radius });
                if let Some(old_c) = previous.and_then(|p| p.camps.iter().find(|p| p.path == c.path)) {
                    c.x = old_c.x - previous.unwrap().r;
                    c.y = old_c.y - previous.unwrap().r;
                    // Otherwise an oversized newcomer cannot fit in even the
                    // first growth step, preventing the arena from ever growing.
                    c.r = old_c.r.max(minimum_radius);
                } else {
                    c.x = target.x;
                    c.y = target.y;
                }
            }
            let requested = t
                .camps
                .iter()
                .filter_map(|c| self.targets.get(&c.path))
                .map(|d| d.home.x.hypot(d.home.y) + d.radius + 28.)
                .fold(150., f64::max);
            self.requested.insert(t.project.clone(), requested);
            let required = t.camps.iter().map(|c| c.x.hypot(c.y) + c.r + 28.).fold(150., f64::max);
            t.r = previous.map_or(required, |p| p.r.max(required));
            for c in &mut t.camps {
                c.x += t.r;
                c.y += t.r;
            }
        }
        if dirty {
            self.save(home);
        }
        self.moving = true;
        desired
    }
}
/// How much of the way to its target a clearing travels in one step of `dt` seconds, `distance` away
/// and growing by `growth`. While one of its waifus holds her ground (`held`: an encounter, a
/// question, the pointer), it travels only as far as it grows: the old circle stays inside the new
/// one, so she stays inside it too. Not travelling at all would keep a clearing that must move to
/// grow at its old size for as long as anyone there works.
fn travel_fraction(dt: f64, distance: f64, growth: f64, held: bool) -> f64 {
    if distance <= 0.001 {
        return 0.;
    }
    let fraction = (dt * 32. / distance).min(1.);
    if held { fraction.min(growth.max(0.) / distance) } else { fraction }
}

impl HubView {
    pub(crate) fn satellite_diagnostic(&self) -> serde_json::Value {
        let projects: Vec<_> = self
            .layout
            .iter()
            .flat_map(|l| &l.projects)
            .map(|t| {
                let camps: Vec<_> = t
                    .camps
                    .iter()
                    .map(|c| {
                        let workers: Vec<_> = c
                            .members
                            .iter()
                            .filter_map(|m| {
                                self.walkers.get(&m.key()).map(|w| {
                                    let fit = w.fit(&self.bounds, c.r * 2., c.r * 2., w.x, w.y);
                                    serde_json::json!({"key":m.key(),"at":[c.x-t.r-c.r+w.x,c.y-t.r-c.r+w.y],
                        "outside":(fit.x-w.x).hypot(fit.y-w.y), "in_obstacle":self.obstacle_spaces.get(&m.key()).is_some_and(|(f,o)|!navigation::safe(w,&self.bounds,*f,*o))})
                                })
                            })
                            .collect();
                        serde_json::json!({"path":c.path,"at":[c.x-t.r,c.y-t.r],"r":c.r,"workers":workers})
                    })
                    .collect();
                let plants: Vec<_> = self
                    .satellites
                    .plants(&t.project)
                    .iter()
                    .map(|(d, r, a)| { let mix=self.satellites.mixture(&t.project,&d.zone); serde_json::json!({"id":d.zone,"asset":d.asset,"role":d.role,"scale":companion_hub::ecosystem::prop(&d.asset).map_or(1.,|p|d.placed.w/p.asset.width),"at":[d.placed.foot_x-r,d.placed.foot_y-r],"alpha":a,"family":mix.map(|(f,_)|f.id.strip_prefix("ecosystem:").unwrap_or(&f.id)),"weights":mix.map(|(_,w)|w)}) })
                    .collect();
                serde_json::json!({"project":t.project,"seed":self.satellites.description(&t.project).seed,
                "idle_accents":self.idle_accents(&t.project).iter().map(|a|serde_json::json!({"id":a.zone,"mask":a.material.mask,"ground_pool":format!("{:?}",a.pool)})).collect::<Vec<_>>(),
                "lifecycle":self.lifecycle.states.get(&t.project).map(|p|serde_json::json!({"present":p.present,"coverage":p.coverage,"ground":p.ground(),"props":p.props()})),"idle_spire":idle_illumination::enabled(&self.settings),"origin":[t.x,t.y],"r":t.r,"requested_radius":self.satellites.requested.get(&t.project),"camps":camps,"plants":plants})
            })
            .collect();
        serde_json::json!({"projects":projects,"moving":self.satellites.moving,"background":self.atmosphere.diagnostic(),"weather":self.weather.diagnostic(),"sky":self.sky.diagnostic(),"lighting":self.lighting.diagnostic(),"uber":serde_json::json!({"sources":self.uber_fx.state.ids,"gain":self.uber_fx.state.gain(self.settings.reduced_motion),"local_groups":self.uber_fx.visible,"particles":self.uber_fx.particles,"lightning":self.uber_fx.state.lightning(self.settings.reduced_motion),"held":self.uber_fx.held,"target":self.uber_fx.target}),"resonance_flow":self.flow_diagnostic(),"pillars":self.pillar_diagnostic(),
            "lifecycle_fragments":self.lifecycle.fragments,"generated":self.landscape.generated,"pending":self.landscape.pending.len(),
            "camera":[self.camera.x,self.camera.y,self.camera.zoom]})
    }

    /// Existing actors keep their ground coordinates when an arena's local box changes.
    pub(super) fn step_satellites(&mut self, dt: f64) -> bool {
        let Some(layout) = &mut self.layout else {
            return false;
        };
        let mut changed = false;
        let mut moving = false;
        for t in &mut layout.projects {
            if !self.lifecycle.present(&t.project) {
                continue;
            }
            let old_r = t.r;
            for c in &mut t.camps {
                let Some(target) = self.satellites.targets.get(&c.path) else { continue };
                let blocked = c.members.iter().any(|m| {
                    self.combat.model.active.get(&m.key()).is_some_and(|e| e.visible(epoch_ms() as u64))
                        || m.state.as_deref() == Some("blocked")
                        || self.gestures.pressed() == Some(m.key().as_str())
                });
                let control = self
                    .satellites
                    .sizing
                    .entry(c.path.clone())
                    .or_insert_with(|| companion_hub::lifecycle::SizeController::new(c.r / (c.r + 256.)));
                let eased = control.update(target.radius / (target.radius + 256.), dt, blocked).min(0.999);
                let wanted = eased * 256. / (1. - eased);
                let delta = (wanted - c.r).clamp(-dt * 32., dt * 48.);
                let travel = Pt { x: target.home.x - (c.x - old_r), y: target.home.y - (c.y - old_r) };
                let distance = travel.x.hypot(travel.y);
                let fraction = travel_fraction(dt, distance, delta, blocked);
                let shift = Pt { x: travel.x * fraction, y: travel.y * fraction };
                if delta.abs() < 0.001 && distance < 0.001 {
                    moving |= control.active(target.radius / (target.radius + 256.));
                    continue;
                }
                moving = true;
                if delta.abs() < 0.001 && shift.x.hypot(shift.y) < 0.001 {
                    continue; // held where it is until she is free
                }
                // Preserve the spire sanctuary even during the interpolation.
                let next =
                    (c.r + delta).min((c.x - old_r + shift.x).hypot(c.y - old_r + shift.y) - companion_hub::resonance::SANCTUARY).max(48.);
                let delta = next - c.r;
                let rebase = Pt { x: delta - shift.x, y: delta - shift.y };
                let mut safe = true;
                for m in &c.members {
                    let key = m.key();
                    let Some(w) = self.walkers.get_mut(&key) else { continue };
                    let fitted = w.fit(&self.bounds, next * 2., next * 2., w.x + rebase.x, w.y + rebase.y);
                    if (fitted.x - w.x - rebase.x).hypot(fitted.y - w.y - rebase.y) > 0.05 {
                        safe = false;
                        // Route towards the future centre using the existing
                        // supported ground, before letting the boundary retreat.
                        let [bx, by, bw, bh] = w.bounds(&self.bounds);
                        let goal =
                            w.fit(&self.bounds, c.r * 2., c.r * 2., c.r + travel.x - 20. - bx - bw / 2., c.r + travel.y - by - bh / 2.);
                        w.target = if let Some((field, origin)) = self.obstacle_spaces.get(&key) {
                            navigation::waypoint(w, &self.bounds, c.r * 2., *field, *origin, goal)
                        } else {
                            Some(goal)
                        };
                    }
                    if delta < shift.x.hypot(shift.y) - 0.000001
                        && (self.combat.model.active.get(&key).is_some_and(|e| e.visible(epoch_ms() as u64))
                            || m.state.as_deref() == Some("blocked")
                            || self.gestures.pressed() == Some(key.as_str()))
                    {
                        safe = false;
                    }
                }
                if !safe {
                    continue;
                }
                c.r = next;
                c.x += shift.x;
                c.y += shift.y;
                for m in &c.members {
                    if let Some(w) = self.walkers.get_mut(&m.key()) {
                        w.x += rebase.x;
                        w.y += rebase.y;
                        self.gestures.clearing_moved(&m.key(), rebase.x, rebase.y);
                        if let Some(p) = &mut w.target {
                            p.x += rebase.x;
                            p.y += rebase.y;
                        }
                    }
                    self.member_arenas.insert(m.key(), next * 2.);
                }
                changed = true;
            }
            let required = t.camps.iter().map(|c| (c.x - old_r).hypot(c.y - old_r) + c.r + 28.).fold(150., f64::max);
            let next = if required > old_r { required } else { old_r + (required - old_r).max(-dt * 38.) };
            if (next - old_r).abs() > 0.001 {
                moving = true;
                changed = true;
                t.r = next;
                for c in &mut t.camps {
                    c.x += next - old_r;
                    c.y += next - old_r;
                }
            }
        }
        // Publish the exact final extent even if the last delta was smaller
        // than the geometry cache's sampling threshold.
        changed |= self.satellites.moving && !moving;
        self.satellites.moving = moving;
        if changed {
            self.stale.geometry_changed();
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use companion_hub::scene::Walker;
    use companion_hub::world::{self, Member};

    fn desired(count: usize) -> Layout {
        let members: Vec<_> = (0..count)
            .map(|i| Member {
                terminal: format!("test{i}"),
                spawn: "1".into(),
                character: "mina".into(),
                project: "/test/project".into(),
                worktree: "/test/project/tree".into(),
                name: "Tree".into(),
                state: Some("idle".into()),
                news: false,
                parent: "".into(),
                agent: "codex".into(),
            })
            .collect();
        world::reserve_origins(world::layout(&world::group(&members), 1200., 800.), companion_hub::resonance::SANCTUARY)
    }
    #[test]
    fn debug_islands_are_not_written_down() {
        let mut state = Satellites::default();
        for project in ["/a", "debug://debug-1"] {
            state.islands.insert(project.into(), Island { shape: Description::new(project), homes: BTreeMap::new() });
        }
        let saved: serde_json::Value = serde_json::from_slice(&state.saved().unwrap()).unwrap();
        let islands = saved["islands"].as_object().unwrap();
        assert_eq!(islands.keys().collect::<Vec<_>>(), vec!["/a"]);
        // Only the file leaves them out: on the field they are islands like any other.
        assert_eq!(state.islands.len(), 2);
    }
    #[test]
    fn reseed_persists_only_the_selected_island_and_rolls_back_errors() {
        let home = std::env::temp_dir().join(format!("waifu-reseed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let mut state = Satellites::default();
        state.reseed("/a", &home).unwrap();
        state.reseed("/b", &home).unwrap();
        let a = state.description("/a").seed;
        let b = state.description("/b").seed;
        state.reseed("/a", &home).unwrap();
        assert_ne!(state.description("/a").seed, a);
        assert_eq!(state.description("/b").seed, b);
        let loaded = Satellites::load(&home);
        assert_eq!(serde_json::to_value(loaded.description("/a")).unwrap(), serde_json::to_value(state.description("/a")).unwrap());
        assert_eq!(loaded.description("/b").seed, b);
        let seed = state.description("/a").seed;
        let file = home.join("not-a-directory");
        std::fs::write(&file, b"test").unwrap();
        assert!(state.reseed("/a", &file).is_err());
        assert_eq!(state.description("/a").seed, seed);
        std::fs::remove_dir_all(home).unwrap();
    }
    #[test]
    fn membership_growth_and_reload_keep_the_same_shape_and_camp_origin() {
        let home = std::env::temp_dir().join(format!("satellite-homes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let mut state = Satellites::load(&home);
        let first = state.reconcile(desired(1), None, &home, &WalkBounds::new());
        let seed = state.description("/test/project").seed;
        let at = |l: &Layout| {
            let t = &l.projects[0];
            (t.camps[0].x - t.r, t.camps[0].y - t.r)
        };
        let bigger = state.reconcile(desired(12), Some(&first), &home, &WalkBounds::new());
        assert_eq!(at(&first), at(&bigger));
        assert_eq!(
            first.projects[0].camps[0].r, bigger.projects[0].camps[0].r,
            "reconciliation must not teleport existing occupants to a new arena"
        );
        let mut reloaded = Satellites::load(&home);
        let again = reloaded.reconcile(desired(1), None, &home, &WalkBounds::new());
        assert_eq!(seed, reloaded.description("/test/project").seed);
        assert_eq!(at(&first), at(&again));
        std::fs::remove_dir_all(home).unwrap();
    }
    #[test]
    fn crowded_targets_reserve_the_spire_and_other_worktrees() {
        let home = std::env::temp_dir().join(format!("satellite-crowds-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let mut state = Satellites::load(&home);
        let mut before = None;
        for counts in [[1, 1, 1], [24, 1, 6], [1, 32, 6], [1, 1, 1]] {
            let mut layout = desired(1);
            let first = layout.projects[0].camps[0].clone();
            layout.projects[0].camps = (0..3)
                .map(|i| {
                    let mut c = first.clone();
                    c.path = format!("/test/project/tree-{i}");
                    c.r = (64_f64.powi(2) + (counts[i] - 1) as f64 * 55_f64.powi(2)).sqrt();
                    c
                })
                .collect();
            let next = state.reconcile(layout, before.as_ref(), &home, &WalkBounds::new());
            let targets: Vec<_> = state.targets.values().collect();
            for (i, d) in targets.iter().enumerate() {
                assert!(d.home.x.hypot(d.home.y) >= d.radius + companion_hub::resonance::SANCTUARY);
                for e in targets.iter().skip(i + 1) {
                    assert!((d.home.x - e.home.x).hypot(d.home.y - e.home.y) >= d.radius + e.radius + 23.99);
                }
            }
            before = Some(next);
        }
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn terrain_obstacles_reserve_connected_encounter_clearings() {
        let home = std::env::temp_dir().join(format!("swamp-homes-{}", std::process::id()));
        for biome in ["poison_swamp", "volcano"] {
            for seed in 0..20 {
                let mut state = Satellites::default();
                state.obstacles.insert("/test/project".into(), biome.into());
                state.islands.insert(
                    "/test/project".into(),
                    Island { shape: Description::with_family(seed, companion_hub::satellite::Family::Shelf), homes: BTreeMap::new() },
                );
                let mut layout = desired(1);
                let template = layout.projects[0].camps[0].clone();
                layout.projects[0].camps = [64., 100., 140., 64.]
                    .iter()
                    .enumerate()
                    .map(|(i, &r)| {
                        let mut c = template.clone();
                        c.path = format!("tree-{i}");
                        c.r = r;
                        c
                    })
                    .collect();
                state.reconcile(layout, None, &home, &WalkBounds::new());
                let field = companion_hub::obstacles::Field::of(biome, seed).unwrap();
                for target in state.targets.values() {
                    let at = Pt { x: target.home.x, y: target.home.y };
                    assert!(field.clear(at, 64.), "encounter on water for seed {seed}");
                    assert!(field.route(Pt::default(), at, companion_hub::obstacles::ACTOR_CLEARANCE), "isolated camp for seed {seed}");
                }
            }
        }
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn cosmic_newcomers_fit_existing_camps_and_spawn_on_supported_ground() {
        let bounds: WalkBounds = serde_json::from_str(include_str!("../../../../assets/walk-bounds.json")).unwrap();
        let home = std::env::temp_dir().join(format!("cosmic-homes-{}", std::process::id()));
        for biome in ["poison_swamp", "volcano"] {
            for seed in 0..6 {
                for character in ["nyalathotep", "shub-niggurath", "azathoth", "yog-sothoth", "cthuga", "gathanothoa"] {
                    let mut state = Satellites::default();
                    state.obstacles.insert("/test/project".into(), biome.into());
                    state.islands.insert(
                        "/test/project".into(),
                        Island { shape: Description::with_family(seed, companion_hub::satellite::Family::Shelf), homes: BTreeMap::new() },
                    );
                    let first = state.reconcile(desired(1), None, &home, &bounds);
                    let mut larger = desired(1);
                    larger.projects[0].camps[0].members[0].character = character.into();
                    larger = world::reserve_origins_with_bounds(larger, companion_hub::resonance::SANCTUARY, &bounds);
                    for old in [None, Some(&first)] {
                        let current = state.reconcile(larger.clone(), old, &home, &bounds);
                        let t = &current.projects[0];
                        let c = &t.camps[0];
                        let arena = c.r * 2.;
                        let origin = Pt { x: c.x - t.r - c.r, y: c.y - t.r - c.r };
                        let field = companion_hub::obstacles::Field::of(biome, seed).unwrap();
                        let mut w = Walker::new("test0:1", character, 0, 1, arena);
                        navigation::spawn(&mut w, &bounds, arena, field, origin);
                        assert!(
                            navigation::safe(&w, &bounds, field, origin),
                            "{character} on {biome}, seed {seed}, existing={}, arena={arena}, origin={origin:?}, walker={w:?}",
                            old.is_some()
                        );
                        let fit = w.fit(&bounds, arena, arena, w.x, w.y);
                        assert!((fit.x - w.x).hypot(fit.y - w.y) < 0.001, "new large sprite must fit before arena easing starts");
                    }
                }
            }
        }
        std::fs::remove_dir_all(home).unwrap();
    }

    /// A clearing made for one waifu, close to the spire, that must move outward to grow for three
    /// still grows while one of them fights: each step it moves no further than it
    /// grows, so the circle it had stays inside the one it gets.
    #[test]
    fn a_clearing_grows_while_one_of_its_waifus_fights() {
        let target: (f64, f64, f64) = (160., 347., 122.);
        let (mut x, mut y, mut r): (f64, f64, f64) = (12., 142., 64.);
        let mut control = companion_hub::lifecycle::SizeController::new(r / (r + 256.));
        for _ in 0..(60 * 30) {
            let dt = 1. / 30.;
            let eased = control.update(target.2 / (target.2 + 256.), dt, true).min(0.999);
            let growth = (eased * 256. / (1. - eased) - r).clamp(-dt * 32., dt * 48.);
            let (tx, ty) = (target.0 - x, target.1 - y);
            let distance = tx.hypot(ty);
            let fraction = travel_fraction(dt, distance, growth, true);
            let (sx, sy) = (tx * fraction, ty * fraction);
            let next = (r + growth).min((x + sx).hypot(y + sy) - companion_hub::resonance::SANCTUARY).max(48.);
            assert!(sx.hypot(sy) <= next - r + 1e-9, "moved {} but grew {}", sx.hypot(sy), next - r);
            (x, y, r) = (x + sx, y + sy, next);
        }
        let wanted = 0.3 * 256. / 0.7; // the size controller's step for 122 px
        assert!((r - wanted).abs() < 0.5, "a minute of fighting and the clearing is {r:.0} px, not {wanted:.0}");
        // Free again, it travels the rest of the way at its usual pace.
        assert_eq!(travel_fraction(1. / 30., 100., 0., false), 32. / 30. / 100.);
        assert_eq!(travel_fraction(1. / 30., 100., 0., true), 0.);
    }
}
