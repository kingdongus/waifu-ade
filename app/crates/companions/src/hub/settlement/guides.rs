//! Retained terrain, with a handful of presentation-only overlays between the
//! ground and retained architecture. No scenery rebuild on an animation tick.
use crate::hub::HubView;
use crate::hub::settlement::patch;
use companion_hub::hearth;
use companion_hub::world::Pt;
use gpui::prelude::*;
use gpui::{AnyElement, Bounds, Pixels, canvas, div, point, px};

impl HubView {
    pub(in crate::hub) fn hearth_guides(&self) -> AnyElement {
        use std::sync::atomic::Ordering::Relaxed;
        if !crate::SELFTEST.load(Relaxed) || !crate::HEARTH_GUIDES.load(Relaxed) {
            return div().into_any_element();
        }
        let c = self.hearth.composition.clone();
        let cam = self.camera;
        canvas(
            |_, _, _| (),
            move |b: Bounds<Pixels>, _, window, _| {
                let [x, y] = hearth::sanctuary::world([0., 0.]);
                let origin = cam.world_point(Pt { x, y });
                let base = point(b.origin.x + px(origin.x as f32), b.origin.y + px(origin.y as f32));
                let s = hearth::sanctuary::SCALE * cam.zoom;
                for x in (0..=1280).step_by(16) {
                    patch(window, base, s, [x as f64, 0., 0.7, 900.], 0x7dbcb0, 0.16, false);
                }
                for y in (0..=900).step_by(16) {
                    patch(window, base, s, [0., y as f64, 1280., 0.7], 0x7dbcb0, 0.16, false);
                }
                for (at, colour) in c
                    .buildings
                    .iter()
                    .map(|p| (p.at, 0xffd17a))
                    .chain(c.decorations.iter().map(|p| (p.at, if p.asset.contains("cliff_") { 0x78e7e7 } else { 0xda9fd9 })))
                    .chain(c.ground_decals.iter().map(|p| (p.at, 0xa4d76b)))
                {
                    let at = cam.world_point(Pt { x: at[0], y: at[1] });
                    patch(window, b.origin, 1., [at.x - 4., at.y, 9., 1.], colour, 0.95, false);
                    patch(window, b.origin, 1., [at.x, at.y - 4., 1., 9.], colour, 0.95, false);
                }
            },
        )
        .absolute()
        .size_full()
        .into_any_element()
    }
}
