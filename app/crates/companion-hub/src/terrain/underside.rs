//! Attach a single authored silhouette to the exposed front of a satellite.
//! Keep the lower artwork rigid. Only the upper band follows individual
//! cliff columns, so a change of slope cannot shear the gears or arches.
use super::raster::{mix, shade};
use image::{
    RgbaImage,
    imageops::{FilterType, resize},
};

pub(super) const MAX_WIDTH: f64 = 600.;

pub(super) fn paint(out: RgbaImage, art: &RgbaImage, front: &[usize], bottom: &[usize], pixel: f64) -> RgbaImage {
    let Some(left) = front.iter().position(|&y| y > 0) else { return out };
    let right = front.iter().rposition(|&y| y > 0).unwrap() + 1;
    let width = ((right - left) * 4 / 5).min((MAX_WIDTH / pixel) as usize);
    let height = width * art.height() as usize / art.width() as usize;
    if height < 8 {
        return out;
    }
    let start = (left + right - width) / 2;
    let end = start + width;
    let layer = resize(art, width as u32, height as u32, FilterType::Nearest);
    let baseline = bottom[start..end].iter().sum::<usize>() / width;
    let (w, h) = out.dimensions();
    let join = height / 5;
    let seam = |x: usize| baseline.clamp(front[x] + join, bottom[x] + join);
    let rows = (h as usize).max((start..end).map(seam).max().unwrap() + height - join);
    let mut bytes = out.into_raw();
    bytes.resize(rows * w as usize * 4, 0);
    let mut out = RgbaImage::from_raw(w, rows as u32, bytes).unwrap();
    for x in start..end {
        if front[x] == 0 {
            continue;
        }
        let foot = bottom[x];
        let top = front[x] + (foot - front[x]) / 6;
        let seam = seam(x);
        let rock = out[(x as u32, foot as u32)];
        for y in top..seam + height - join {
            let v = if y < seam { (y - top) * join / (seam - top) } else { join + y - seam };
            let source = layer[((x - start) as u32, v as u32)];
            // Dither fading spray on the terrain grid. Alpha stays binary at every zoom.
            if source[3] == 0 || (source[3] < 255 && super::hash(0, x as i32, y as i32) % 255 >= source[3] as u32) {
                continue;
            }
            let dst = &mut out[(x as u32, y as u32)];
            let tinted = mix(shade(source, 0.79), rock, 0.20);
            let coverage = if y <= foot { ((y - top) as f64 / ((foot - top) as f64 * 0.68).max(1.)).min(1.) } else { 1. };
            *dst = mix(*dst, tinted, coverage);
            dst[3] = 255;
        }
    }
    out
}
