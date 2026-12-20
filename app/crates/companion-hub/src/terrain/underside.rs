//! Grow outwards from a stable centre. Each sheet contains three compositions,
//! top to bottom. Adjacent spans use different art, even across a shuffle.
use super::{
    Liquid, Recipe, RgbaImage, Stream, hash,
    raster::{mix, shade},
};

pub(super) const MAX_WIDTH: f64 = 600.;
const WIDTH: usize = 320;
const HEIGHT: usize = 148;
pub(super) const SIZE: (u32, u32) = (WIDTH as u32, HEIGHT as u32 * 3);
pub(super) const MAX_HEIGHT: f64 = MAX_WIDTH * HEIGHT as f64 / WIDTH as f64;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Piece {
    start: usize,
    width: usize,
    variant: usize,
    flip: bool,
    random: u32,
}

fn pieces(seed: u32, left: usize, right: usize, centre: usize, pixel: f64) -> Vec<Piece> {
    let margin = (right - left) / 24;
    let (left, right) = (left + margin, right - margin);
    let half = ((MAX_WIDTH * 0.5 / pixel) as usize).min((right - left) / 2);
    let centre = centre.clamp(left + half, right - half);
    let roll = hash(seed, 0, 0);
    let first = roll as usize % 3;
    let mut pieces = vec![Piece { start: centre - half, width: 2 * half, variant: first, flip: roll & 4 != 0, random: roll }];
    for side in [-1, 1] {
        let mut edge = if side < 0 { centre - half } else { centre + half };
        let mut remaining = if side < 0 { edge - left } else { right - edge };
        let mut previous = first;
        let mut step = 1;
        while remaining as f64 * pixel >= 84. {
            let random = hash(seed, side * step, 17);
            let width = remaining.min((((390 + random % 135) as f64 / pixel) as usize).max(1));
            let start = if side < 0 { edge - width } else { edge };
            // The first two wings complete the trio. Vary subsequent pairs
            // independently without placing identical motifs side by side.
            let turn = if step == 1 { (side < 0) ^ (roll & 8 != 0) } else { random & 1 != 0 };
            let variant = (previous + 1 + usize::from(turn)) % 3;
            pieces.push(Piece { start, width, variant, flip: random & 4 != 0, random });
            previous = variant;
            remaining -= width;
            edge = if side < 0 { start } else { start + width };
            step += 1;
        }
    }
    pieces
}

#[test]
fn growth_adds_distinct_wings_without_rerolling_the_centre() {
    let mut sequences = std::collections::HashSet::new();
    for seed in 0..32 {
        let small = pieces(seed, 500, 900, 700, 2.);
        let medium = pieces(seed, 205, 1195, 700, 2.);
        let large = pieces(seed, 0, 1400, 700, 2.);
        assert_eq!(small[0], large[0]);
        let coverage = |layout: &[Piece]| layout.iter().map(|p| p.width).sum::<usize>();
        assert!(coverage(&large) > coverage(&medium));
        // The inner edge stays put while the outermost piece grows.
        // A new piece on the left shifts the right side's vector indices.
        let inner_edge = |p: &Piece| if p.start < 700 { p.start + p.width } else { p.start };
        for old in &medium[1..] {
            let new = large[1..].iter().find(|p| inner_edge(p) == inner_edge(old)).unwrap();
            assert_eq!((old.variant, old.flip), (new.variant, new.flip));
        }
        let mut order = large.clone();
        order.sort_by_key(|p| p.start);
        for pair in order.windows(2) {
            assert_ne!(pair[0].variant, pair[1].variant);
            assert_eq!(pair[0].start + pair[0].width, pair[1].start);
        }
        sequences.insert(order.iter().map(|p| p.variant).collect::<Vec<_>>());
    }
    assert!(sequences.len() > 1, "the island seed should change the layout");
}

// In source pixels, at the rock lip or just inside the open pipe.
fn outlets(material: &str, variant: usize) -> &'static [(Liquid, usize, usize)] {
    match (material, variant) {
        ("forest", _) => &[(Liquid::Water, 261, 17)],
        ("cyberpunk_city", 0) => &[(Liquid::Ooze, 88, 59), (Liquid::Ooze, 229, 68)],
        ("cyberpunk_city", 1) => &[(Liquid::Ooze, 136, 60)],
        ("cyberpunk_city", 2) => &[(Liquid::Ooze, 212, 57)],
        _ => &[],
    }
}

pub(super) struct Cliff<'a> {
    pub front: &'a [usize],
    pub bottom: &'a [usize],
    pub origin: [f64; 2],
    pub pixel: f64,
}

impl Cliff<'_> {
    pub fn paint(&self, out: RgbaImage, art: &RgbaImage, recipe: &Recipe) -> (RgbaImage, Vec<Stream>) {
        let Self { front, bottom, origin, pixel } = *self;
        let Some(left) = front.iter().position(|&y| y > 0) else { return (out, vec![]) };
        let right = front.iter().rposition(|&y| y > 0).unwrap() + 1;
        let centre = ((recipe.anchor[0] - origin[0]) / pixel).round() as usize;
        let pieces = pieces(recipe.seed, left, right, centre, pixel);
        let (w, h) = out.dimensions();
        let rows = (h as usize).max(bottom.iter().max().unwrap() + pieces[0].width * HEIGHT / WIDTH);
        let mut bytes = out.into_raw();
        bytes.resize(rows * w as usize * 4, 0);
        let mut out = RgbaImage::from_raw(w, rows as u32, bytes).unwrap();
        let mut streams = vec![];
        for (i, piece) in pieces.into_iter().enumerate() {
            let Piece { start, width, variant, flip, random } = piece;
            let height = width * HEIGHT / WIDTH;
            if height < 8 {
                continue;
            }
            let end = start + width;
            let baseline = bottom[start..end].iter().sum::<usize>() / width;
            let join = height / 5;
            // A carved face spanning two ledges needs one level support.
            // Only the mask needs a rigid span. Vines and stones at the
            // ends still follow their own ledges.
            let lintel = (recipe.material == "ancient_ruins" && variant == 1).then(|| {
                let inset = width * 3 / 10;
                let ledge = *front[start + inset..end - inset].iter().max().unwrap();
                baseline.max(ledge + join)
            });
            let seam = |x: usize| match lintel {
                Some(level) if x.abs_diff(start + width / 2) <= width / 5 => level.max(front[x] + join),
                _ => baseline.clamp(front[x] + join, bottom[x] + join),
            };
            let top = |x: usize| front[x] + (bottom[x] - front[x]) / 6;
            for x in start..end {
                if front[x] == 0 {
                    continue;
                }
                let foot = bottom[x];
                let seam = seam(x);
                // Continue the existing masonry over deep steps. Stretching
                // the thin trim over the entire drop smears its texture.
                let top = if lintel.is_some() { top(x).max(seam.saturating_sub(2 * join)) } else { top(x) };
                for y in foot + 1..=top {
                    let row = front[x] + (y - front[x]) % (foot - front[x] + 1);
                    out[(x as u32, y as u32)] = shade(out[(x as u32, row as u32)], 0.8);
                }
                let rock = out[(x as u32, foot as u32)];
                let u = ((x - start) * 2 + 1) * WIDTH / (2 * width);
                let u = if flip { WIDTH - 1 - u } else { u };
                for y in top..seam + height - join {
                    let v = if y < seam { (y - top) * join / (seam - top) } else { join + y - seam };
                    let v = (2 * v + 1) * HEIGHT / (2 * height);
                    let source = art[(u as u32, (variant * HEIGHT + v) as u32)];
                    if source[3] < 128 {
                        continue;
                    }
                    let dst = &mut out[(x as u32, y as u32)];
                    let tinted = mix(shade(source, 0.79), rock, 0.20);
                    let coverage = ((y - top) as f64 / ((foot.saturating_sub(top)) as f64 * 0.68).max(1.)).min(1.);
                    *dst = mix(*dst, tinted, coverage);
                    dst[3] = 255;
                }
            }
            for &(liquid, u, v) in outlets(&recipe.material, variant) {
                // A single waterfall stays the focus even on a very large forest.
                if liquid == Liquid::Water && i != 0 {
                    continue;
                }
                let x = start + (if flip { WIDTH - u } else { u }) * width / WIDTH;
                if front[x] == 0 {
                    continue;
                }
                let y = if v * 5 < HEIGHT { top(x) + v * (seam(x) - top(x)) * 5 / HEIGHT } else { seam(x) + v * height / HEIGHT - join };
                let at = [origin[0] - recipe.anchor[0] + x as f64 * pixel, origin[1] - recipe.anchor[1] + y as f64 * pixel];
                streams.push(Stream {
                    liquid,
                    at,
                    scale: width as f64 * pixel / WIDTH as f64,
                    phase: (random as usize + u) % Liquid::FRAMES,
                });
            }
        }
        (out, streams)
    }
}
