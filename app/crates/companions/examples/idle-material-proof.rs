//! Native Metal proof: linear radiance, atlas-half isolation, clipping and unlit UI.
use gpui::{prelude::*, *};
use image::{Frame, Rgba, RgbaImage};
use std::{sync::Arc, time::Duration};
const AMBIENT: [f32; 3] = [0.11, 0.16, 0.23];
struct Proof {
    world: Arc<RenderImage>,
    ui: Arc<RenderImage>,
    crop: bool,
}
impl Render for Proof {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let (world, ui, crop) = (self.world.clone(), self.ui.clone(), self.crop);
        canvas(
            |_, _, _| (),
            move |b: Bounds<Pixels>, _, w, _| {
                w.paint_world_lighting(WorldLighting {
                    sky_coordinates: [0.; 4],
                    sky: [0.; 4],
                    ambient: AMBIENT,
                    lights: vec![],
                    resolution: 1.,
                    stats: Arc::default(),
                });
                let left = Bounds::new(b.origin, size(b.size.width / 2., b.size.height));
                let image_bounds = if crop {
                    Bounds::new(
                        point(left.origin.x - px(23.), left.origin.y - px(17.)),
                        size(left.size.width + px(46.), left.size.height + px(34.)),
                    )
                } else {
                    left
                };
                w.paint_image(left, image_bounds, Corners::default(), world.clone(), 0, false).unwrap();
                let right = Bounds::new(point(b.origin.x + b.size.width / 2., b.origin.y), size(b.size.width / 2., b.size.height));
                w.paint_image(right, right, Corners::default(), ui.clone(), 0, false).unwrap();
            },
        )
        .size_full()
    }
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
                    cx.new(|_| {
                        let mut packed = RgbaImage::from_pixel(8, 16, Rgba([128, 128, 128, 255]));
                        for y in 8..16 {
                            for x in 0..8 {
                                packed.put_pixel(x, y, Rgba([16, 32, 48, 255]));
                            }
                        }
                        Proof {
                            world: Arc::new(RenderImage::new(vec![Frame::new(packed)]).with_world_radiance()),
                            ui: Arc::new(RenderImage::new(vec![Frame::new(RgbaImage::from_pixel(512, 512, Rgba([128, 128, 128, 255])))])),
                            crop: false,
                        }
                    })
                },
            )
            .unwrap();
        cx.activate(true);
        cx.spawn(async move |cx| {
            for crop in [false, true] {
                window
                    .update(cx, |p, _, cx| {
                        p.crop = crop;
                        cx.notify();
                    })
                    .unwrap();
                cx.background_executor().timer(Duration::from_millis(250)).await;
                window
                    .update(cx, |_, w, _| {
                        let img = w.render_to_image().unwrap();
                        let mut worst = 0;
                        let grey = ((128. / 255. + 0.055_f32) / 1.055).powf(2.4);
                        for (x, y, p) in img.enumerate_pixels() {
                            if x < 4 || y < 4 || x >= img.width() - 4 || y >= img.height() - 4 || x.abs_diff(img.width() / 2) < 4 {
                                continue;
                            }
                            for c in 0..3 {
                                let expected = if x > img.width() / 2 {
                                    128.
                                } else {
                                    let l = grey * AMBIENT[c] + [48., 32., 16.][c] * 2. / 255.;
                                    (1.055 * l.powf(1. / 2.4) - 0.055) * 255.
                                };
                                worst = worst.max(p[c].abs_diff(expected.round() as u8));
                            }
                        }
                        img.save("/tmp/idle-material-proof.png").unwrap();
                        println!(
                            "center world {:?}, ui {:?}",
                            img.get_pixel(img.width() / 4, img.height() / 2),
                            img.get_pixel(img.width() * 3 / 4, img.height() / 2)
                        );
                        assert!(worst <= 2, "linear material mismatch: crop={crop} worst={worst}");
                        println!("PASS idle material crop={crop}: worst channel error {worst}/255; UI unchanged");
                    })
                    .unwrap();
            }
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
}
