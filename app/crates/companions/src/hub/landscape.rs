//! Terrain generation is asynchronous and keyed by geometry/material, never camera or animation.
use crate::hub::HubView;
use companion_hub::islands::Catalogue;
use companion_hub::terrain::{Liquid, Raster, Recipe, Renderer};
use gpui::{Bounds, Pixels, RenderImage, canvas, point, prelude::*, px};
use std::collections::HashMap;
use std::sync::Arc;

pub(super) struct Cached {
    pub signature: String,
    pub generation: u64,
    pub anchor: [f64; 2],
    pub raster: Arc<Raster>,
    pub support: Vec<[f64; 2]>,
}
pub(super) struct Landscape {
    renderer: Arc<Renderer>,
    water: Arc<RenderImage>,
    ooze: Arc<RenderImage>,
    pub ready: HashMap<String, Cached>,
    pub(super) pending: HashMap<String, String>,
    pub generated: u64,
}
impl Landscape {
    pub fn new(repo: &std::path::Path, cat: &Catalogue) -> Self {
        let animation = |liquid: Liquid| {
            let frames: Vec<_> = (0..Liquid::FRAMES)
                .map(|i| {
                    let mut pixels = liquid.texture(i);
                    for p in pixels.pixels_mut() {
                        p.0.swap(0, 2);
                    }
                    image::Frame::new(pixels)
                })
                .collect();
            Arc::new(RenderImage::new(frames))
        };
        Self {
            water: animation(Liquid::Water),
            ooze: animation(Liquid::Ooze),
            renderer: Arc::new(Renderer::load(&repo.join("app/assets/terrain"), cat).expect("bundled terrain materials")),
            ready: HashMap::new(),
            pending: HashMap::new(),
            generated: 0,
        }
    }

    // Keep motion outside the retained ground layer. Use the cached terrain's
    // outlets until the replacement raster arrives, including during growth.
    pub fn streams(&self, project: &str, radius: f64, zoom: f64, ms: u64, still: bool) -> Option<impl IntoElement + use<>> {
        let raster = self.ready.get(project)?.raster.clone();
        if raster.streams.is_empty() {
            return None;
        }
        let water = self.water.clone();
        let ooze = self.ooze.clone();
        Some(
            canvas(
                |_, _, _| (),
                move |b: Bounds<Pixels>, _, window, _| {
                    for stream in &raster.streams {
                        let scale = stream.scale * zoom;
                        let w = Liquid::WIDTH as f64 * scale;
                        let h = Liquid::HEIGHT as f64 * scale;
                        let origin = point(
                            b.origin.x + px(((radius + stream.at[0]) * zoom - w / 2.) as f32),
                            b.origin.y + px(((radius + stream.at[1]) * zoom) as f32),
                        );
                        let bounds = Bounds::new(origin, super::size_px(w, h));
                        if bounds.intersects(&window.content_mask().bounds) {
                            let image = match stream.liquid {
                                Liquid::Water => water.clone(),
                                Liquid::Ooze => ooze.clone(),
                            };
                            let _ = window.paint_image(bounds, bounds, gpui::Corners::default(), image, stream.frame(ms, still), false);
                        }
                    }
                },
            )
            .absolute()
            .size_full(),
        )
    }
}
impl HubView {
    pub(super) fn prepare_terrain(&mut self, cx: &mut Context<Self>) {
        let layout = self.layout.as_ref().unwrap();
        let keep = |key: &str| layout.projects.iter().any(|t| t.project == key);
        self.landscape.ready.retain(|k, _| keep(k));
        self.landscape.pending.retain(|k, _| keep(k));
        let mut jobs = vec![];
        for t in &layout.projects {
            if !self.camera.island_visible(t, self.viewport) {
                continue;
            }
            let (signature, plan) = &self.plans[&t.project];
            if self.terrain_current(&t.project, signature) {
                continue;
            }
            jobs.push((t, signature, plan));
        }
        // Bound CPU work and serve the oldest visible terrain first. Taking the
        // first two projects every time would starve a third during continuous
        // resizing, leaving its occupants ahead of its displayed ground.
        jobs.sort_by_key(|(t, _, _)| self.landscape.ready.get(&t.project).map_or(0, |r| r.generation));
        let jobs: Vec<_> = jobs
            .into_iter()
            .take(2usize.saturating_sub(self.landscape.pending.len()))
            .map(|(t, signature, plan)| {
                (t.project.clone(), signature.clone(), Recipe::satellite(t, plan, self.biome_of(&t.project), self.satellites.projection))
            })
            .collect();
        for (key, signature, recipe) in jobs {
            self.landscape.pending.insert(key.clone(), signature.clone());
            let anchor = recipe.anchor;
            let support = recipe.outline.clone();
            let renderer = self.landscape.renderer.clone();
            let work = cx.background_executor().spawn(async move { renderer.render(&recipe) });
            cx.spawn(async move |this, cx| {
                let raster = Arc::new(work.await);
                let _ = this.update(cx, |h, cx| {
                    if h.landscape.pending.get(&key) != Some(&signature) {
                        return;
                    }
                    h.landscape.pending.remove(&key);
                    h.landscape.generated += 1;
                    h.landscape.ready.insert(key, Cached { signature, generation: h.landscape.generated, raster, anchor, support });
                    h.redraw(cx);
                });
            })
            .detach();
        }
    }
    fn terrain_current(&self, key: &str, signature: &str) -> bool {
        self.landscape.ready.get(key).is_some_and(|r| r.signature == signature) || self.landscape.pending.contains_key(key)
    }
}
