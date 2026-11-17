//! Terrain generation is asynchronous and keyed by geometry/material, never camera or animation.
use crate::hub::HubView;
use companion_hub::islands::Catalogue;
use companion_hub::terrain::{Raster, Recipe, Renderer};
use gpui::prelude::*;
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
    pub ready: HashMap<String, Cached>,
    pub(super) pending: HashMap<String, String>,
    pub generated: u64,
}
impl Landscape {
    pub fn new(repo: &std::path::Path, cat: &Catalogue) -> Self {
        Self {
            renderer: Arc::new(Renderer::load(&repo.join("app/assets/terrain"), cat).expect("bundled terrain materials")),
            ready: HashMap::new(),
            pending: HashMap::new(),
            generated: 0,
        }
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
