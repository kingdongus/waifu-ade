//! Whether the camera follows the window. Until the user takes it, the camera shows the whole
//! field and is fitted again when the field's shape or the window's size changes; a camera saved
//! with the workspace is put back once the field is laid out.
use companion_hub::hearth;
use companion_hub::world::{Camera, Layout, Viewport};
use companion_state::workspace_view::SavedCamera;

pub(super) struct Following {
    /// The camera has been set for the field as it is laid out now.
    fitted: bool,
    /// The camera follows the window: nobody has moved it.
    auto: bool,
    /// A saved camera waiting for the field to be laid out.
    restore: Option<SavedCamera>,
}

impl Default for Following {
    fn default() -> Self {
        Self { fitted: false, auto: true, restore: None }
    }
}

impl Following {
    /// Put this camera back when the field is next laid out.
    pub fn restore(&mut self, saved: SavedCamera) {
        self.restore = Some(saved);
    }

    /// The field has a new shape, or the window a new size: shown whole again, unless the user
    /// has taken the camera.
    pub fn shape_changed(&mut self) {
        if self.auto {
            self.fitted = false;
        }
    }

    /// The camera for the field as laid out now: a saved one put back, a fresh fit where one is
    /// due, else `camera` as it is.
    pub fn settle(&mut self, camera: Camera, layout: &Layout, viewport: Viewport) -> Camera {
        let mut camera = camera;
        if let Some(saved) = self.restore.take() {
            self.auto = saved.auto_fit;
            camera = if saved.auto_fit {
                hearth::fit(layout, viewport)
            } else {
                hearth::constrain(
                    Camera {
                        x: saved.center_x * saved.zoom - viewport.width / 2.,
                        y: saved.center_y * saved.zoom - viewport.height / 2.,
                        zoom: saved.zoom,
                    },
                    layout,
                    viewport,
                )
            };
            self.fitted = true;
        }
        if !self.fitted {
            self.fitted = true;
            camera = hearth::fit(layout, viewport);
        }
        camera
    }

    /// The user moved the camera from `before` to `after`. A touch that moved nothing leaves the
    /// camera following the window.
    pub fn moved(&mut self, before: Camera, after: Camera) {
        if before != after {
            self.auto = false;
        }
    }

    /// The camera was fitted to the whole field on request: it follows the window again.
    pub fn fit(&mut self) {
        self.auto = true;
    }

    /// The camera was put somewhere on purpose (a jump to a companion, the Hearth's home view):
    /// it stays there.
    pub fn placed(&mut self) {
        self.auto = false;
        self.fitted = true;
    }

    /// The camera to save with the workspace: the one still waiting to be put back, else the
    /// current one once the field has been laid out.
    pub fn saved(&self, camera: Camera, viewport: Viewport) -> Option<SavedCamera> {
        if let Some(saved) = &self.restore {
            return Some(saved.clone());
        }
        self.fitted.then_some(SavedCamera {
            center_x: (camera.x + viewport.width / 2.) / camera.zoom,
            center_y: (camera.y + viewport.height / 2.) / camera.zoom,
            zoom: camera.zoom,
            auto_fit: self.auto,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIEW: Viewport = Viewport { width: 1200., height: 800. };
    const SMALL: Viewport = Viewport { width: 700., height: 500. };

    fn layout() -> Layout {
        Layout { width: 0., height: 0., projects: vec![] }
    }

    #[test]
    fn the_first_layout_is_fitted_and_then_left_alone() {
        let mut f = Following::default();
        let start = Camera { x: 0., y: 0., zoom: 1. };
        assert_eq!(f.saved(start, VIEW), None, "nothing to save before the field is laid out");
        let fitted = f.settle(start, &layout(), VIEW);
        assert_eq!(fitted, hearth::fit(&layout(), VIEW));
        assert_eq!(f.settle(fitted, &layout(), VIEW), fitted);
    }

    #[test]
    fn a_camera_nobody_moved_follows_the_window() {
        let mut f = Following::default();
        let fitted = f.settle(Camera { x: 0., y: 0., zoom: 1. }, &layout(), VIEW);
        f.shape_changed();
        assert_eq!(f.settle(fitted, &layout(), SMALL), hearth::fit(&layout(), SMALL));
    }

    #[test]
    fn a_camera_the_user_moved_stays_where_it_is() {
        let mut f = Following::default();
        let fitted = f.settle(Camera { x: 0., y: 0., zoom: 1. }, &layout(), VIEW);
        // A touch that moved nothing: still following.
        f.moved(fitted, fitted);
        f.shape_changed();
        assert_eq!(f.settle(fitted, &layout(), SMALL), hearth::fit(&layout(), SMALL));
        let fitted = hearth::fit(&layout(), SMALL);
        let panned = Camera { x: fitted.x + 40., ..fitted };
        f.moved(fitted, panned);
        f.shape_changed();
        assert_eq!(f.settle(panned, &layout(), VIEW), panned);
        // Fitting on request makes it follow again.
        f.fit();
        f.shape_changed();
        assert_eq!(f.settle(panned, &layout(), VIEW), hearth::fit(&layout(), VIEW));
    }

    #[test]
    fn a_placed_camera_stays_and_is_saved_as_taken() {
        let mut f = Following::default();
        let home = Camera { x: -600., y: -435., zoom: 1. };
        f.placed();
        f.shape_changed();
        assert_eq!(f.settle(home, &layout(), VIEW), home);
        let saved = f.saved(home, VIEW).unwrap();
        assert!(!saved.auto_fit);
        assert_eq!((saved.center_x, saved.center_y, saved.zoom), (0., -35., 1.));
    }

    #[test]
    fn a_saved_camera_is_put_back_once_and_reported_until_then() {
        let saved = SavedCamera { center_x: 10., center_y: -20., zoom: 0.5, auto_fit: false };
        let mut f = Following::default();
        f.restore(saved.clone());
        assert_eq!(f.saved(Camera { x: 0., y: 0., zoom: 1. }, VIEW), Some(saved.clone()), "not yet put back");
        let wanted = Camera { x: 10. * 0.5 - 600., y: -20. * 0.5 - 400., zoom: 0.5 };
        let back = f.settle(Camera { x: 0., y: 0., zoom: 1. }, &layout(), VIEW);
        assert_eq!(back, hearth::constrain(wanted, &layout(), VIEW));
        // It was a camera the user had taken: a new shape does not refit it.
        f.shape_changed();
        assert_eq!(f.settle(back, &layout(), SMALL), back);
        assert!(!f.saved(back, VIEW).unwrap().auto_fit);
    }

    #[test]
    fn a_saved_following_camera_is_fitted_and_keeps_following() {
        let mut f = Following::default();
        f.placed();
        f.restore(SavedCamera { center_x: 999., center_y: 999., zoom: 2., auto_fit: true });
        let back = f.settle(Camera { x: 0., y: 0., zoom: 1. }, &layout(), VIEW);
        assert_eq!(back, hearth::fit(&layout(), VIEW));
        f.shape_changed();
        assert_eq!(f.settle(back, &layout(), SMALL), hearth::fit(&layout(), SMALL));
    }
}
