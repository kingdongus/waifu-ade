//! Pixel chrome only. Text, control bounds and focus remain native UI elements.
use image::{Pixel, RgbaImage};

/// Repeat the middle cell; never stretch a corner or decorative edge.
fn slice(p: u32, extent: u32, source_extent: u32) -> u32 {
    if p < 16 {
        p
    } else if p >= extent - 16 {
        source_extent - (extent - p)
    } else {
        16 + (p - 16) % (source_extent - 32).max(1)
    }
}

/// Composite authored 16px nine-slice cells over a separately repeating surface.
/// The output is device resolution and nearest-neighbour sampled, including at
/// fractional display scales. It is drawn 1:1; this never flattens native text.
pub fn raster(master: Option<&RgbaImage>, surface: Option<&RgbaImage>, width: u32, height: u32, scale: f32) -> RgbaImage {
    let scale = scale.max(1.);
    let (w, h) = ((width as f32 / scale).ceil() as u32, (height as f32 / scale).ceil() as u32);
    RgbaImage::from_fn(width, height, |x, y| {
        let (x, y) = ((x as f32 / scale) as u32, (y as f32 / scale) as u32);
        let mut p = surface.map_or(image::Rgba([0, 0, 0, 0]), |s| *s.get_pixel(x % s.width(), y % s.height()));
        if let Some(m) = master {
            // Tab art is 48×32; its horizontal middle repeats, with the 32px
            // native height anchored to the bottom of its larger hit target.
            let my = if m.height() == 32 {
                if y < h.saturating_sub(32) {
                    return p;
                }
                y - h.saturating_sub(32)
            } else {
                slice(y, h.max(32), m.height())
            };
            let mx = slice(x, w.max(32), m.width());
            if mx < m.width() && my < m.height() {
                p.blend(m.get_pixel(mx, my));
            }
        }
        p
    })
}

/// Stretch nine independently sampled cells. Insets are source texels; borders
/// are device pixels. Premultiplied bilinear sampling prevents dark alpha fringes.
pub fn light_slice(source: &RgbaImage, width: u32, height: u32, insets: [u32; 4], border: u32, fill: bool) -> RgbaImage {
    let [top, right, bottom, left] = insets;
    let bx = border.min(width / 2);
    let by = border.min(height / 2);
    let xs = [0, left, source.width() - right, source.width()];
    let ys = [0, top, source.height() - bottom, source.height()];
    let xd = [0, bx, width - bx, width];
    let yd = [0, by, height - by, height];
    let mut out = RgbaImage::new(width, height);
    for row in 0..3 {
        for col in 0..3 {
            if row == 1 && col == 1 && !fill {
                continue;
            }
            for y in yd[row]..yd[row + 1] {
                for x in xd[col]..xd[col + 1] {
                    let sx = (xs[col] as f32
                        + ((x - xd[col]) as f32 + 0.5) * (xs[col + 1] - xs[col]) as f32 / (xd[col + 1] - xd[col]) as f32
                        - 0.5)
                        .clamp(xs[col] as f32, (xs[col + 1] - 1) as f32);
                    let sy = (ys[row] as f32
                        + ((y - yd[row]) as f32 + 0.5) * (ys[row + 1] - ys[row]) as f32 / (yd[row + 1] - yd[row]) as f32
                        - 0.5)
                        .clamp(ys[row] as f32, (ys[row + 1] - 1) as f32);
                    let x0 = sx.floor() as u32;
                    let y0 = sy.floor() as u32;
                    let fx = sx - x0 as f32;
                    let fy = sy - y0 as f32;
                    let mut sum = [0.0f32; 4];
                    for (xx, yy, weight) in [
                        (x0, y0, (1. - fx) * (1. - fy)),
                        ((x0 + 1).min(xs[col + 1] - 1), y0, fx * (1. - fy)),
                        (x0, (y0 + 1).min(ys[row + 1] - 1), (1. - fx) * fy),
                        ((x0 + 1).min(xs[col + 1] - 1), (y0 + 1).min(ys[row + 1] - 1), fx * fy),
                    ] {
                        let p = source.get_pixel(xx, yy);
                        let a = p[3] as f32 / 255.;
                        for c in 0..3 {
                            sum[c] += p[c] as f32 * a * weight;
                        }
                        sum[3] += a * weight;
                    }
                    if sum[3] > 0. {
                        out.put_pixel(
                            x,
                            y,
                            image::Rgba([
                                (sum[0] / sum[3]).round() as u8,
                                (sum[1] / sum[3]).round() as u8,
                                (sum[2] / sum[3]).round() as u8,
                                (sum[3] * 255.).round() as u8,
                            ]),
                        );
                    }
                }
            }
        }
    }
    out
}

/// Two comfortable columns, with a project rail only when both still fit.
pub fn layout(width: f32) -> (bool, usize) {
    if width >= 1060. {
        (true, 2)
    } else if width >= 700. {
        (false, 2)
    } else {
        (false, 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn light_material_keeps_corner_sizes_and_transparent_centers() {
        let source = RgbaImage::from_fn(6, 6, |x, y| image::Rgba([if x < 2 && y < 2 { 240 } else { 30 }, 40, 60, 255]));
        for scale in [1., 1.25, 1.5, 2.] {
            let border = (8.0f32 * scale).round() as u32;
            let w = (320. * scale) as u32;
            let h = (160. * scale) as u32;
            let frame = light_slice(&source, w, h, [2; 4], border, false);
            assert_eq!(frame.get_pixel(border - 1, border - 1)[0], 240);
            assert_eq!(frame.get_pixel(border, border)[3], 0);
            assert_eq!(frame.get_pixel(w / 2, h / 2)[3], 0);
            let panel = light_slice(&source, w, h, [2; 4], border, true);
            assert_eq!(panel.get_pixel(w / 2, h / 2)[3], 255);
        }
        for size in [1, 2, 8] {
            light_slice(&source, size, size, [2; 4], 10, true);
        }
    }

    #[test]
    fn imported_pack_matches_its_manifest() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/ui");
        let manifest: serde_json::Value = serde_json::from_slice(&std::fs::read(root.join("asset_manifest.json")).unwrap()).unwrap();
        for asset in manifest["assets"].as_array().unwrap() {
            let name = asset["path"].as_str().unwrap();
            let image = image::open(root.join(name)).unwrap();
            assert_eq!(image.width(), asset["width"].as_u64().unwrap() as u32, "{name}");
            assert_eq!(image.height(), asset["height"].as_u64().unwrap() as u32, "{name}");
            assert_eq!(image.width() % 16, 0, "{name}");
            assert_eq!(image.height() % 16, 0, "{name}");
        }
    }
    #[test]
    fn corners_and_surface_repeat_at_every_viewport_and_scale() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/ui/sprites");
        let m = image::open(root.join("nine_slice/window_gold_48.png")).unwrap().into_rgba8();
        let s = image::open(root.join("surfaces/window_ink_32.png")).unwrap().into_rgba8();
        for width in [360, 768, 1440] {
            for scale in [1, 2, 3] {
                let r = raster(Some(&m), Some(&s), width * scale, 500 * scale, scale as f32);
                for (x, y) in [(3, 3), (12, 10)] {
                    let mut expected = *s.get_pixel(x, y);
                    expected.blend(m.get_pixel(x, y));
                    assert_eq!(r.get_pixel(x * scale, y * scale), &expected);
                }
                assert_eq!(r.get_pixel(100 * scale, 100 * scale), s.get_pixel(4, 4));
                assert_eq!(r.get_pixel(132 * scale, 132 * scale), s.get_pixel(4, 4));
                assert_eq!(r.get_pixel((width - 4) * scale, 3 * scale)[3], 255);
            }
        }
    }
    #[test]
    fn cards_keep_readable_width_at_responsive_breakpoints() {
        assert_eq!(layout(328.), (false, 1));
        assert_eq!(layout(668.), (false, 1));
        assert_eq!(layout(736.), (false, 2));
        assert_eq!(layout(1100.), (true, 2));
    }
}
