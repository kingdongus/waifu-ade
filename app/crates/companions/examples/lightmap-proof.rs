//! Native Metal regression: compare the tiled lightmap against the original
//! all-lights-per-pixel equation, including bit boundaries, partial tiles,
//! offscreen lights and every supported map resolution. No real app state.
use gpui::{prelude::*, *};
use image::{Frame, Rgba, RgbaImage};
use std::{sync::Arc, time::Duration};

const AMBIENT: [f32; 3] = [0.11, 0.16, 0.23];
struct Proof {
    image: Arc<RenderImage>,
    count: usize,
    resolution: f32,
}

fn lights(w: f32, h: f32, count: usize) -> Vec<WorldLight> {
    (0..count)
        .map(|i| WorldLight {
            position: [((i * 73) % 151) as f32 / 150. * (w + 30.) - 15., ((i * 37) % 113) as f32 / 112. * (h + 20.) - 10.],
            radius: if i % 7 == 0 { 0.5 } else { 17. + (i * 53 % 137) as f32 },
            intensity: 0.3 + (i % 5) as f32 * 0.4,
            color: [0.1 + (i % 3) as f32 * 0.3, 0.1 + (i % 7) as f32 * 0.1, 0.8 - (i % 4) as f32 * 0.2, if i % 2 == 0 { 0.5 } else { 1. }],
        })
        .collect()
}

impl Render for Proof {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let (count, resolution, image) = (self.count, self.resolution, self.image.clone());
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let scale = window.scale_factor();
                window.paint_world_lighting(WorldLighting {
                    sky_coordinates: [0.; 4],
                    sky: [0.; 4],
                    ambient: AMBIENT,
                    lights: lights(f32::from(bounds.size.width) * scale, f32::from(bounds.size.height) * scale, count),
                    resolution,
                    stats: Arc::default(),
                });
                window.paint_image(bounds, bounds, Corners::default(), image.clone(), 0, false).unwrap();
            },
        )
        .size_full()
    }
}

fn verify(image: &RgbaImage, count: usize, resolution: f32) {
    let (w, h) = (image.width(), image.height());
    let (mw, mh) = ((w as f32 * resolution).ceil(), (h as f32 * resolution).ceil());
    let sources = lights(w as f32, h as f32, count);
    let illumination = |mx: f32, my: f32| -> [f32; 3] {
        let position = [(mx.clamp(0., mw - 1.) + 0.5) * w as f32 / mw, (my.clamp(0., mh - 1.) + 0.5) * h as f32 / mh];
        let mut sum = AMBIENT;
        for light in &sources {
            let dx = (position[0] - light.position[0]) / light.radius.max(1.);
            let dy = (position[1] - light.position[1]) / light.radius.max(1.) / light.color[3].clamp(0.1, 1.);
            let falloff = (1. - dx * dx - dy * dy).max(0.);
            for (c, value) in sum.iter_mut().enumerate() {
                *value += light.color[c] * light.intensity * falloff * falloff;
            }
        }
        std::array::from_fn(|c| AMBIENT[c] + (sum[c] - AMBIENT[c]).min(1.4))
    };
    let mut worst = 0;
    let linear_grey = ((128. / 255. + 0.055_f32) / 1.055).powf(2.4);
    let mut xs: Vec<_> = (2..w - 2).step_by(5).collect();
    let mut ys: Vec<_> = (2..h - 2).step_by(5).collect();
    // Also sample the far edges when the final partial tile is narrower
    // than our regular stride (without sampling the window's outer AA edge).
    xs.push(w - 3);
    ys.push(h - 3);
    for &y in &ys {
        for &x in &xs {
            let (mx, my) = ((x as f32 + 0.5) * mw / w as f32 - 0.5, (y as f32 + 0.5) * mh / h as f32 - 0.5);
            let a = illumination(mx.floor(), my.floor());
            let b = illumination(mx.floor() + 1., my.floor());
            let c = illumination(mx.floor(), my.floor() + 1.);
            let d = illumination(mx.floor() + 1., my.floor() + 1.);
            for channel in 0..3 {
                let upper = a[channel] + (b[channel] - a[channel]) * mx.fract();
                let lower = c[channel] + (d[channel] - c[channel]) * mx.fract();
                let linear = (linear_grey * (upper + (lower - upper) * my.fract())).clamp(0., 1.);
                let srgb = if linear <= 0.0031308 { linear * 12.92 } else { 1.055 * linear.powf(1. / 2.4) - 0.055 };
                let expected = (srgb * 255.).round() as u8;
                let delta = expected.abs_diff(image.get_pixel(x, y)[channel]);
                worst = worst.max(delta);
                assert!(
                    delta <= 2,
                    "{count} lights @{resolution}: ({x},{y}) channel {channel}: expected {expected}, got {:?}",
                    image.get_pixel(x, y)
                );
            }
        }
    }
    println!("PASS {count} lights @{resolution}: {w}×{h}, max channel error {worst}/255");
}

fn main() {
    gpui_platform::application().run(|cx| {
        let window = cx
            .open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(513.), px(389.)), cx))),
                    titlebar: None,
                    ..Default::default()
                },
                |_, cx| {
                    cx.new(|_| Proof {
                        image: Arc::new(
                            RenderImage::new(vec![Frame::new(RgbaImage::from_pixel(1, 1, Rgba([128, 128, 128, 255])))])
                                .with_world_lighting(),
                        ),
                        count: 0,
                        resolution: 1.,
                    })
                },
            )
            .unwrap();
        cx.activate(true);
        cx.spawn(async move |cx| {
            for resolution in [1., 0.5, 0.25] {
                for count in [0, 1, 31, 32, 33, 63, 64, 65, 95, 96, 97, 127, 128] {
                    window
                        .update(cx, |view, _, cx| {
                            view.count = count;
                            view.resolution = resolution;
                            cx.notify();
                        })
                        .unwrap();
                    cx.background_executor().timer(Duration::from_millis(180)).await;
                    window.update(cx, |_, window, _| verify(&window.render_to_image().unwrap(), count, resolution)).unwrap();
                }
            }
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
}
