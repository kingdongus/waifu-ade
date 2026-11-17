//! Cosmetic, reversible growth. No work counts, navigation mutation or lifetime XP.
use crate::{islands::Asset, js::hash_seed};
use serde::Deserialize;
use std::{collections::BTreeMap, sync::OnceLock};

#[derive(Debug, Deserialize)]
pub struct Family {
    pub id: String,
    pub frames: Vec<Asset>,
    pub anchor: [f64; 2],
    pub size: [u32; 2],
}
impl Family {
    pub fn mature(&self) -> &Asset {
        self.frames.last().unwrap()
    }
}
#[derive(Debug, Deserialize)]
pub struct Profile {
    pub families: Vec<Family>,
    pub companions: serde_json::Value,
    pub fixed_landmarks: Vec<String>,
    pub overhead_only: Vec<String>,
    pub extra: Option<Asset>,
    pub thresholds: [f64; 3],
    pub coverage: f64,
}
#[derive(Deserialize)]
pub struct Catalogue {
    pub version: u32,
    pub biomes: BTreeMap<String, Profile>,
}
pub fn catalogue() -> &'static Catalogue {
    static ART: OnceLock<Catalogue> = OnceLock::new();
    ART.get_or_init(|| serde_json::from_str(include_str!("../../../assets/ecology/catalogue.json")).expect("ecology catalogue"))
}
pub fn family(file: &str) -> Option<&'static Family> {
    let plain = file.replace("-mirror.png", ".png");
    catalogue().biomes.values().flat_map(|p| &p.families).find(|f| f.mature().file == plain).or_else(|| crate::ecosystem::family(file))
}
pub fn family_id(id: &str) -> Option<&'static Family> {
    catalogue().biomes.values().flat_map(|p| &p.families).find(|f| f.id == id).or_else(|| crate::ecosystem::family_id(id))
}
pub fn input(requested_radius: f64) -> f64 {
    (0.22 + (requested_radius - 240.) / 600.).clamp(0., 1.)
}
pub fn companion_threshold(biome: &str, file: &str) -> Option<f64> {
    let p = &catalogue().biomes[biome];
    if p.fixed_landmarks.iter().any(|id| file.contains(id)) {
        return None;
    }
    if let Some(ids) = p.companions.get("ids").and_then(|v| v.as_array()) {
        let i = ids.iter().position(|id| file.contains(id.as_str().unwrap()))?;
        return p.companions["thresholds"][i].as_f64();
    }
    if biome == "forest" {
        if file.contains("root_moss") {
            return Some(0.30);
        }
        if ["fungi", "mushroom", "fern", "leaf"].iter().any(|s| file.contains(s)) {
            return Some(0.35);
        }
    }
    None
}

/// A bounded premultiplied mixture, including transparent hidden stage zero.
/// Quantization shares cached rasters across candidates and limits retained frames.
#[derive(Clone, Debug)]
pub struct Growth {
    pub thresholds: Vec<f64>,
    pub ceiling: usize,
    pub stage: usize,
    from: [f32; 4],
    at: u64,
    duration: u64,
    fade_ms: u64,
    dwell_ms: [u64; 2],
    hysteresis: f64,
    pending: Option<(usize, u64)>,
}
fn one(stage: usize) -> [f32; 4] {
    let mut w = [0.; 4];
    w[stage] = 1.;
    w
}
impl Growth {
    pub fn new(id: &str, thresholds: Vec<f64>, ceiling: usize, e: f64, settle: bool, now: u64) -> Self {
        let offset = (hash_seed(&format!("ecology-v1:{id}:threshold")) % 1001) as f64 / 1000. * 0.08 - 0.04;
        let thresholds: Vec<_> = thresholds.into_iter().map(|t| t + offset).collect();
        let stage = if settle { thresholds.iter().take(ceiling).take_while(|t| e >= **t).count() } else { 0 };
        Self {
            thresholds,
            ceiling,
            stage,
            from: one(stage),
            at: now,
            duration: 0,
            fade_ms: 450,
            dwell_ms: [3000, 2000],
            hysteresis: 0.025,
            pending: None,
        }
    }
    pub fn landmark(id: &str, e: f64, settle: bool, now: u64) -> Self {
        let mut g = Self::new(id, vec![0.815], 1, 0., false, now);
        g.thresholds = vec![0.815];
        g.hysteresis = 0.035;
        g.fade_ms = 600;
        g.dwell_ms = [5000, 2000];
        g.stage = usize::from(settle && e >= 0.85);
        g.from = one(g.stage);
        g
    }
    pub fn weights(&self, now: u64) -> [f32; 4] {
        let t = if self.duration == 0 { 1. } else { (now.saturating_sub(self.at) as f32 / self.duration as f32).min(1.) };
        std::array::from_fn(|i| self.from[i] * (1. - t) + if i == self.stage { t } else { 0. })
    }
    pub fn key(&self, now: u64) -> [u8; 4] {
        let w = self.weights(now);
        let mut key = w.map(|w| (w * 32.).floor() as u8);
        let largest = (0..4).max_by(|&a, &b| w[a].total_cmp(&w[b])).unwrap();
        key[largest] += 32 - key.iter().sum::<u8>();
        key
    }
    pub fn fading(&self, now: u64) -> bool {
        now.saturating_sub(self.at) < self.duration
    }
    fn start(&mut self, target: usize, now: u64, reduced: bool) {
        self.from = self.weights(now);
        self.stage = target;
        self.at = now;
        self.duration = if reduced { 0 } else { self.fade_ms };
        self.pending = None;
    }
    pub fn limit(&mut self, ceiling: usize, now: u64, reduced: bool) {
        self.ceiling = ceiling;
        if self.stage > ceiling {
            self.start(ceiling, now, reduced);
        }
    }
    /// Returns true when drawing changes. Logical updates do not depend on culling.
    pub fn update(&mut self, e: f64, now: u64, supported: bool, reduced: bool, may_start: bool) -> bool {
        let before = self.key(now);
        if !supported {
            self.stage = 0;
            self.from = one(0);
            self.duration = 0;
            self.pending = None;
            return before != self.key(now);
        }
        let mut desired = self.stage;
        if desired < self.ceiling && e > self.thresholds[desired] + self.hysteresis {
            desired += 1;
        } else if desired > 0 && e < self.thresholds[desired - 1] - self.hysteresis {
            desired -= 1;
        }
        if self.fading(now) {
            // A destination that is no longer eligible turns back from the exact
            // current mixture. Never overlay two independently alpha-over forms.
            if desired != self.stage && self.from[desired] > 0. {
                self.start(desired, now, reduced);
            }
            return true;
        }
        if desired == self.stage {
            self.pending = None;
            return false;
        }
        let since = match self.pending {
            Some((p, t)) if p == desired => t,
            _ => {
                self.pending = Some((desired, now));
                now
            }
        };
        let dwell = if desired > self.stage { self.dwell_ms[0] } else { self.dwell_ms[1] };
        if now.saturating_sub(since) >= dwell && may_start {
            self.start(desired, now, reduced);
            return true;
        }
        false
    }
}

/// Aligned stage composition in straight storage after a single premultiplied mix.
/// Alpha remains coverage. Each stage's own anchor is resolved before mirroring.
pub fn mix(family: &Family, frames: &[&image::RgbaImage], weights: [u8; 4], mirrored: bool) -> image::RgbaImage {
    image::RgbaImage::from_fn(family.size[0], family.size[1], |x, y| {
        let x = if mirrored { family.size[0] - 1 - x } else { x };
        let mut sum = [0f64; 4];
        for (i, (frame, meta)) in frames.iter().zip(&family.frames).enumerate() {
            let sx = x as i32 - family.anchor[0] as i32 + meta.anchor[0] as i32;
            let sy = y as i32 - family.anchor[1] as i32 + meta.anchor[1] as i32;
            if sx < 0 || sy < 0 || sx >= frame.width() as i32 || sy >= frame.height() as i32 {
                continue;
            }
            let p = frame.get_pixel(sx as u32, sy as u32);
            let a = p[3] as f64 * weights[i + 1] as f64 / 32.;
            sum[3] += a;
            for c in 0..3 {
                sum[c] += p[c] as f64 * a;
            }
        }
        if sum[3] == 0. {
            image::Rgba([0; 4])
        } else {
            image::Rgba([
                (sum[0] / sum[3]).round() as u8,
                (sum[1] / sum[3]).round() as u8,
                (sum[2] / sum[3]).round() as u8,
                sum[3].round() as u8,
            ])
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn jitter_dwell_idle_and_reversal_never_grant_age_or_flash() {
        let mut g = Growth::new("probe", vec![0.14, 0.44, 0.76], 3, 0.22, true, 0);
        assert_eq!(g.stage, 1);
        for now in (0..600_000).step_by(80) {
            g.update(0.22, now, true, false, true);
        }
        assert_eq!(g.stage, 1, "idle age must never mature plants");
        let threshold = g.thresholds[1];
        for n in 0..100 {
            g.update(threshold + if n % 2 == 0 { 0.02 } else { -0.02 }, 600_000 + n * 80, true, false, true);
        }
        assert_eq!(g.stage, 1);
        g.update(1., 610_000, true, false, true);
        g.update(0.22, 612_900, true, false, true);
        g.update(1., 613_000, true, false, true);
        g.update(1., 615_900, true, false, true);
        assert_eq!(g.stage, 1, "interrupted dwell resets");
        g.update(1., 616_000, true, false, true);
        assert_eq!(g.stage, 2);
        let before = g.weights(616_180);
        g.update(0.22, 616_180, true, false, true);
        assert_eq!(g.weights(616_180), before, "reverse from current mixture");
        let before = g.weights(616_250);
        g.update(1., 616_250, true, false, true);
        assert_eq!(g.weights(616_250), before, "reverse again without a flash");
        assert_eq!(g.key(616_300).iter().sum::<u8>(), 32);
        g.update(1., 616_301, false, false, true);
        assert_eq!(g.key(616_301), [32, 0, 0, 0], "support loss overrides dwell immediately");
    }
    #[test]
    fn ceilings_reload_and_reduced_motion_share_the_same_targets() {
        let mut a = Growth::new("subordinate", vec![0.14, 0.44, 0.76], 2, 1., false, 0);
        let mut b = a.clone();
        for now in (0..20_000).step_by(80) {
            a.update(1., now, true, false, true);
            b.update(1., now, true, true, true);
        }
        assert_eq!(a.stage, 2);
        assert_eq!(b.stage, 2);
        let reload = Growth::new("subordinate", vec![0.14, 0.44, 0.76], 2, 1., true, 20_000);
        assert_eq!(reload.key(20_000), a.key(20_000));
        assert!(!reload.fading(20_000));
    }
    #[test]
    fn all_imported_chains_align_and_mix_once_including_mirrors() {
        let c = catalogue();
        assert_eq!(c.version, 1);
        assert_eq!(c.biomes.len(), 14);
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../mod/companion");
        let mut count = 0;
        for family in c.biomes.values().flat_map(|p| &p.families) {
            let frames: Vec<_> = family
                .frames
                .iter()
                .map(|f| {
                    let im = image::open(root.join(&f.file)).unwrap().into_rgba8();
                    assert_eq!(im.dimensions(), (f.width as u32, f.height as u32));
                    assert!(im.pixels().any(|p| p[3] > 0));
                    im
                })
                .collect();
            let refs: Vec<_> = frames.iter().collect();
            for stage in 0..family.frames.len() {
                count += 1;
                let mut weights = [0; 4];
                weights[stage + 1] = 32;
                let normal = mix(family, &refs, weights, false);
                let reflected = mix(family, &refs, weights, true);
                assert_eq!(image::imageops::flip_horizontal(&normal), reflected);
                assert_eq!(
                    normal.pixels().map(|p| p[3] as u64).sum::<u64>(),
                    frames[stage].pixels().map(|p| p[3] as u64).sum::<u64>(),
                    "clipped anchor alignment"
                );
            }
            let white: Vec<_> =
                frames.iter().map(|im| image::RgbaImage::from_pixel(im.width(), im.height(), image::Rgba([180, 120, 60, 255]))).collect();
            let refs: Vec<_> = white.iter().collect();
            let mixed = mix(family, &refs, [0, 16, 16, 0], false);
            for p in mixed.pixels().filter(|p| p[3] == 255) {
                assert_eq!(p.0, [180, 120, 60, 255]);
            }
        }
        assert_eq!(count, 89); // 26 × 3, forest: three trees × 3 plus fern × 2.
    }
    #[test]
    fn sparse_starter_seeds_keep_ground_cover_when_large_forms_do_not_fit() {
        use crate::{
            islands::Catalogue,
            resonance,
            satellite::Description,
            world::{Camp, Terrain},
        };
        let cat = Catalogue::parse(include_str!("../../../assets/biomes.json")).unwrap();
        let biome = cat.biomes.iter().find(|b| b.id == "forest").unwrap();
        for seed in ["birch", "fern", "moss"] {
            let d = Description::new(&format!("ecology-review:{seed}:/hearth-smoke/project-0"));
            let t = Terrain {
                project: "p".into(),
                x: 0.,
                y: 0.,
                r: 240.,
                camps: vec![Camp { path: "p".into(), name: "p".into(), x: 240., y: 380., r: 65., members: vec![] }],
            };
            let plan = d.plan(&t, biome, &cat);
            assert!(
                plan.decorations.iter().any(|d| resonance::scenery_clear(d.placed.bounds, 240.)
                    && family(&d.asset).is_none()
                    && companion_threshold("forest", &d.asset).is_none()),
                "starter seed {seed} must have permanent ground cover outside the camp and spire"
            );
        }
    }
    #[test]
    fn twenty_seeds_all_biomes_preserve_roots_species_and_supported_reservations() {
        use crate::{
            islands::Catalogue,
            satellite::{Description, contains_polygon},
            world::Terrain,
        };
        let cat = Catalogue::parse(include_str!("../../../assets/biomes.json")).unwrap();
        let mut reachable = std::collections::BTreeSet::new();
        for seed in 0..20 {
            let d = Description::new(&format!("ecology-acceptance-{seed}"));
            for biome in &cat.biomes {
                let plan = |r| d.plan(&Terrain { project: "p".into(), x: 0., y: 0., r, camps: vec![] }, biome, &cat);
                let small = plan(240.25);
                let large = plan(700.5);
                reachable.extend(large.decorations.iter().filter_map(|d| {
                    family(&d.asset).map(|f| {
                        // Appearance catalogues retain the same growth family under
                        // their own namespace. Count the species, including readability art.
                        f.id.strip_prefix("ecosystem:").or_else(|| f.id.strip_prefix("readability:")).unwrap_or(&f.id)
                    })
                }));
                assert_eq!(small, plan(240.25));
                for p in &small.decorations {
                    let q = large.decorations.iter().find(|q| q.zone == p.zone).expect("growth must not evict a fixed slot");
                    assert_eq!(
                        p.ecosystem_origin.as_deref().unwrap_or(&p.asset).replace("-mirror.png", ".png"),
                        q.ecosystem_origin.as_deref().unwrap_or(&q.asset).replace("-mirror.png", ".png")
                    );
                    assert!((p.placed.foot_x - small.radius - q.placed.foot_x + large.radius).abs() < 1e-8);
                    assert!((p.placed.foot_y - small.radius - q.placed.foot_y + large.radius).abs() < 1e-8);
                    assert!(contains_polygon(&small.outline, [p.placed.foot_x, p.placed.foot_y]));
                    assert_ne!(p.attachment, "ceiling");
                }
            }
        }
        for family in catalogue().biomes.values().flat_map(|p| &p.families) {
            assert!(reachable.contains(family.id.as_str()), "unreachable growth family {}", family.id);
        }
    }
}
