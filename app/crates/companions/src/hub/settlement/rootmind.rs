//! Independently retained Rootmind: only this small layer animates, never the terrain.
use super::*;
use companion_hub::hearth::rootmind as model;
use gpui::{RenderImage, Task, img};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
pub(in crate::hub) struct RootmindView {
    hub: WeakEntity<HubView>,
    clock: f64,
    last: Instant,
    gain: f64,
    pub(super) focused: bool,
    pub(super) zoom: f64,
    reduced: bool,
    active: bool,
    masks: Vec<Arc<RenderImage>>,
    base: Option<Arc<RenderImage>>,
    repo: std::path::PathBuf,
    /// When the Hub last stepped this view in a frame of its own.
    driven: Instant,
    _tick: Task<()>,
}
impl RootmindView {
    pub(super) fn new(hub: WeakEntity<HubView>, cx: &mut Context<Self>) -> Self {
        let tick = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(33)).await;
                if this
                    .update(cx, |v, cx| {
                        // While the Hub draws its own frames it steps this view with them
                        // (`HubView::step_rootmind`): a second clock would have the window drawn
                        // between the Hub's frames, for this view alone.
                        if v.driven.elapsed() < Duration::from_millis(200) {
                            return;
                        }
                        let state = v.hub.update(cx, |h, cx| h.rootmind_state(cx)).ok();
                        let Some(state) = state else { return };
                        v.advance(state, cx);
                    })
                    .is_err()
                {
                    break;
                }
            }
        });
        Self {
            hub,
            clock: 0.,
            last: Instant::now(),
            gain: 0.,
            focused: false,
            zoom: 1.,
            reduced: false,
            active: false,
            masks: vec![],
            base: None,
            repo: crate::ui::repo(),
            driven: Instant::now().checked_sub(Duration::from_secs(1)).unwrap_or_else(Instant::now),
            _tick: tick,
        }
    }
    /// Takes in where the Hub has it and whether it is in view, hovered and still, moves its
    /// glow and its clock on, and draws again if anything shows a change.
    fn advance(&mut self, (active, reduced, hover, zoom): (bool, bool, bool, f64), cx: &mut Context<Self>) {
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f64().min(0.1);
        self.last = now;
        let changed = self.reduced != reduced || self.active != active || self.zoom != zoom;
        self.active = active;
        self.reduced = reduced;
        self.zoom = zoom;
        if !active {
            return;
        }
        let before = self.gain;
        self.gain = model::smooth(self.gain, if hover || self.focused { 1. } else { 0. }, dt, reduced);
        if !reduced {
            self.clock += dt;
        }
        if changed || !reduced || (self.gain - before).abs() > 0.001 {
            cx.notify();
        }
    }
    /// The Hub's step, in one of its own frames: this view is drawn with that frame.
    pub(in crate::hub) fn drive(&mut self, state: (bool, bool, bool, f64), cx: &mut Context<Self>) {
        self.driven = Instant::now();
        self.advance(state, cx);
    }
    fn load(&mut self) {
        if !self.masks.is_empty() {
            return;
        }
        let outline = hearth::sanctuary::bundled().outline;
        let [top_x, top_y] = model::top();
        let occlude = |pixels: &mut image::RgbaImage, light_mask: bool| {
            for (x, y, pixel) in pixels.enumerate_pixels_mut() {
                if pixel.0[3] == 0 {
                    continue;
                }
                if model::occluded(x as f64 + 0.5, y as f64 + 0.5)
                    || companion_hub::satellite::contains_polygon(
                        &outline,
                        [top_x + x as f64 * model::SCALE, top_y + y as f64 * model::SCALE],
                    )
                {
                    pixel.0[3] = 0;
                } else {
                    let light = model::contact_light(x as f64 + 0.5, y as f64 + 0.5);
                    if light_mask {
                        pixel.0[3] = (pixel.0[3] as f32 * light) as u8;
                    } else {
                        for c in &mut pixel.0[..3] {
                            *c = (*c as f32 * light) as u8;
                        }
                    }
                }
            }
        };
        if let Ok(image) = image::open(self.repo.join("app/assets/hearth/rootmind/rootmind_768.png")) {
            let mut pixels = image.into_rgba8();
            occlude(&mut pixels, false);
            for pixel in pixels.pixels_mut() {
                pixel.0.swap(0, 2);
            }
            self.base = Some(Arc::new(RenderImage::new(vec![image::Frame::new(pixels)])));
        }
        for (file, color, blur, boost) in [
            ("pulse_paths.png", [237, 188, 230], 5., 4.),
            ("pulse_paths.png", [255, 241, 210], 0., 1.),
            ("hover_roots.png", [238, 224, 177], 5., 4.),
            ("hover_roots.png", [244, 231, 186], 0., 1.),
            ("pulse_paths.png", [255, 242, 215], 2., 1.7),
        ] {
            let Ok(image) = image::open(self.repo.join("app/assets/hearth/rootmind").join(file)) else { return };
            let mut pixels = image.into_rgba8();
            if blur > 0. {
                pixels = image::imageops::blur(&pixels, blur);
            }
            for pixel in pixels.pixels_mut() {
                pixel.0 = [color[2], color[1], color[0], (pixel.0[3] as f32 * boost).min(255.) as u8];
            }
            occlude(&mut pixels, true);
            self.masks.push(Arc::new(RenderImage::new(vec![image::Frame::new(pixels)])));
        }
    }
    pub(super) fn debug(&self) -> String {
        let (pulse, p) = model::sample(self.clock, self.reduced);
        format!(
            "active={} reduced={} time={:.3} pulse={pulse:.3} particles={} hover={:.3}",
            self.active,
            self.reduced,
            self.clock,
            p.len(),
            self.gain
        )
    }
}
impl Render for RootmindView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        self.load();
        let s = (model::SCALE * self.zoom) as f32;
        let u = |n: f32| px(n * s);
        let (pulse, particles) = model::sample(self.clock, self.reduced);
        let mut layer = div()
            .relative()
            .size_full()
            .child(img(self.base.clone().expect("bundled Rootmind art")).absolute().left(px(0.)).top(px(0.)).w(u(768.)).h(u(512.)));
        for (i, mask) in self.masks.iter().enumerate() {
            let alpha = if i < 2 {
                pulse
            } else {
                self.gain
                    * match i {
                        2 => 0.65,
                        3 => 0.7,
                        _ => 0.28,
                    }
            };
            layer = layer.child(img(mask.clone()).absolute().left(px(0.)).top(px(0.)).w(u(768.)).h(u(512.)).opacity(alpha as f32));
        }
        for p in particles {
            let width = p.size * 2.;
            let height = if p.mote { p.size * 2. } else { p.size * 3.35 };
            layer = layer.child(
                img(self.repo.join("app/assets/hearth/rootmind").join(if p.mote { "mote.png" } else { "droplet.png" }))
                    .absolute()
                    .left(u((p.x - width / 2.) as f32))
                    .top(u((p.y - height / 2.) as f32))
                    .w(u(width as f32))
                    .h(u(height as f32))
                    .opacity(p.alpha as f32),
            );
        }
        layer
    }
}

impl HubView {
    /// Whether the Rootmind is in view, whether motion is reduced, whether it is hovered, and the zoom.
    pub(in crate::hub) fn rootmind_state(&self, cx: &gpui::App) -> (bool, bool, bool, f64) {
        let [x, y] = model::top();
        let p = self.camera.world_point(Pt { x, y });
        let z = self.camera.zoom;
        (
            self.visible
                && self.watched
                && p.x + 768. * model::SCALE * z > 0.
                && p.x < self.viewport.width
                && p.y + 700. * model::SCALE * z > 0.
                && p.y < self.viewport.height,
            self.settings.reduced_motion || cx.reduce_motion(),
            self.hearth.pointer.hovered() == Some(Target::Rootmind),
            z,
        )
    }
    /// Steps the Rootmind with the Hub's own frames, every other one (its motion is slow): it
    /// is then drawn in the frame the Hub draws anyway, not in one of its own between them.
    pub(in crate::hub) fn step_rootmind(&mut self, cx: &mut Context<Self>) {
        // Only while the Hub draws frames of its own. At rest (reduced motion, say) it ticks a
        // few times a second for housekeeping: too slow for a hover's glow, which the view's
        // own clock then takes care of, as it did before.
        if !self.animating() || !self.tick_n.is_multiple_of(2) {
            return;
        }
        let state = self.rootmind_state(cx);
        self.hearth.rootmind_view.update(cx, |v, cx| v.drive(state, cx));
    }
}
