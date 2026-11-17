//! Where the Hearth is in the window: the camera that frames it, whether any of it is in view,
//! what its retained drawing was made from, and the boxes its buildings answer the pointer in.
use companion_hub::hearth::{self, RADIUS};
use companion_hub::world::{Camera, Viewport};

/// The camera that shows the whole Hearth, leaving `bottom` pixels free for the toolbar.
pub(in crate::hub) fn home_camera(viewport: Viewport, bottom: f64) -> Camera {
    let v = Viewport { width: viewport.width, height: (viewport.height - bottom).max(140.) };
    let zoom = ((v.width - 48.) / 940.).min((v.height - 64.) / 590.).clamp(0.18, 1.);
    Camera { zoom, x: -v.width / 2., y: -35. * zoom - v.height / 2. }
}

/// Whether any of the Hearth, with room for its glow, is in the window.
pub(in crate::hub) fn visible(camera: &Camera, viewport: &Viewport) -> bool {
    let c = camera.world_point(hearth::CENTRE);
    let margin = (RADIUS + 160.0) * camera.zoom;
    c.x + margin > 0.0 && c.y + margin > 0.0 && c.x - margin < viewport.width && c.y - margin < viewport.height
}

/// Everything outside the Hearth's own state that its retained settlement is drawn from. The
/// settlement is drawn again when this differs from what it was last drawn with.
#[derive(Clone, Copy, PartialEq)]
pub(in crate::hub) struct Drawn {
    pub camera: Camera,
    pub viewport: Viewport,
    pub connected: bool,
    pub display_scale: f32,
    /// Lighting on, ambient light only, idle illumination.
    pub lighting: (bool, bool, bool),
    /// Drawn while the zoom moved, from rasters of another size: drawn again when it rests.
    pub zooming: bool,
}

/// One strip of a building's silhouette as a box in the building's hit area: `[left, top, width,
/// height]` in logical pixels. `strip` is in art pixels, `opaque` the art pixel the hit area starts
/// at, `unit` the logical pixels an art pixel covers and `device` the display's scale.
///
/// A strip can be a single row of art: far out it is less than half a device pixel tall, and a box
/// that size rounds away. Each strip covers every device pixel it touches, so the whole shape
/// answers the pointer at any zoom.
pub(in crate::hub) fn strip_box(strip: [u32; 4], opaque: [u32; 2], unit: f64, device: f64) -> [f64; 4] {
    let edge = |art: u32, from: u32| (art as f64 - from as f64) * unit * device;
    let (x0, y0) = (edge(strip[0], opaque[0]).floor(), edge(strip[1], opaque[1]).floor());
    let (x1, y1) = (edge(strip[2], opaque[0]).ceil(), edge(strip[3], opaque[1]).ceil());
    [x0 / device, y0 / device, (x1 - x0) / device, (y1 - y0) / device]
}

/// Whether the art pixel position is in one of the silhouette's strips.
pub(in crate::hub) fn in_silhouette(strips: &[[u32; 4]], x: f64, y: f64) -> bool {
    strips.iter().any(|r| x >= r[0] as f64 && x < r[2] as f64 && y >= r[1] as f64 && y < r[3] as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_home_camera_centres_the_hearth_above_the_toolbar() {
        let c = home_camera(Viewport { width: 1440., height: 900. }, 0.);
        assert_eq!(c.zoom, 1.);
        assert_eq!((c.x, c.y), (-720., -485.));
        // A toolbar leaves less height: the Hearth is framed in what is left.
        let with_bar = home_camera(Viewport { width: 1440., height: 900. }, 300.);
        assert!(with_bar.zoom < 1.);
        assert_eq!(with_bar.y, -35. * with_bar.zoom - 300.);
        // Never closer than the art's own size, never farther than the smallest zoom.
        assert_eq!(home_camera(Viewport { width: 5000., height: 4000. }, 0.).zoom, 1.);
        assert_eq!(home_camera(Viewport { width: 100., height: 100. }, 0.).zoom, 0.18);
    }

    #[test]
    fn the_hearth_is_in_view_at_home_and_not_far_away() {
        let viewport = Viewport { width: 1440., height: 900. };
        let home = home_camera(viewport, 0.);
        assert!(visible(&home, &viewport));
        let margin = RADIUS + 160.;
        let centre = home.world_point(hearth::CENTRE);
        // Panned until the Hearth and its glow are just past the left edge.
        let gone = Camera { x: home.x + centre.x + margin + 1., ..home };
        assert!(!visible(&gone, &viewport));
        let edge = Camera { x: home.x + centre.x + margin - 1., ..home };
        assert!(visible(&edge, &viewport));
    }

    /// The bug behind `beacon-silhouette-distant`: at the farthest zoom a one-row strip was a
    /// quarter of a device pixel tall and its box rounded away.
    #[test]
    fn no_strip_vanishes_at_any_zoom() {
        for device in [1., 2., 3.] {
            for zoom in [0.18, 0.25, 0.4, 0.65, 1., 2.] {
                for scale in [0.5, 0.75, 1.] {
                    for row in 0..200u32 {
                        let [x, y, w, h] = strip_box([10, row, 11, row + 1], [3, 0], scale * zoom, device);
                        assert!(w * device >= 1. && h * device >= 1., "strip {row} at zoom {zoom} scale {scale} @{device}x: {w}x{h}");
                        // Whole device pixels, containing the strip's true extent.
                        for v in [x, y, w, h] {
                            assert!(((v * device).round() - v * device).abs() < 1e-9);
                        }
                        let unit = scale * zoom;
                        assert!(y <= row as f64 * unit + 1e-9 && y + h >= (row + 1) as f64 * unit - 1e-9);
                        assert!(x <= 7. * unit + 1e-9 && x + w >= 8. * unit - 1e-9);
                    }
                }
            }
        }
    }

    #[test]
    fn a_strip_on_whole_pixels_is_left_as_it_is() {
        assert_eq!(strip_box([4, 6, 20, 9], [4, 2], 1., 2.), [0., 4., 16., 3.]);
    }

    #[test]
    fn the_silhouette_excludes_its_right_and_bottom_edges() {
        let strips = [[2, 2, 6, 3], [3, 3, 5, 8]];
        assert!(in_silhouette(&strips, 2., 2.));
        assert!(in_silhouette(&strips, 5.9, 2.9));
        assert!(!in_silhouette(&strips, 6., 2.5));
        assert!(!in_silhouette(&strips, 2.5, 3.5), "beside the lower strip");
        assert!(in_silhouette(&strips, 4., 7.9));
        assert!(!in_silhouette(&strips, 4., 8.));
    }
}
