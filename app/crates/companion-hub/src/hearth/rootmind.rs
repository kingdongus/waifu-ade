//! Rootmind geometry and calm, deterministic visual sampler. Never mutates memories.
use std::f64::consts::TAU;
// Foundation visible width is 1017 source pixels at the sanctuary scale.
// The brain (340 pixels within its transparent canvas) occupies 5.5% of it.
pub const SCALE: f64 = 1017. * super::sanctuary::SCALE * 0.055 / 340.;
pub const ATTACHMENT: [f64; 2] = [337., 112.];
pub const HIT: [f64; 4] = [385., 230., 180., 120.];
pub fn anchor() -> [f64; 2] {
    // Seat the crown behind the projecting west slab, on its recessed underside.
    super::sanctuary::world([228., 596.])
}
pub fn top() -> [f64; 2] {
    let [x, y] = anchor();
    [x - ATTACHMENT[0] * SCALE, y - ATTACHMENT[1] * SCALE]
}
// Foreground west slab in the foundation PNG's 1024×512 source coordinates.
// This follows the bottom of the existing stone face, not the walkable ground
// polygon. Revealing the foundation here puts its real pixels ahead of the
// brain and its light masks; no additional stone is painted into the scene.
const OVERHANG: [[f64; 2]; 16] = [
    [60., 245.],
    [190., 245.],
    [181., 291.],
    [174., 296.],
    [171., 314.],
    [161., 323.],
    [151., 332.],
    [137., 331.],
    [130., 314.],
    [120., 316.],
    [105., 310.],
    [90., 310.],
    [76., 304.],
    [65., 292.],
    [60., 280.],
    [60., 260.],
];
pub fn occluded(x: f64, y: f64) -> bool {
    let [tx, ty] = top();
    let [fx, fy] = super::sanctuary::world([128., 294.]);
    crate::satellite::contains_polygon(
        &OVERHANG,
        [(tx + x * SCALE - fx) / super::sanctuary::SCALE, (ty + y * SCALE - fy) / super::sanctuary::SCALE],
    )
}
/// Cached contact shadow beneath the stone lip, in untrimmed sprite pixels.
pub fn contact_light(x: f64, y: f64) -> f32 {
    for distance in (3..=48).step_by(3) {
        if occluded(x, y - distance as f64) {
            return 0.62 + 0.38 * distance as f32 / 48.;
        }
    }
    1.
}
pub fn contains(x: f64, y: f64) -> bool {
    ((x - HIT[0]) / HIT[2]).powi(2) + ((y - HIT[1]) / HIT[3]).powi(2) <= 1. && !occluded(x, y)
}
/// Only exposed parts of the brain intercept pointer input, in the same source
/// coordinates as the cached art and masks. Coalesce each row into hit strips.
pub fn hit_regions() -> Vec<[u32; 4]> {
    let mut regions = vec![];
    for y in (110..350).step_by(2) {
        let mut start = None;
        for x in 205..=565 {
            if x < 565 && contains(x as f64 + 0.5, y as f64 + 1.) {
                start.get_or_insert(x);
            } else if let Some(left) = start.take() {
                regions.push([left, y, x, y + 2]);
            }
        }
    }
    regions
}
#[derive(Debug, Clone)]
pub struct Particle {
    pub x: f64,
    pub y: f64,
    pub alpha: f64,
    pub size: f64,
    pub mote: bool,
}
pub fn sample(t: f64, reduced: bool) -> (f64, Vec<Particle>) {
    if reduced {
        return (0.19, vec![]);
    }
    let mut particles = vec![];
    for (i, [x, y]) in [[278., 397.], [351., 435.]].into_iter().enumerate() {
        let age = (t + i as f64 * 4.6 / 2.).rem_euclid(4.6);
        if age < 3.1 {
            let u = age / 3.1;
            particles.push(Particle {
                x: x + (u * 3. + i as f64).sin() * 4. * u,
                y: y + 145. * u * u,
                // Stronger, longer-lived light reads at the small world scale.
                alpha: (u * 10.).min(1.) * (1. - u).powf(0.65),
                size: 9. + (i % 2) as f64 * 2.5,
                mote: false,
            });
            if u > 0.35 {
                particles.push(Particle {
                    x: x + (u * 7. + i as f64).sin() * 7.,
                    y: y + 145. * u * u - 12.,
                    alpha: (1. - u).sqrt() * 0.8,
                    size: 3.,
                    mote: true,
                });
            }
        }
    }
    (0.19 - 0.09 * (TAU * t / 5.6).cos(), particles)
}
pub fn smooth(current: f64, target: f64, dt: f64, reduced: bool) -> f64 {
    if reduced { target } else { current + (target - current) * (1. - (-dt.max(0.) / 0.16).exp()) }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn revision_four_transform_matches_art_and_hit_area() {
        let a = super::super::art::Catalogue::bundled();
        let sprite = &a.0["rootmind/rootmind_768.png"];
        assert_eq!(sprite.anchor, ATTACHMENT);
        let [x, y] = top();
        assert_eq!([x + ATTACHMENT[0] * SCALE, y + ATTACHMENT[1] * SCALE], anchor());
        let fraction = 340. * SCALE / (1017. * super::super::sanctuary::SCALE);
        assert!((0.05..=0.06).contains(&fraction));
        // The left tangent remains exposed; the raised right edge is behind stone.
        assert!(contains(HIT[0] - HIT[2], HIT[1]));
        assert!(!contains(HIT[0] - HIT[2] - 1., HIT[1]));
    }
    #[test]
    fn overhang_hides_upper_roots_but_leaves_the_body_in_one_recess() {
        assert!(occluded(337., 87.), "upper roots tuck behind the broad west slab");
        assert!(!contains(337., 87.));
        assert!(occluded(385., 150.), "the stone must visibly cover the crown, not just meet the roots");
        assert!(!contains(385., 150.));
        assert!(!occluded(500., 200.), "the adjacent stone tooth must not bite into the body");
        let foundation_left = super::super::sanctuary::world([128., 294.])[0];
        let art_right = (top()[0] + 562. * SCALE - foundation_left) / super::super::sanctuary::SCALE;
        assert!(art_right < 155., "the complete sprite must clear the second ledge to the right");
        assert!(!occluded(HIT[0], HIT[1]));
        assert!(contains(HIT[0], HIT[1]));
        for [left, top, right, bottom] in hit_regions() {
            for x in left..right {
                assert!(!occluded(x as f64 + 0.5, (top + bottom) as f64 / 2.));
            }
        }
    }
    #[test]
    fn motion_is_bounded_and_reduced_is_still() {
        for n in 0..3600 {
            let (pulse, p) = sample(n as f64 / 60., false);
            assert!((0.099..=0.281).contains(&pulse));
            assert!(p.len() <= 4);
            assert!(p.iter().all(|p| p.x >= 0. && p.x <= 768. && p.y >= 0. && p.y < 700.));
            let (pulse, p) = sample(n as f64 / 60., true);
            assert_eq!(pulse, 0.19);
            assert!(p.is_empty());
        }
        assert!(contains(385., 230.));
        assert!(!contains(0., 0.));
    }
    #[test]
    fn hover_smoothing_is_frame_rate_independent() {
        let a = smooth(0., 1., 0.16, false);
        let mut b = 0.;
        for _ in 0..10 {
            b = smooth(b, 1., 0.016, false);
        }
        assert!((a - b).abs() < 1e-12);
        assert_eq!(smooth(0., 1., 0., true), 1.);
    }
}
