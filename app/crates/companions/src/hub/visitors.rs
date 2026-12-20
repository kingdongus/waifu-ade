//! Decode just the current visitor off the drawing thread. The background's
//! existing clock supplies all frames, including the wait between crossings.
use super::{HubView, size_px};
use companion_hub::visitors::{Flight, KINDS, Schedule};
use gpui::{AnyElement, Bounds, Pixels, RenderImage, Window, canvas, point, prelude::*, px};
use std::{path::Path, sync::Arc, time::Instant};

pub(super) struct Visitors {
    clock: Schedule,
    last: Instant,
    image: Option<Arc<RenderImage>>,
    #[cfg(feature = "selftest")]
    preview: Option<usize>,
}

impl Visitors {
    pub fn new() -> Self {
        Self {
            clock: Schedule::new(super::epoch_ms() as u64 as u32),
            last: Instant::now(),
            image: None,
            #[cfg(feature = "selftest")]
            preview: std::env::var("WAIFU_TEST_VISITOR").ok().and_then(|name| KINDS.iter().position(|k| *k == name)),
        }
    }
}

fn load(path: &Path, flight: Flight) -> image::ImageResult<RenderImage> {
    let mut sheet = image::open(path)?.into_rgba8();
    for p in sheet.pixels_mut().filter(|p| p[3] != 0) {
        let [r, g, b] = flight.color([p[0], p[1], p[2]]);
        p.0 = [b, g, r, p[3]];
    }
    let (w, h) = (sheet.width() / 6, sheet.height() / 4);
    let frames: Vec<_> =
        (0..24).map(|i| image::Frame::new(image::imageops::crop_imm(&sheet, i % 6 * w, i / 6 * h, w, h).to_image())).collect();
    Ok(RenderImage::new(frames))
}

impl HubView {
    pub(super) fn sky_visitor(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let v = &mut self.visitors;
        let elapsed = v.last.elapsed().as_secs_f64();
        v.last = Instant::now();
        let dt = if self.watched && self.visible && elapsed < 0.5 { elapsed } else { 0. };
        let rate =
            if self.settings.background_depth && !self.settings.static_background && !self.settings.reduced_motion && !cx.reduce_motion() {
                self.settings.sky_visits_per_hour
            } else {
                0
            };
        let started = v.clock.flight.is_none();
        v.clock.advance(dt, rate, self.camera, self.viewport);
        #[cfg(feature = "selftest")]
        if rate > 0
            && let Some(kind) = v.preview.take()
        {
            let mut f = Flight::new(kind, 1, 0.19, self.camera, self.viewport);
            f.elapsed = f.duration() * 0.32;
            v.clock.flight = Some(f);
        }
        let Some(f) = v.clock.flight else {
            if let Some(old) = v.image.take() {
                let _ = window.drop_image(old);
            }
            return None;
        };
        if started {
            let path = self.repo.join("app/assets/atmosphere/visitors").join(format!("{}.png", KINDS[f.kind]));
            let task = cx.background_executor().spawn(async move { load(&path, f) });
            cx.spawn(async move |this, cx| match task.await {
                Ok(image) => {
                    let _ = this.update(cx, |hub, cx| {
                        if hub.visitors.clock.flight.is_some_and(|active| active.kind == f.kind && active.depth == f.depth) {
                            hub.visitors.image = Some(Arc::new(image));
                            hub.redraw(cx);
                        }
                    });
                }
                Err(e) => eprintln!("Could not load sky visitor {}: {e}", KINDS[f.kind]),
            })
            .detach();
        }
        let image = v.image.clone()?;
        let ([x, y, w, h], opacity) = f.placement(self.camera, self.viewport);
        let frame = f.frame();
        Some(
            canvas(
                |_, _, _| (),
                move |b: Bounds<Pixels>, _, window, _| {
                    let bounds = Bounds::new(point(b.origin.x + px(x as f32), b.origin.y + px(y as f32)), size_px(w, h));
                    if bounds.intersects(&b) {
                        window.with_element_opacity(Some(opacity), |window| {
                            let _ = window.paint_image(bounds, bounds, gpui::Corners::default(), image, frame, false);
                        });
                    }
                },
            )
            .absolute()
            .size_full()
            .into_any_element(),
        )
    }
}
