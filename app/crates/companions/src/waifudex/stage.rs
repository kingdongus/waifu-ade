//! Registry-authored frame geometry, anchored on the neutral display plinth.
use crate::ui::parse_hex;
use gpui::{Context, RenderImage, Task, Window, canvas, div, img, prelude::*, px};
use std::{
    cell::Cell,
    collections::HashMap,
    path::PathBuf,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};
#[derive(Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Metadata {
    pub frame_width: f64,
    pub frame_height: f64,
    pub frames_per_direction: usize,
    pub duration_ms: u64,
    pub direction_order: Vec<String>,
    pub anchor: Anchor,
}
#[derive(Clone, serde::Deserialize)]
pub(super) struct Anchor {
    pub x: f64,
    pub y: f64,
}
impl Default for Metadata {
    fn default() -> Self {
        Self {
            frame_width: 64.,
            frame_height: 64.,
            frames_per_direction: 4,
            duration_ms: 180,
            direction_order: vec!["down".into(), "left".into(), "right".into(), "up".into()],
            anchor: Anchor { x: 32., y: 63. },
        }
    }
}
pub(super) struct StageView {
    repo: PathBuf,
    id: String,
    pub meta: Metadata,
    pub direction: usize,
    pub walking: bool,
    pub reduced: bool,
    pub mini: bool,
    pub width: f32,
    accent: String,
    started: Instant,
    rendered: HashMap<(usize, usize, u32), Arc<RenderImage>>,
    painted: Rc<Cell<Instant>>,
    task: Option<Task<()>>,
}
impl StageView {
    pub fn new(repo: PathBuf, id: String, accent: String, mini: bool, reduced: bool) -> Self {
        let meta = std::fs::read(repo.join("art/walks").join(&id).join("manifest.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self {
            repo,
            id,
            meta,
            direction: 0,
            walking: false,
            reduced,
            mini,
            width: if mini { 96. } else { 360. },
            accent,
            started: Instant::now(),
            rendered: HashMap::new(),
            painted: Rc::new(Cell::new(Instant::now())),
            task: None,
        }
    }
    pub fn play(&mut self, playing: bool, cx: &mut Context<Self>) {
        self.walking = playing;
        if !playing || self.reduced {
            self.task = None;
            cx.notify();
            return;
        }
        if self.task.is_some() {
            return;
        }
        self.started = Instant::now();
        let interval = Duration::from_millis(self.meta.duration_ms.max(60));
        self.task = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(interval).await;
                if this
                    .update(cx, |v, cx| {
                        // An unpainted/offscreen or hidden surface cannot drive frame work.
                        if v.walking && !v.reduced && v.painted.get().elapsed() < Duration::from_millis(500) {
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        }));
        cx.notify();
    }
    fn sprite(&mut self, window: &Window) -> Option<Arc<RenderImage>> {
        let frame = if self.walking && !self.reduced {
            self.started.elapsed().as_millis() as usize / self.meta.duration_ms.max(1) as usize % self.meta.frames_per_direction.max(1)
        } else {
            0
        };
        let logical = if self.mini { 48. } else { self.width * 224. / 640. };
        let pixels = (logical * window.scale_factor()).round().max(1.) as u32;
        let key = (self.direction, frame, pixels);
        if let Some(image) = self.rendered.get(&key) {
            return Some(image.clone());
        }
        let direction = self.meta.direction_order.get(self.direction)?;
        let source = image::open(self.repo.join(format!("app/assets/walks/{}/{direction}-{frame}.png", self.id))).ok()?.into_rgba8();
        let height = (pixels as f64 * source.height() as f64 / source.width() as f64).round().max(1.) as u32;
        let mut raster = image::imageops::resize(&source, pixels, height, image::imageops::FilterType::Nearest);
        for pixel in raster.pixels_mut() {
            pixel.0.swap(0, 2);
        }
        let image = Arc::new(RenderImage::new(vec![image::Frame::new(raster)]));
        if self.rendered.len() > 32 {
            self.rendered.clear();
        }
        self.rendered.insert(key, image.clone());
        Some(image)
    }
}
impl Render for StageView {
    fn render(&mut self, w: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let width = self.width;
        let (height, contact, sprite, stage_y, stage_h, path) = if self.mini {
            (96., [48., 80.], 48., 64., 32., "ledge_192.png")
        } else {
            (width * 420. / 640., [width / 2., width * 324. / 640.], width * 224. / 640., width * 100. / 640., width / 2., "stage_640.png")
        };
        let mut stage = div()
            .relative()
            .w(px(width))
            .h(px(height))
            .child(img(self.repo.join("app/assets/waifudex/stage").join(path)).absolute().top(px(stage_y)).w(px(width)).h(px(stage_h)))
            .child(
                div()
                    .absolute()
                    .left(px(contact[0] - sprite * 0.35))
                    .top(px(contact[1] - sprite * 0.05))
                    .w(px(sprite * 0.7))
                    .h(px(sprite * 0.1))
                    .rounded_full()
                    .bg(parse_hex(&self.accent))
                    .opacity(0.18),
            )
            .child(
                div()
                    .absolute()
                    .left(px(contact[0] - sprite * 0.23))
                    .top(px(contact[1] - sprite * 0.03))
                    .w(px(sprite * 0.46))
                    .h(px(sprite * 0.06))
                    .rounded_full()
                    .bg(gpui::rgba(0x09091280)),
            );
        if let Some(image) = self.sprite(w) {
            stage = stage.child(
                img(image)
                    .absolute()
                    .left(px(contact[0] - self.meta.anchor.x as f32 * sprite / self.meta.frame_width as f32))
                    .top(px(contact[1] - self.meta.anchor.y as f32 * sprite / self.meta.frame_width as f32))
                    .w(px(sprite))
                    .h(px(sprite * self.meta.frame_height as f32 / self.meta.frame_width as f32)),
            );
        } else {
            stage = stage.child(div().absolute().top(px(8.)).text_size(px(crate::tokens::text::CAPTION)).child("Sprite unavailable"));
        }
        let painted = self.painted.clone();
        stage
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| {
                        if bounds.intersects(&window.content_mask().bounds) {
                            painted.set(Instant::now());
                        }
                    },
                )
                .absolute()
                .size_full(),
            )
            .into_any_element()
    }
}
