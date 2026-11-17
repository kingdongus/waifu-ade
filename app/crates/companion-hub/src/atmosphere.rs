//! Cosmetic depth coordinates. No workload or actor input enters this model.
use crate::{
    js::hash_seed,
    world::{Camera, Pt, Viewport},
};
use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Identity {
    pub version: u32,
    pub seed: u32,
    pub reference: [f64; 2],
}
impl Default for Identity {
    fn default() -> Self {
        Self { version: 1, seed: hash_seed("world-depth-v1"), reference: [0., 0.] }
    }
}
#[derive(Clone, Debug)]
pub struct Instance {
    pub id: String,
    pub file: &'static str,
    pub layer: u8,
    pub bounds: [f64; 4],
    pub tint: [f32; 3],
    pub opacity: f32,
    pub nearest: bool,
    pub sky: [[f32; 4]; 2],
}
pub fn project(anchor: [f64; 2], reference: [f64; 2], camera: Camera, view: Viewport, p: f64, q: f64) -> [f64; 2] {
    let c = camera.screen_point(Pt { x: view.width / 2., y: view.height / 2. });
    let z = camera.zoom.powf(q);
    [
        view.width / 2. + z * (anchor[0] - reference[0] - p * (c.x - reference[0])),
        view.height / 2. + z * (anchor[1] - reference[1] - p * (c.y - reference[1])),
    ]
}
// 0.318 below is a colour channel, not 1/π.
#[allow(clippy::type_complexity, clippy::approx_constant)]
const ART: [(&str, [f64; 2], [f64; 2], u8, [f32; 3], f32, f32); 10] = [
    ("veils/nebula_hollow_coverage.png", [-227., -208.], [702., 403.], 0, [0.239, 0.208, 0.302], 0.065 * 0.85, 0.065 * 0.85 * 0.65),
    ("veils/mineral_sweep_coverage.png", [312., 85.], [650., 416.], 0, [0.188, 0.282, 0.278], 0.045 * 0.85, 0.045 * 0.85 * 0.65),
    ("depth/far_hanging_escarpment.png", [-480., -205.], [370.5, 173.], 1, [0.188, 0.2, 0.278], 0.4, 0.2),
    ("depth/far_broken_aqueduct.png", [309., -165.], [422.5, 183.2], 1, [0.188, 0.2, 0.278], 0.4, 0.2),
    ("veils/crossing_fog_coverage.png", [322., -120.], [552.5, 201.5], 2, [0.04, 0.055, 0.09], 0.32 * 0.85, 0.32 * 0.85 * 0.65),
    ("depth/mid_rooted_fragment.png", [-480., 213.], [74.75, 53.3], 3, [0.224, 0.275, 0.318], 0.34, 0.18),
    ("depth/mid_stone_shelf.png", [442., 177.], [110.5, 51.2], 3, [0.224, 0.275, 0.318], 0.34, 0.18),
    ("depth/mist_low_bank.png", [267., -180.], [546., 64.7], 4, [0.529, 0.569, 0.620], 0.065, 0.025),
    ("depth/mist_broken_ribbon.png", [-393., 170.], [585., 69.3], 4, [0.529, 0.569, 0.620], 0.055, 0.025),
    ("veils/underside_wisp_coverage.png", [-104., 211.], [650., 136.5], 5, [0.204, 0.263, 0.294], 0.1 * 0.85, 0.1 * 0.85 * 0.65),
];
pub fn instances(identity: Identity, camera: Camera, view: Viewport, seconds: f64, daylight: f32, veils: bool) -> Vec<Instance> {
    instances_preferring(identity, camera, view, seconds, daylight, veils, &std::collections::HashSet::new())
}
/// Keep visible cell identities until they fade past the viewport edge.
pub fn instances_preferring(
    identity: Identity,
    camera: Camera,
    view: Viewport,
    seconds: f64,
    daylight: f32,
    veils: bool,
    preferred: &std::collections::HashSet<String>,
) -> Vec<Instance> {
    let mut out = vec![];
    for (index, &(file, anchor, size, layer, tint, day, night)) in ART.iter().enumerate() {
        if !veils && matches!(layer, 0 | 2 | 5) {
            continue;
        }
        let (p, q) = match layer {
            1 | 0 => (0.08, 0.15),
            3 => (0.22, 0.35),
            _ => (0.12, 0.20),
        };
        let c = camera.screen_point(Pt { x: view.width / 2., y: view.height / 2. });
        let cell = [((c.x - identity.reference[0]) * p / 1800.).round() as i64, ((c.y - identity.reference[1]) * p / 1300.).round() as i64];
        for cy in cell[1] - 1..=cell[1] + 1 {
            for cx in cell[0] - 1..=cell[0] + 1 {
                let id = format!("depth-v1:{}:{index}:{cx}:{cy}", identity.seed);
                let h = hash_seed(&id);
                if (cx != 0 || cy != 0) && h.is_multiple_of(4) {
                    continue;
                }
                let variation = 0.94 + (h % 101) as f64 / 100. * 0.12;
                let phase = (h % 6283) as f64 / 1000.;
                let period = if layer == 4 { 150. + (h % 91) as f64 } else { 180. + (h % 81) as f64 };
                let theta = std::f64::consts::TAU * (seconds % period) / period + phase;
                let drift = if matches!(layer, 0 | 2 | 4 | 5) { [theta.sin() * 18., (theta + 0.7).sin() * 7.] } else { [0., 0.] };
                let center = project(
                    [
                        identity.reference[0] + anchor[0] + cx as f64 * 1800. + drift[0],
                        identity.reference[1] + anchor[1] + cy as f64 * 1300. + drift[1],
                    ],
                    identity.reference,
                    camera,
                    view,
                    p,
                    q,
                );
                let z = camera.zoom.powf(q) * variation;
                let bounds = [center[0] - size[0] * z / 2., center[1] - size[1] * z / 2., size[0] * z, size[1] * z];
                if bounds[0] + bounds[2] < -64.
                    || bounds[1] + bounds[3] < -64.
                    || bounds[0] > view.width + 64.
                    || bounds[1] > view.height + 64.
                {
                    continue;
                }
                let edge = ((bounds[0] + bounds[2]).min(view.width - bounds[0]).min(bounds[1] + bounds[3]).min(view.height - bounds[1])
                    / 64.)
                    .clamp(0., 1.) as f32;
                out.push(Instance {
                    id,
                    file,
                    layer,
                    bounds,
                    tint,
                    opacity: (night + (day - night) * daylight) * edge,
                    nearest: matches!(layer, 1 | 3),
                    sky: [[0.; 4]; 2],
                });
            }
        }
    }
    out.sort_by(|a, b| {
        a.layer.cmp(&b.layer).then_with(|| preferred.contains(&b.id).cmp(&preferred.contains(&a.id))).then_with(|| {
            let distance =
                |i: &Instance| (i.bounds[0] + i.bounds[2] / 2. - view.width / 2.).hypot(i.bounds[1] + i.bounds[3] / 2. - view.height / 2.);
            distance(a).total_cmp(&distance(b)).then(a.id.cmp(&b.id))
        })
    });
    let mut counts = [0; 6];
    let mut files = std::collections::HashSet::new();
    out.retain(|i| {
        if !files.insert(i.file) {
            return false;
        }
        counts[i.layer as usize] += 1;
        counts[i.layer as usize] <= if matches!(i.layer, 2 | 5) { 1 } else { 2 }
    });
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn projection_identity_and_resize_continuity() {
        let c = Camera { x: 30., y: -70., zoom: 0.7 };
        let v = Viewport { width: 1100., height: 800. };
        let a = [200., 300.];
        let p = project(a, [0., 0.], c, v, 1., 1.);
        let expected = c.world_point(Pt { x: a[0], y: a[1] });
        assert!((p[0] - expected.x).abs() < 1e-8);
        assert!((p[1] - expected.y).abs() < 1e-8);
    }
    #[test]
    fn rebase_and_authored_coverage_are_safe() {
        let view = Viewport { width: 1180., height: 800. };
        let camera = Camera { x: -590., y: -400., zoom: 1. };
        let a = instances(Identity::default(), camera, view, 74., 0.5, true);
        let identity = Identity { reference: [-100000., 200000.], ..Default::default() };
        let b = instances(identity, Camera { x: camera.x - 100000., y: camera.y + 200000., ..camera }, view, 74., 0.5, true);
        assert_eq!(a.len(), b.len());
        for (a, b) in a.iter().zip(&b) {
            assert_eq!(a.id, b.id);
            for (x, y) in a.bounds.iter().zip(b.bounds) {
                assert!((x - y).abs() < 1e-8);
            }
        }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/atmosphere");
        for &(path, _, _, layer, _, _, _) in &ART {
            let img = image::open(root.join(path)).unwrap().into_rgba8();
            assert!(img.pixels().any(|p| p[3] > 0));
            if matches!(layer, 0 | 2 | 5) {
                for (x, y, p) in img.enumerate_pixels() {
                    if x == 0 || y == 0 || x == img.width() - 1 || y == img.height() - 1 {
                        assert_eq!(p[3], 0, "finite veil border {path}");
                    }
                }
            }
        }
    }
    #[test]
    fn distant_cull_reentry_retains_identity_and_phase() {
        let id = Identity::default();
        let view = Viewport { width: 1800., height: 700. };
        for zoom in [0.18, 0.65, 1., 2.] {
            let camera = Camera { x: -900., y: -350., zoom };
            let first = instances(id, camera, view, 93., 1., true);
            let mut preferred = first.iter().map(|i| i.id.clone()).collect();
            for x in (0..50000).step_by(250) {
                let next = instances_preferring(id, Camera { x: camera.x + x as f64, ..camera }, view, 93., 1., true, &preferred);
                assert!(next.len() <= 10);
                preferred = next.iter().map(|i| i.id.clone()).collect();
            }
            let returned = instances(id, camera, view, 93., 1., true);
            assert_eq!(
                first.iter().map(|i| (&i.id, i.bounds)).collect::<Vec<_>>(),
                returned.iter().map(|i| (&i.id, i.bounds)).collect::<Vec<_>>()
            );
            let night = instances(id, camera, view, 93., 0., true);
            for (a, b) in first.iter().zip(night) {
                assert_eq!(a.bounds, b.bounds);
                assert!(b.opacity <= a.opacity);
            }
        }
    }
    #[test]
    fn deterministic_bounded_no_wrap_or_coverage_overflow() {
        let c = Camera { x: -590., y: -400., zoom: 1. };
        let v = Viewport { width: 1180., height: 800. };
        let id = Identity::default();
        let a = instances(id, c, v, 0., 1., true);
        let b = instances(id, c, v, 0., 1., true);
        assert_eq!(a.iter().map(|i| (&i.id, i.bounds)).collect::<Vec<_>>(), b.iter().map(|i| (&i.id, i.bounds)).collect::<Vec<_>>());
        assert!(a.len() <= 10);
        let coverage = 1. - [0.065f32, 0.045, 0.32, 0.1].iter().map(|k| 1. - k * 0.85).product::<f32>();
        assert!(coverage < 0.4);
        for t in 0..=260 {
            let f = instances(id, c, v, t as f64, 1., true);
            for i in f {
                if let Some(prior) = a.iter().find(|p| p.id == i.id) {
                    assert!((prior.bounds[0] - i.bounds[0]).abs() < 40.);
                    if i.nearest {
                        assert_eq!(prior.opacity, i.opacity);
                    }
                }
            }
        }
    }
}
