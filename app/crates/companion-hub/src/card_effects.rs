//! Portable card-effect sampling, matching the approved effects_profile.json.
pub const CAP: usize = 104;
pub fn hover(current: f32, target: bool, dt: f32, reduced: bool) -> f32 {
    let target = if target { 1. } else { 0. };
    if reduced { target } else { current + (target - current) * (1. - (-dt.max(0.) / 0.14).exp()) }
}
pub fn pulse(time: f32, reduced: bool) -> f32 {
    if reduced { 1. } else { 0.91 + 0.09 * (time * std::f32::consts::FRAC_PI_2).sin() }
}
#[derive(Debug, Clone, Copy)]
pub struct Ember {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub alpha: f32,
    pub ivory: bool,
}
pub fn ember(i: usize, time: f32, width: f32, height: f32, gain: f32) -> Ember {
    let seed = (i as f32 * 0.618_034).fract();
    let life = (time / (2.2 + seed * 1.1) + seed).rem_euclid(1.);
    let side = if i.is_multiple_of(2) { -1. } else { 1. };
    let wave = (life * std::f32::consts::PI).sin();
    Ember {
        x: if side < 0. { -1. } else { 1. + width } + side * (3. + wave * 9. + seed * 3.),
        y: 18. + (height - 58.) * (i as f32 * 0.371).fract() - life * (60. + seed * 65.),
        width: 1.5 + seed * 1.5,
        height: 3. + seed * 2.,
        alpha: wave * (0.5 + seed * 0.4) * if i >= 16 { gain } else { 1. },
        ivory: i.is_multiple_of(5),
    }
}
/// How many embers a row holds at most: it is a seventh of a card's height.
pub const ROW_EMBERS: usize = 10;

/// An ember of a list row in Ubermode: it rises from the row's lower edge to its upper one, somewhere
/// along its length, and never leaves the row's box (a row has no gutter to drift into).
pub fn row_ember(i: usize, time: f32, width: f32, height: f32, gain: f32) -> Ember {
    let seed = (i as f32 * 0.618_034).fract();
    let life = (time / (1.6 + seed * 1.2) + seed).rem_euclid(1.);
    let wave = (life * std::f32::consts::PI).sin();
    let (w, h) = (1.5 + seed * 1.5, 3. + seed * 2.);
    let along = (i as f32 * 0.371 + (time / (2.8 + seed * 1.2)).floor() * 0.137).fract();
    Ember {
        x: (6. + (width - 12.) * along + wave * 4. * if i.is_multiple_of(2) { -1. } else { 1. }).clamp(w, (width - w).max(w)),
        y: (height - 4. - life * (height - 8.)).clamp(h, (height - h).max(h)),
        width: w,
        height: h,
        alpha: wave * (0.5 + seed * 0.4) * if i >= 6 { gain } else { 1. },
        ivory: i.is_multiple_of(5),
    }
}

/// Focused/hovered cards get first choice, then distribute the remaining slots
/// evenly. A slot can be invisible in its phase; the cap is still conservative.
pub fn budgets(priority: &[bool]) -> Vec<usize> {
    let mut out = vec![0; priority.len()];
    let mut left = CAP;
    for (i, p) in priority.iter().enumerate() {
        if *p {
            let n = 26.min(left);
            out[i] = n;
            left -= n;
        }
    }
    for slot in 0..16 {
        for (i, p) in priority.iter().enumerate() {
            if !p && left > 0 && out[i] == slot {
                out[i] += 1;
                left -= 1;
            }
        }
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_rows_embers_stay_inside_it() {
        let (width, height) = (640., 62.);
        let mut seen = 0;
        for i in 0..ROW_EMBERS {
            for step in 0..400 {
                let e = row_ember(i, step as f32 * 0.05, width, height, 1.);
                assert!(e.x - e.width >= 0. && e.x + e.width <= width, "{i} at {step}: x {}", e.x);
                assert!(e.y - e.height >= 0. && e.y + e.height <= height, "{i} at {step}: y {}", e.y);
                assert!((0. ..=1.).contains(&e.alpha));
                seen += usize::from(e.alpha > 0.3);
            }
        }
        assert!(seen > 1000, "they are seen for a good part of their lives: {seen}");
    }
    #[test]
    fn motion_contract() {
        assert_eq!(hover(0., true, 0.01, true), 1.);
        assert_eq!(hover(1., false, 0.01, true), 0.);
        assert!((hover(0., true, 0.14, false) - 0.63212055).abs() < 0.0001);
        for t in 0..100 {
            let p = pulse(t as f32 / 10., false);
            assert!((0.82..=1.).contains(&p));
            assert_eq!(pulse(t as f32, true), 1.);
        }
    }
    #[test]
    fn priority_and_global_cap() {
        for n in [0, 1, 4, 10, 100] {
            let mut p = vec![false; n];
            if n > 0 {
                p[n - 1] = true;
            }
            let b = budgets(&p);
            assert!(b.iter().sum::<usize>() <= CAP);
            if n > 0 {
                assert_eq!(b[n - 1], 26);
            }
        }
    }
    #[test]
    fn particles_stay_in_side_gutters_and_extra_slots_fade() {
        for i in 0..26 {
            for t in 0..100 {
                let e = ember(i, t as f32 / 10., 232., 448., 0.);
                assert!(e.x < 0. || e.x > 232.);
                assert!((1.5..=3.).contains(&e.width));
                if i >= 16 {
                    assert_eq!(e.alpha, 0.);
                }
            }
        }
    }
}
