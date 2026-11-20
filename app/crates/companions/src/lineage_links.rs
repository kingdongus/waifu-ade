//! The dotted lines that join a waifu's chat in her tab to the waifus she spawned: the Hub's lineage links (dots in
//! her plate colour, a bead running from her to them), drawn in the gap between her chat and theirs.
use companion_hub::world::Pt;
use gpui::{Bounds, Context, IntoElement, Pixels, Render, Rgba, Task, Window, canvas, fill, point, prelude::*, px, size};
use std::time::{Duration, Instant};

/// How often the beads move on.
const STEP: Duration = Duration::from_millis(33);

pub struct LineageLinks {
    /// Each line, from her side to theirs, in the view's own coordinates.
    segments: Vec<(Pt, Pt)>,
    color: Rgba,
    reduced: bool,
    started: Instant,
    tick: Option<Task<()>>,
}

impl LineageLinks {
    pub fn new() -> Self {
        Self { segments: vec![], color: gpui::rgb(0xd9a25b), reduced: false, started: Instant::now(), tick: None }
    }
    /// What to draw. Changes nothing until the next frame: the lines move on by themselves.
    pub fn set(&mut self, segments: Vec<(Pt, Pt)>, color: Rgba, reduced: bool) {
        self.segments = segments;
        self.color = color;
        self.reduced = reduced;
    }
}

impl Render for LineageLinks {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Still with reduced motion; otherwise the next step is asked for while the lines are drawn, and stops
        // with them. Nor while the app is in the background: each step redraws the window.
        let now_ms = if self.reduced { 0.0 } else { self.started.elapsed().as_secs_f64() * 1000. };
        if !self.reduced && !self.segments.is_empty() && self.tick.is_none() && window.is_window_active() {
            self.tick = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(STEP).await;
                let _ = this.update(cx, |v, cx| {
                    v.tick = None;
                    cx.notify();
                });
            }));
        }
        let mut dots: Vec<(f64, f64, f64, f32)> = vec![];
        for (from, to) in &self.segments {
            for (x, y, sz, bead) in companion_hub::scene::lineage_dots(*from, *to, now_ms, 1.0, false) {
                dots.push((x, y, sz, if bead { 1.0 } else { 0.55 }));
            }
        }
        let color = self.color;
        canvas(
            |_, _, _| (),
            move |b: Bounds<Pixels>, _, window, _| {
                window.paint_layer(b, |window| {
                    for (x, y, sz, alpha) in &dots {
                        let r = Bounds::new(
                            point(b.origin.x + px(*x as f32), b.origin.y + px(*y as f32)),
                            size(px(*sz as f32), px(*sz as f32)),
                        );
                        window.paint_quad(fill(r, Rgba { a: *alpha, ..color }).corner_radii(px((*sz / 2.0) as f32)));
                    }
                })
            },
        )
        .size_full()
    }
}
