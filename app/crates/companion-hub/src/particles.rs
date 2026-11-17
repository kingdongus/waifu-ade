//! Particles: a pooled simulation the Hub steps on its timer and paints in one canvas.
//!
//! How the parts fit:
//! - A [`Look`] says how a particle moves and shows (life, launch velocity, gravity, drag, sway, size,
//!   colours, fades, glow). [`System::look`] interns it and hands back a [`LookId`]; particles carry that
//!   id, not a copy, so a look is stored once however many particles use it.
//! - An emitter ([`EmitterDef`]) is a [`Shape`] in world units, a look and a rate. [`System::sync_emitters`]
//!   takes the whole set each time the world's shape changes and matches them by key: an unchanged
//!   emitter keeps its random stream and its fractional carry, a new or moved one starts in steady state
//!   (prewarmed; a moved one's particles go with its old place), a vanished one stops while its particles
//!   finish their lives. An emitter back in view after a rest refills the stretch it left empty.
//! - [`System::burst`] throws a one-off handful (for events) with any look.
//! - [`System::set_density`] scales every emitter's rate and every burst (the Settings slider).
//! - [`System::step`] moves everything by `dt` and lets emitters near the view emit; [`System::sprites`]
//!   writes what the view shows into a caller's buffer.
//!
//! Costs: particles live in one `Vec` reserved to the cap and die by `swap_remove`, so a running system
//! does not allocate; the per-look damping is computed once per step, not per particle; emitters out of
//! reach of the view emit nothing; the random numbers are a xorshift, not the JS-faithful generator the
//! island generators need. Everything is `f32` and deterministic for a given sequence of calls.

use crate::js::{hash_seed, parse_hex};

const TAU: f32 = std::f32::consts::TAU;
/// The step used to prewarm new emitters (a 30 Hz timer's).
const PREWARM_DT: f32 = 1.0 / 30.0;

/// A rectangle in world units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn intersects(&self, o: &Rect) -> bool {
        self.x < o.x + o.w && o.x < self.x + self.w && self.y < o.y + o.h && o.y < self.y + self.h
    }
    pub fn contains(&self, x: f32, y: f32, margin: f32) -> bool {
        x >= self.x - margin && x <= self.x + self.w + margin && y >= self.y - margin && y <= self.y + self.h + margin
    }
}

/// How a particle moves and shows. Ranges are `(min, max)`, drawn uniformly per particle.
#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    /// Seconds.
    pub life: (f32, f32),
    /// Launch velocity, world units per second (y grows downwards).
    pub vx: (f32, f32),
    pub vy: (f32, f32),
    /// Units per second², added to vy.
    pub gravity: f32,
    /// Per second: velocity decays by `exp(-drag·dt)`, so a fall settles at gravity / drag.
    pub drag: f32,
    /// A sideways wobble: peak speed (units per second) and frequency range (Hz).
    pub sway: f32,
    pub sway_hz: (f32, f32),
    /// Diameter in world units at birth, and the factor it reaches at death.
    pub size: (f32, f32),
    pub size_end: f32,
    /// 0xRRGGBB of the core and of its glow.
    pub color: u32,
    pub glow_color: u32,
    /// Peak opacity of the core; the glow's is `alpha · glow_alpha`.
    pub alpha: f32,
    pub glow_alpha: f32,
    /// Fractions of the life spent fading in and fading out.
    pub fade_in: f32,
    pub fade_out: f32,
    /// Glow blur radius as a multiple of the diameter; 0 draws no glow.
    pub glow: f32,
}

impl Look {
    /// How far a particle of this look can get from where it was born, per side: a conservative box
    /// (drag only shortens the trip). Emitters use it to tell whether they can be seen.
    fn reach(&self) -> (f32, f32, f32) {
        let l = self.life.1;
        let side = (self.vx.0.abs().max(self.vx.1.abs()) + self.sway) * l;
        let down = self.vy.1.max(0.0) * l + 0.5 * self.gravity.max(0.0) * l * l;
        let up = (-self.vy.0).max(0.0) * l + 0.5 * (-self.gravity).max(0.0) * l * l;
        let pad = self.size.1 * (1.0 + 3.0 * self.glow);
        (side + pad, up + pad, down + pad)
    }
    fn mean_life(&self) -> f32 {
        (self.life.0 + self.life.1) / 2.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LookId(u16);

/// Where an emitter's particles are born, in world units.
#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    Point([f32; 2]),
    /// Anywhere along a polyline, evenly by length.
    Line {
        points: Vec<[f32; 2]>,
        cumulative: Vec<f32>,
    },
    Rect(Rect),
}

impl Shape {
    pub fn line(points: Vec<[f32; 2]>) -> Shape {
        let mut cumulative = Vec::with_capacity(points.len());
        let mut total = 0.0;
        for (i, p) in points.iter().enumerate() {
            if i > 0 {
                let q = points[i - 1];
                total += ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2)).sqrt();
            }
            cumulative.push(total);
        }
        Shape::Line { points, cumulative }
    }

    fn sample(&self, rng: &mut Rng) -> [f32; 2] {
        match self {
            Shape::Point(p) => *p,
            Shape::Rect(r) => [r.x + rng.next() * r.w, r.y + rng.next() * r.h],
            Shape::Line { points, cumulative } => {
                let (Some(&total), Some(&first)) = (cumulative.last(), points.first()) else { return [0.0, 0.0] };
                if total <= 0.0 {
                    return first;
                }
                let at = rng.next() * total;
                // The first point whose distance reaches `at` ends the segment it falls on.
                let i = cumulative.partition_point(|&c| c < at).clamp(1, points.len() - 1);
                let (a, b) = (points[i - 1], points[i]);
                let span = cumulative[i] - cumulative[i - 1];
                let t = if span > 0.0 { (at - cumulative[i - 1]) / span } else { 0.0 };
                [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
            }
        }
    }

    pub fn bounds(&self) -> Rect {
        match self {
            Shape::Point([x, y]) => Rect { x: *x, y: *y, w: 0.0, h: 0.0 },
            Shape::Rect(r) => *r,
            Shape::Line { points, .. } => {
                let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
                for [x, y] in points {
                    (x0, y0, x1, y1) = (x0.min(*x), y0.min(*y), x1.max(*x), y1.max(*y));
                }
                if points.is_empty() { Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0 } } else { Rect { x: x0, y: y0, w: x1 - x0, h: y1 - y0 } }
            }
        }
    }
}

/// An emitter as the world describes it; [`System::sync_emitters`] keeps the running ones in step.
#[derive(Debug, Clone, PartialEq)]
pub struct EmitterDef {
    /// Stable across frames (a project path, say): it carries the emitter's state and seeds its randomness.
    pub key: String,
    pub shape: Shape,
    pub look: LookId,
    /// Particles per second.
    pub rate: f32,
}

struct Emitter {
    /// Its particles carry it (`Particle::source`); 0 is left for bursts.
    id: u32,
    def: EmitterDef,
    /// The area its particles can reach: it emits only while this meets the view.
    reach: Rect,
    carry: f32,
    /// Seconds it has rested out of the view's reach.
    idle: f32,
    rng: Rng,
}

/// One live particle (44 bytes).
#[derive(Debug, Clone, Copy)]
struct Particle {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    age: f32,
    life: f32,
    size: f32,
    phase: f32,
    hz: f32,
    look: LookId,
    source: u32,
}

/// What the painter needs of a particle, in world units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sprite {
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub color: u32,
    pub alpha: f32,
    /// Blur radius; 0 for none.
    pub glow: f32,
    pub glow_color: u32,
    pub glow_alpha: f32,
}

pub struct System {
    looks: Vec<Look>,
    /// Per look, `exp(-drag·dt)` for the step under way (kept to avoid an allocation per step).
    damping: Vec<f32>,
    emitters: Vec<Emitter>,
    particles: Vec<Particle>,
    cap: usize,
    rng: Rng,
    next_id: u32,
    density: f32,
}

impl System {
    /// At most `cap` particles live at once; spawns beyond it are dropped.
    pub fn new(cap: usize) -> System {
        System {
            looks: vec![],
            damping: vec![],
            emitters: vec![],
            particles: Vec::with_capacity(cap),
            cap,
            rng: Rng::new(0x9e37_79b9),
            next_id: 1,
            density: 1.0,
        }
    }

    /// The id of `look`, added if no equal look is known. Looks are never dropped (there are few).
    pub fn look(&mut self, look: Look) -> LookId {
        if let Some(i) = self.looks.iter().position(|l| *l == look) {
            return LookId(i as u16);
        }
        self.looks.push(look);
        self.damping.push(1.0);
        LookId((self.looks.len() - 1) as u16)
    }

    /// Replaces the emitter set with `defs`, matched by key (see the module notes).
    pub fn sync_emitters(&mut self, defs: impl IntoIterator<Item = EmitterDef>) {
        let mut old: Vec<Emitter> = std::mem::take(&mut self.emitters);
        for def in defs {
            let reach = self.reach_of(&def);
            if let Some(i) = old.iter().position(|e| e.def.key == def.key) {
                let mut e = old.swap_remove(i);
                let moved = e.def.shape != def.shape;
                e.def = def;
                e.reach = reach;
                if moved {
                    // Its stream belongs to the old place: it starts afresh at the new one.
                    self.particles.retain(|p| p.source != e.id);
                    self.prewarm(&mut e, f32::INFINITY);
                }
                self.emitters.push(e);
            } else {
                let id = self.next_id;
                self.next_id = self.next_id.wrapping_add(1).max(1);
                let mut e = Emitter { id, rng: Rng::new(hash_seed(&def.key)), def, reach, carry: 0.0, idle: 0.0 };
                self.prewarm(&mut e, f32::INFINITY);
                self.emitters.push(e);
            }
        }
    }

    /// Scales emission (rates, bursts, prewarming) by `density`, 1 being as designed. The particles in
    /// flight stay; the streams thicken or thin as new ones are born.
    pub fn set_density(&mut self, density: f32) {
        self.density = density.max(0.0);
    }

    /// `count` particles of `look` born in `shape` now (scaled by the density).
    pub fn burst(&mut self, shape: &Shape, look: LookId, count: usize) {
        let mut rng = self.rng.clone();
        for _ in 0..(count as f32 * self.density).round() as usize {
            if !self.spawn(shape, look, 0, &mut rng) {
                break;
            }
        }
        self.rng = rng;
    }

    /// Moves every particle by `dt` seconds (at most 0.1: a stalled timer does not make a jump) and lets
    /// the emitters whose reach meets `view` emit.
    pub fn step(&mut self, dt: f32, view: Rect) {
        let dt = dt.clamp(0.0, 0.1);
        if dt == 0.0 {
            return;
        }
        for (d, l) in self.damping.iter_mut().zip(&self.looks) {
            *d = (-l.drag * dt).exp();
        }
        let mut i = 0;
        while i < self.particles.len() {
            let p = &mut self.particles[i];
            if advance(p, &self.looks[p.look.0 as usize], self.damping[p.look.0 as usize], dt) {
                i += 1;
            } else {
                self.particles.swap_remove(i);
            }
        }
        let mut emitters = std::mem::take(&mut self.emitters);
        for e in &mut emitters {
            if !e.reach.intersects(&view) {
                e.carry = 0.0;
                e.idle += dt;
                continue;
            }
            if e.idle > 0.0 {
                // Back in reach: the particles it would have made while resting, part-way down already.
                let rested = std::mem::take(&mut e.idle);
                self.prewarm(e, rested);
            }
            e.carry += e.def.rate * self.density * dt;
            while e.carry >= 1.0 {
                e.carry -= 1.0;
                if !self.spawn(&e.def.shape, e.def.look, e.id, &mut e.rng) {
                    e.carry = 0.0; // full: no backlog to pour out once there is room
                }
            }
        }
        self.emitters = emitters;
    }

    /// Writes the particles within `view` (plus their glow) into `out`, after clearing it.
    pub fn sprites(&self, view: Rect, out: &mut Vec<Sprite>) {
        out.clear();
        for p in &self.particles {
            let l = &self.looks[p.look.0 as usize];
            let t = p.age / p.life;
            let size = p.size * (1.0 + (l.size_end - 1.0) * t);
            let glow = size * l.glow;
            if !view.contains(p.x, p.y, size + 3.0 * glow) {
                continue;
            }
            let alpha = l.alpha * envelope(t, l.fade_in, l.fade_out);
            if alpha <= 0.003 {
                continue;
            }
            out.push(Sprite { x: p.x, y: p.y, size, color: l.color, alpha, glow, glow_color: l.glow_color, glow_alpha: l.glow_alpha });
        }
    }

    pub fn len(&self) -> usize {
        self.particles.len()
    }
    pub fn is_empty(&self) -> bool {
        self.particles.is_empty()
    }
    pub fn emitter_count(&self) -> usize {
        self.emitters.len()
    }
    /// Drops every particle and emitter (looks stay known).
    pub fn clear(&mut self) {
        self.particles.clear();
        self.emitters.clear();
    }

    fn reach_of(&self, def: &EmitterDef) -> Rect {
        let b = def.shape.bounds();
        let (side, up, down) = self.looks[def.look.0 as usize].reach();
        Rect { x: b.x - side, y: b.y - up, w: b.w + 2.0 * side, h: b.h + up + down }
    }

    fn spawn(&mut self, shape: &Shape, look: LookId, source: u32, rng: &mut Rng) -> bool {
        if self.particles.len() >= self.cap {
            return false;
        }
        let l = &self.looks[look.0 as usize];
        let [x, y] = shape.sample(rng);
        self.particles.push(Particle {
            x,
            y,
            vx: rng.range(l.vx),
            vy: rng.range(l.vy),
            age: 0.0,
            life: rng.range(l.life).max(0.01),
            size: rng.range(l.size),
            phase: rng.next() * TAU,
            hz: rng.range(l.sway_hz),
            look,
            source,
        });
        true
    }

    /// The particles `e` would have made in the last `span` seconds, each already part-way through its
    /// life (a steady stream's ages are spread evenly). With an unbounded span: a new emitter starts as
    /// if it had always been running.
    fn prewarm(&mut self, e: &mut Emitter, span: f32) {
        let look = &self.looks[e.def.look.0 as usize];
        let n = (e.def.rate * self.density * span.min(look.mean_life())).round() as usize;
        let damping = (-look.drag * PREWARM_DT).exp();
        for _ in 0..n {
            if !self.spawn(&e.def.shape, e.def.look, e.id, &mut e.rng) {
                return;
            }
            let at = self.particles.len() - 1;
            let look = &self.looks[e.def.look.0 as usize];
            let target = e.rng.next() * self.particles[at].life.min(span);
            let p = &mut self.particles[at];
            while p.age + PREWARM_DT < target {
                advance(p, look, damping, PREWARM_DT);
            }
        }
    }
}

/// One step of one particle; false once its life is over.
#[inline]
fn advance(p: &mut Particle, l: &Look, damping: f32, dt: f32) -> bool {
    p.age += dt;
    if p.age >= p.life {
        return false;
    }
    p.vy += l.gravity * dt;
    p.vx *= damping;
    p.vy *= damping;
    let sway = if l.sway == 0.0 { 0.0 } else { l.sway * (p.phase + p.age * p.hz * TAU).sin() };
    p.x += (p.vx + sway) * dt;
    p.y += p.vy * dt;
    true
}

/// Opacity over a life `t` in 0..1: eased in over `fade_in`, out over the last `fade_out`.
pub fn envelope(t: f32, fade_in: f32, fade_out: f32) -> f32 {
    let smooth = |x: f32| {
        let x = x.clamp(0.0, 1.0);
        x * x * (3.0 - 2.0 * x)
    };
    let a = if fade_in > 0.0 { smooth(t / fade_in) } else { 1.0 };
    let b = if fade_out > 0.0 { smooth((1.0 - t) / fade_out) } else { 1.0 };
    a * b
}

/// xorshift32: fast and good enough for sparks.
#[derive(Debug, Clone)]
pub struct Rng(u32);

impl Rng {
    pub fn new(seed: u32) -> Rng {
        Rng(if seed == 0 { 0x6d2b_79f5 } else { seed })
    }
    /// In [0, 1).
    pub fn next(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x >> 8) as f32 / (1u32 << 24) as f32
    }
    pub fn range(&mut self, (lo, hi): (f32, f32)) -> f32 {
        lo + (hi - lo) * self.next()
    }
}

// ---- the islands' motes: from the underside's lower edge, a slow glowing fall ----

/// The look of an island's motes: its biome's accent, lightened at the core.
pub fn mote_look(accent: u32) -> Look {
    let lighten = |c: u32, t: f32| {
        let ch = |s: u32| {
            let v = ((c >> s) & 255) as f32;
            ((v + (255.0 - v) * t).round() as u32) << s
        };
        ch(16) | ch(8) | ch(0)
    };
    Look {
        life: (2.6, 4.6),
        vx: (-3.0, 3.0),
        vy: (5.0, 15.0),
        gravity: 9.0,
        drag: 0.35,
        sway: 5.0,
        sway_hz: (0.18, 0.5),
        size: (2.0, 3.6),
        size_end: 0.45,
        color: lighten(accent, 0.45),
        glow_color: accent,
        alpha: 0.85,
        glow_alpha: 0.7,
        fade_in: 0.08,
        fade_out: 0.5,
        glow: 2.2,
    }
}

/// `#rrggbb` as `0xRRGGBB`.
pub fn rgb(hex: &str) -> u32 {
    let [r, g, b] = parse_hex(hex);
    ((r as u32) << 16) | ((g as u32) << 8) | b as u32
}

/// An island's motes: born on the lower edge of the plateau's rim, the bright band `rim_drop` below the
/// outline's lower half (`outline`: island-local, uniformly sampled from angle 0 toward positive Y,
/// its box's top-left at `origin`). The sample count may change with terrain detail.
/// The arc's ends, where the band thins to nothing at the island's sides, are left out.
pub fn island_motes(key: &str, origin: [f64; 2], outline: &[[f64; 2]], rim_drop: f64, radius: f64, look: LookId) -> EmitterDef {
    let lower = outline.get(outline.len().div_ceil(32)..=outline.len() * 15 / 32).unwrap_or(outline);
    let points = lower.iter().map(|[x, y]| [(origin[0] + x) as f32, (origin[1] + y + rim_drop - 1.0) as f32]).collect();
    EmitterDef { key: format!("motes:{key}"), shape: Shape::line(points), look, rate: (radius / 70.0) as f32 }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EVERYWHERE: Rect = Rect { x: -1e6, y: -1e6, w: 2e6, h: 2e6 };
    const NOWHERE: Rect = Rect { x: 9e6, y: 9e6, w: 1.0, h: 1.0 };

    fn line() -> Shape {
        Shape::line(vec![[0.0, 0.0], [30.0, 0.0], [30.0, 10.0]])
    }

    fn system_with(rate: f32) -> (System, LookId) {
        let mut s = System::new(500);
        let look = s.look(mote_look(0x8cb46c));
        s.sync_emitters([EmitterDef { key: "a".into(), shape: line(), look, rate }]);
        (s, look)
    }

    #[test]
    fn line_samples_lie_on_the_line_evenly_by_length() {
        let shape = line();
        let mut rng = Rng::new(7);
        let (mut flat, n) = (0, 20_000);
        for _ in 0..n {
            let [x, y] = shape.sample(&mut rng);
            let on_first = y.abs() < 1e-4 && (0.0..=30.0).contains(&x);
            let on_second = (x - 30.0).abs() < 1e-4 && (0.0..=10.0).contains(&y);
            assert!(on_first || on_second, "({x}, {y}) is off the line");
            if y < 1e-4 && x < 30.0 - 1e-4 {
                flat += 1;
            }
        }
        // 30 of the line's 40 units are the first segment.
        let share = flat as f32 / n as f32;
        assert!((share - 0.75).abs() < 0.02, "{share}");
    }

    #[test]
    fn prewarmed_emitter_starts_and_stays_at_its_steady_count() {
        let (mut s, _) = system_with(10.0);
        let mean = mote_look(0).mean_life() * 10.0;
        assert!((s.len() as f32 - mean).abs() <= 1.0, "prewarm made {} of {mean}", s.len());
        let mut counts = vec![];
        for _ in 0..30 * 40 {
            s.step(1.0 / 30.0, EVERYWHERE);
            counts.push(s.len() as f32);
        }
        let avg = counts[300..].iter().sum::<f32>() / (counts.len() - 300) as f32;
        assert!((avg - mean).abs() < mean * 0.12, "steady average {avg}, expected about {mean}");
    }

    #[test]
    fn particles_fall_fade_and_die() {
        let mut s = System::new(10);
        let look = s.look(mote_look(0xffffff));
        s.burst(&Shape::Point([0.0, 0.0]), look, 5);
        assert_eq!(s.len(), 5);
        let mut out = vec![];
        s.sprites(EVERYWHERE, &mut out);
        assert!(out.is_empty(), "newborns are fully transparent");
        for _ in 0..30 {
            s.step(1.0 / 30.0, EVERYWHERE);
        }
        s.sprites(EVERYWHERE, &mut out);
        assert_eq!(out.len(), 5);
        assert!(out.iter().all(|p| p.y > 0.0 && p.alpha > 0.0 && p.glow > 0.0), "{out:?}");
        for _ in 0..30 * 5 {
            s.step(1.0 / 30.0, EVERYWHERE);
        }
        assert!(s.is_empty(), "every life is shorter than five seconds");
    }

    #[test]
    fn the_cap_holds_and_leaves_no_backlog() {
        let mut s = System::new(20);
        let look = s.look(mote_look(0));
        s.sync_emitters([EmitterDef { key: "a".into(), shape: line(), look, rate: 400.0 }]);
        assert_eq!(s.len(), 20, "prewarm stops at the cap");
        let capacity = s.particles.capacity();
        for _ in 0..200 {
            s.step(1.0 / 30.0, EVERYWHERE);
            assert!(s.len() <= 20);
        }
        assert_eq!(s.particles.capacity(), capacity, "a running system does not grow");
        s.burst(&Shape::Point([0.0, 0.0]), look, 100);
        assert!(s.len() <= 20);
    }

    #[test]
    fn emitters_out_of_view_rest_while_their_particles_finish() {
        let (mut s, _) = system_with(10.0);
        for _ in 0..30 * 6 {
            s.step(1.0 / 30.0, NOWHERE);
        }
        assert!(s.is_empty());
        s.step(1.0 / 30.0, EVERYWHERE);
        assert!(!s.is_empty(), "back in view, it emits again");
        let mut out = vec![];
        s.sprites(NOWHERE, &mut out);
        assert!(out.is_empty(), "nothing out of view is drawn");
    }

    #[test]
    fn sync_keeps_known_emitters_and_prewarms_only_new_ones() {
        let (mut s, look) = system_with(10.0);
        let before = s.len();
        s.sync_emitters([EmitterDef { key: "a".into(), shape: line(), look, rate: 10.0 }]);
        assert_eq!(s.len(), before, "an unchanged emitter is not prewarmed again");
        s.sync_emitters([
            EmitterDef { key: "a".into(), shape: line(), look, rate: 10.0 },
            EmitterDef { key: "b".into(), shape: Shape::Point([500.0, 0.0]), look, rate: 10.0 },
        ]);
        assert_eq!(s.emitter_count(), 2);
        assert!(s.len() > before, "a new emitter arrives warm");
        s.sync_emitters([]);
        assert_eq!(s.emitter_count(), 0);
        assert!(!s.is_empty(), "particles outlive their emitter");
    }

    #[test]
    fn a_stalled_timer_is_one_short_step() {
        let (mut a, _) = system_with(10.0);
        let (mut b, _) = system_with(10.0);
        a.step(10.0, EVERYWHERE);
        b.step(0.1, EVERYWHERE);
        let (mut sa, mut sb) = (vec![], vec![]);
        a.sprites(EVERYWHERE, &mut sa);
        b.sprites(EVERYWHERE, &mut sb);
        assert_eq!(sa, sb);
    }

    #[test]
    fn density_scales_streams_and_bursts() {
        let (mut s, look) = system_with(10.0);
        s.set_density(3.0);
        for _ in 0..30 * 12 {
            s.step(1.0 / 30.0, EVERYWHERE);
        }
        let steady = mote_look(0).mean_life() * 10.0 * 3.0;
        assert!((s.len() as f32 - steady).abs() < steady * 0.2, "{} at triple density, about {steady} expected", s.len());
        s.clear();
        s.set_density(0.5);
        s.burst(&Shape::Point([0.0, 0.0]), look, 10);
        assert_eq!(s.len(), 5);
    }

    #[test]
    fn looks_are_interned() {
        let mut s = System::new(1);
        let a = s.look(mote_look(0x112233));
        assert_eq!(s.look(mote_look(0x112233)), a);
        assert_ne!(s.look(mote_look(0x445566)), a);
    }

    #[test]
    fn envelope_rises_holds_and_falls() {
        assert_eq!(envelope(0.0, 0.2, 0.5), 0.0);
        assert_eq!(envelope(0.3, 0.2, 0.5), 1.0);
        assert!(envelope(0.75, 0.2, 0.5) < 1.0);
        assert_eq!(envelope(1.0, 0.2, 0.5), 0.0);
    }

    #[test]
    fn motes_start_on_the_rims_lower_edge() {
        let mut s = System::new(10);
        let look = s.look(mote_look(0));
        let r = 100.0;
        for samples in [64, 96, 160, 256] {
            for depth in [1.0, crate::satellite::DEPTH] {
                let outline: Vec<[f64; 2]> = (0..samples)
                    .map(|i| (i as f64 / samples as f64 * std::f64::consts::TAU).sin_cos())
                    .map(|(sin, cos)| [r + cos * r, r + sin * r * depth])
                    .collect();
                let def = island_motes("/p", [1000.0, 50.0], &outline, 9.0, r, look);
                let b = def.shape.bounds();
                // The whole front edge, from southwest through south to southeast,
                // survives denser contours and the satellite's depth projection.
                assert!(b.x < 1010. && b.x + b.w > 1190., "{samples}/{depth}: {b:?}");
                assert!((b.y + b.h - (50.0 + (1.0 + depth as f32) * r as f32 + 8.0)).abs() < 0.01, "{b:?}");
                // Trim the thin ends of the rim, and never emit behind the island.
                assert!(b.y > 50.0 + r as f32 + 8.0 + 15.0 * depth as f32, "{b:?}");
                assert!((def.rate - 100.0 / 70.0).abs() < 1e-6);
            }
        }
        assert_eq!(rgb("#8cb46c"), 0x8cb46c);
    }

    #[test]
    fn a_moved_emitter_takes_its_stream_along() {
        let (mut s, look) = system_with(10.0);
        s.burst(&Shape::Point([-500.0, 0.0]), look, 3);
        let moved = Shape::line(vec![[1000.0, 0.0], [1030.0, 0.0]]);
        s.sync_emitters([EmitterDef { key: "a".into(), shape: moved, look, rate: 10.0 }]);
        let mut out = vec![];
        for _ in 0..10 {
            s.step(1.0 / 30.0, EVERYWHERE);
        }
        s.sprites(EVERYWHERE, &mut out);
        let near_old = out.iter().filter(|p| p.x > -100.0 && p.x < 200.0).count();
        assert_eq!(near_old, 0, "nothing keeps falling where it was");
        assert_eq!(s.particles.iter().filter(|p| p.source == 0).count(), 3, "a burst is nobody's stream");
    }

    #[test]
    fn back_in_view_the_stream_is_already_falling() {
        let (mut s, _) = system_with(10.0);
        for _ in 0..30 * 6 {
            s.step(1.0 / 30.0, NOWHERE);
        }
        assert!(s.is_empty());
        s.step(1.0 / 30.0, EVERYWHERE);
        let steady = mote_look(0).mean_life() * 10.0;
        assert!((s.len() as f32 - steady).abs() <= 2.0, "{} after a long rest, steady is {steady}", s.len());
    }
}
