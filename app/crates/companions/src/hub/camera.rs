//! Where the camera is and how it gets there: following, gliding to a project or a waifu, fitting, zooming, and what is saved of it.
use super::{CAMERA_REST, HubView, JUMP_ZOOM, pixels};
use companion_hub::hearth;
use companion_hub::world::{Camera, Member, Pt, basename};
use gpui::Context;
use std::time::Instant;

impl HubView {
    /// Centres the view on a project's island. False when it is not on the field (yet).
    pub(super) fn focus_project(&mut self, project: &str, cx: &mut Context<Self>) -> bool {
        let placed = self.centre_on_project(project);
        if placed {
            self.redraw(cx);
        }
        placed
    }

    /// Puts the island of `project` in the middle of the view, at the art's own size, and keeps
    /// the camera there (the field is not fitted again). False when it is not on the field.
    pub(super) fn centre_on_project(&mut self, project: &str) -> bool {
        let Some(at) = self.layout.as_ref().and_then(|l| l.projects.iter().find(|t| t.project == project)).map(|t| (t.x, t.y)) else {
            return false;
        };
        self.set_camera(Camera { x: at.0 - self.viewport.width / 2., y: at.1 - self.viewport.height / 2., zoom: 1. });
        self.following.placed();
        true
    }

    /// Keep track of whether the camera is in motion, and whether its zoom is, for the scenery
    /// and the rasters (`pixels::set_camera_motion`): from a change until `CAMERA_REST` has
    /// passed without another. The frame it comes to rest in draws everything exactly again.
    pub(super) fn note_camera(&mut self, now: Instant) {
        let rested = |at: Option<Instant>| at.filter(|at| now.duration_since(*at) < CAMERA_REST);
        (self.camera_moved, self.zoom_changed) = (rested(self.camera_moved), rested(self.zoom_changed));
        if self.camera != self.camera_seen {
            // The first drawing is not a move: there is nothing kept or coarser to show yet.
            if self.field_renders > 0 {
                self.camera_moved = Some(now);
                if self.camera.zoom != self.camera_seen.zoom {
                    self.zoom_changed = Some(now);
                }
            }
            self.camera_seen = self.camera;
        }
        pixels::set_camera_motion(self.camera_moved.is_some(), self.zoom_changed.is_some());
    }

    /// Self-test (`--glide`): the camera moves in every frame for ten seconds, there and back twice.
    pub(super) fn glide(&mut self, dt: f64) {
        let mode = crate::GLIDE.load(std::sync::atomic::Ordering::Relaxed);
        let t = self.started.elapsed().as_secs_f64();
        // Ten seconds of it: a frame that takes longer than the display's interval leaves the main
        // thread no time for anything else, the self-test's own clock included.
        if mode == 0 || !(2. ..12.).contains(&t) {
            return;
        }
        // Four legs of two and a half seconds, there and back twice: it ends where it began.
        let forward = (((t - 2.) / 2.5) as u64).is_multiple_of(2);
        let sign = if forward { 1. } else { -1. };
        let camera = if mode == 1 {
            Camera { x: self.camera.x + sign * 360. * dt, y: self.camera.y + sign * 120. * dt, ..self.camera }
        } else {
            let centre = Pt { x: self.viewport.width / 2., y: self.viewport.height / 2. };
            self.camera.zoomed(self.camera.zoom * (sign * 0.35 * dt).exp(), centre)
        };
        self.set_camera(camera);
    }

    pub(crate) fn saved_camera(&self) -> Option<companion_state::workspace_view::SavedCamera> {
        self.following.saved(self.camera, self.viewport)
    }

    pub(crate) fn restore_camera(&mut self, saved: companion_state::workspace_view::SavedCamera, cx: &mut Context<Self>) {
        self.following.restore(saved);
        cx.notify();
    }

    pub(super) fn set_camera(&mut self, c: Camera) {
        let next = self.layout.as_ref().map_or(c, |l| hearth::constrain(c, l, self.viewport));
        self.following.moved(self.camera, next);
        self.camera = next;
    }

    pub fn fit(&mut self, cx: &mut Context<Self>) {
        if let Some(l) = &self.layout {
            self.camera = hearth::fit(l, self.viewport);
            self.following.fit();
            self.redraw(cx);
        }
    }

    pub fn zoom_at_centre(&mut self, zoom: f64, cx: &mut Context<Self>) {
        let c = self.camera.zoomed(zoom, Pt { x: self.viewport.width / 2.0, y: self.viewport.height / 2.0 });
        self.set_camera(c);
        self.redraw(cx);
    }

    pub fn demo_focus_project(&mut self, name: &str, cx: &mut Context<Self>) {
        if let Some(t) = self.layout.as_ref().and_then(|l| l.projects.iter().find(|t| basename(&t.project) == name)) {
            self.set_camera(Camera { x: t.x - self.viewport.width / 2., y: t.y - self.viewport.height / 2., zoom: 1. });
            self.redraw(cx);
        }
    }

    /// A chat's "Jump to": the view centres on the companion in `terminal` (zoomed in enough to see it),
    /// which stays selected for a moment. False when it is not on the field.
    pub fn focus_member(&mut self, terminal: &str, cx: &mut Context<Self>) -> bool {
        let Some(key) = self.member_by_terminal(terminal).map(Member::key) else { return false };
        let Some(at) = self.mail_anchors().0.get(&key).map(|(_, a)| Pt { x: a.x, y: a.y }) else { return false };
        let zoom = self.camera.zoom.max(JUMP_ZOOM);
        self.set_camera(Camera { x: at.x * zoom - self.viewport.width / 2.0, y: at.y * zoom - self.viewport.height / 2.0, zoom });
        self.following.placed();
        self.gestures.spotlight(key, Instant::now());
        self.redraw(cx);
        true
    }

    /// Self-test: where the companion in `terminal` stands on screen, against the view's centre.
    pub fn jump_debug(&self, terminal: &str) -> String {
        let Some(key) = self.member_by_terminal(terminal).map(Member::key) else { return "not on the field".into() };
        let Some(at) = self.mail_anchors().0.get(&key).map(|(_, a)| Pt { x: a.x, y: a.y }) else { return "no anchor".into() };
        let p = self.camera.world_point(at);
        format!(
            "sprite_on_screen=({:.0},{:.0}) view_centre=({:.0},{:.0}) zoom={:.2} selected={} links={}",
            p.x,
            p.y,
            self.viewport.width / 2.0,
            self.viewport.height / 2.0,
            self.camera.zoom,
            self.selected(&key),
            self.members.iter().filter(|m| !m.parent.is_empty() && (m.parent == key || m.key() == key)).count()
        )
    }
}
