//! What the pointer is doing on the field: over a companion, carrying one, or panning the view;
//! and which companion is singled out (hovered, held, just jumped to, pointed at from a menu).
use companion_hub::world::{Camera, Pt};
use std::time::{Duration, Instant};

/// How long a companion jumped to stays selected.
const SPOTLIGHT: Duration = Duration::from_secs(4);
/// A press on a companion becomes a carry once the pointer is this many pixels away.
const CARRY_AFTER: f64 = 4.0;
/// A press on the ground becomes a pan once the pointer is this many pixels away.
const PAN_AFTER: f64 = 3.0;

/// A position in the window, as the pointer events give it.
pub(super) type At = (f32, f32);

struct Carry {
    key: String,
    from: At,
    /// Where the companion stood in its clearing when it was pressed.
    walker_at: Pt,
    moved: bool,
}

struct Pan {
    from: At,
    camera: Camera,
    moved: bool,
}

/// What a pointer move asks for.
#[derive(Debug, PartialEq)]
pub(super) enum Motion {
    /// The selection box grew or shrank.
    Marquee,
    /// The carried companion wants to stand here in its clearing.
    Carry { key: String, to: Pt },
    /// The view wants this camera.
    Pan(Camera),
}

#[derive(Default)]
pub(super) struct Gestures {
    hover: Option<String>,
    /// The companion a chat's "Jump to" centred on, and when.
    spotlight: Option<(String, Instant)>,
    /// The companion a menu row points at.
    menu_target: Option<String>,
    carry: Option<Carry>,
    pan: Option<Pan>,
    /// Shift and a drag on the ground: a box from where the button went down to the pointer.
    marquee: Option<(At, At)>,
    /// The companion just set down: the click that ends its carry does not open its chat.
    suppress_click: Option<String>,
    /// The companion the button went down on: a release on the same one is a click.
    clicking: Option<String>,
    /// Which clearing's layer last said the pointer is over one of its companions, and where the
    /// pointer was: clearings can overlap on screen, and the one drawn on top is believed.
    claim: Option<(At, usize)>,
    /// How many clearings the field was last drawn with.
    clearings: usize,
}

impl Gestures {
    /// The pointer, at `at`, is over `over`, one of the companions `keys` of a clearing, or over
    /// none of them. `rank` is the clearing's place in the drawing order: where two clearings
    /// overlap under the pointer, each says so, and the one drawn later is on top. True when the
    /// hovered companion changed.
    pub fn hover_among<'a>(&mut self, mut keys: impl Iterator<Item = &'a str>, over: Option<&str>, at: At, rank: usize) -> bool {
        match over {
            Some(key) => {
                // A clearing on top has spoken for this very position.
                if self.claim.is_some_and(|(claimed_at, by)| claimed_at == at && by > rank) {
                    return false;
                }
                self.claim = Some((at, rank));
                let changed = self.hover.as_deref() != Some(key);
                if changed {
                    self.hover = Some(key.to_owned());
                }
                changed
            }
            None => {
                // The clearing that spoke for this position no longer does.
                if self.claim.is_some_and(|(_, by)| by == rank) {
                    self.claim = None;
                }
                let was_here = self.hover.as_deref().is_some_and(|hovered| keys.any(|key| key == hovered));
                if was_here {
                    self.hover = None;
                }
                was_here
            }
        }
    }

    /// The field was drawn with this many clearings; `hover_drawn` says whether the hovered
    /// companion was among their companions. A claim is for a place in that order, and a
    /// companion that is gone cannot give its hover up itself. True when the hover was dropped.
    pub fn drawn(&mut self, clearings: usize, hover_drawn: bool) -> bool {
        if self.clearings != clearings {
            self.clearings = clearings;
            self.claim = None;
        }
        if hover_drawn || self.hover.is_none() {
            return false;
        }
        (self.hover, self.claim) = (None, None);
        true
    }

    /// The companion a click began on, if it is one of `keys`: taken, so that one release is one
    /// click at most.
    pub fn pressed_for_click<'a>(&mut self, mut keys: impl Iterator<Item = &'a str>) -> Option<String> {
        if self.clicking.as_deref().is_some_and(|pressed| keys.any(|key| key == pressed)) { self.clicking.take() } else { None }
    }

    #[cfg(test)]
    pub fn hover(&mut self, key: &str, over: bool) {
        if over {
            self.hover = Some(key.to_owned());
        } else if self.hover.as_deref() == Some(key) {
            self.hover = None;
        }
    }

    /// The button went down on a companion standing at `walker_at` in its clearing.
    pub fn press_companion(&mut self, key: &str, at: At, walker_at: Pt) {
        self.press_nothing(key);
        self.carry = Some(Carry { key: key.to_owned(), from: at, walker_at, moved: false });
    }

    /// The button went down on a companion that is not on the field (no walker): nothing is carried.
    pub fn press_nothing(&mut self, key: &str) {
        self.pan = None;
        self.suppress_click = None;
        self.clicking = Some(key.to_owned());
    }

    /// The button went down on the ground with Shift held: a selection box begins there.
    pub fn press_marquee(&mut self, at: At) {
        self.clicking = None;
        self.pan = None;
        if self.carry.is_none() {
            self.marquee = Some((at, at));
        }
    }

    /// The selection box while it is drawn: where it began, and where the pointer is.
    pub fn marquee(&self) -> Option<(At, At)> {
        self.marquee
    }

    /// The box at the release, taken: what is inside is selected.
    pub fn take_marquee(&mut self) -> Option<(At, At)> {
        self.marquee.take()
    }

    /// The button went down on the field itself. A press on a companion reaches the field too:
    /// it is a carry, not a pan.
    pub fn press_ground(&mut self, at: At, camera: Camera) {
        self.clicking = None;
        if self.carry.is_none() {
            self.pan = Some(Pan { from: at, camera, moved: false });
        }
    }

    /// The other button went down on a companion (its menu opens): nothing is carried.
    pub fn drop_carry(&mut self) {
        self.carry = None;
    }

    /// The pointer moved to `at`. `zoom` is the camera's; `flatten` is how much the islands'
    /// projection shortens the way down the screen.
    pub fn moved(&mut self, at: At, zoom: f64, flatten: f64) -> Option<Motion> {
        if let Some((_, to)) = &mut self.marquee {
            *to = at;
            return Some(Motion::Marquee);
        }
        if let Some(c) = &mut self.carry {
            let (dx, dy) = (f64::from(at.0 - c.from.0) / zoom, f64::from(at.1 - c.from.1) / zoom / flatten);
            if (dx * dx + dy * dy).sqrt() * zoom > CARRY_AFTER {
                c.moved = true;
            }
            c.moved.then(|| Motion::Carry { key: c.key.clone(), to: Pt { x: c.walker_at.x + dx, y: c.walker_at.y + dy } })
        } else if let Some(p) = &mut self.pan {
            let (dx, dy) = (f64::from(at.0 - p.from.0), f64::from(at.1 - p.from.1));
            if (dx * dx + dy * dy).sqrt() < PAN_AFTER && !p.moved {
                return None;
            }
            p.moved = true;
            Some(Motion::Pan(Camera { x: p.camera.x - dx, y: p.camera.y - dy, zoom: p.camera.zoom }))
        } else {
            None
        }
    }

    /// The button was released anywhere: panning and carrying end.
    pub fn release(&mut self) {
        self.pan = None;
        if let Some(c) = self.carry.take()
            && c.moved
        {
            self.suppress_click = Some(c.key);
        }
    }

    /// A click on a companion arrived. True when it opens the chat: not the click that set the
    /// companion down after a carry.
    pub fn click_opens(&mut self, key: &str) -> bool {
        self.suppress_click.take().as_deref() != Some(key)
    }

    /// The companion the pointer is over.
    pub fn hovered(&self) -> Option<&str> {
        self.hover.as_deref()
    }

    /// The companion under the pointer's button, carried or not yet.
    pub fn pressed(&self) -> Option<&str> {
        self.carry.as_ref().map(|c| c.key.as_str())
    }

    /// Whether this companion is being carried (lifted off the ground).
    pub fn carrying(&self, key: &str) -> bool {
        self.carry.as_ref().is_some_and(|c| c.key == key && c.moved)
    }

    /// A pan or a press on a companion is under way: moves and the release are followed
    /// window-wide, over whatever the pointer crosses.
    pub fn active(&self) -> bool {
        self.pan.is_some() || self.carry.is_some() || self.marquee.is_some()
    }

    /// The pressed companion's clearing moved under it by this much.
    pub fn clearing_moved(&mut self, key: &str, dx: f64, dy: f64) {
        if let Some(c) = &mut self.carry
            && c.key == key
        {
            c.walker_at.x += dx;
            c.walker_at.y += dy;
        }
    }

    pub fn spotlight(&mut self, key: String, now: Instant) {
        self.spotlight = Some((key, now));
    }

    /// Drop a spotlight that has run out. True when one was dropped.
    pub fn expire_spotlight(&mut self, now: Instant) -> bool {
        let over = self.spotlight.as_ref().is_some_and(|(_, at)| now.duration_since(*at) >= SPOTLIGHT);
        if over {
            self.spotlight = None;
        }
        over
    }

    /// Hovered, pressed, or just jumped to: outlined, and its lineage links drawn bold.
    /// The clock is read only where a spotlight is what decides.
    pub fn selected(&self, key: &str, now: impl FnOnce() -> Instant) -> bool {
        self.hover.as_deref() == Some(key)
            || self.pressed() == Some(key)
            || self.spotlight.as_ref().is_some_and(|(k, at)| k == key && now().duration_since(*at) < SPOTLIGHT)
    }

    pub fn menu_target(&self) -> Option<&str> {
        self.menu_target.as_deref()
    }

    /// True when the menu's target changed.
    pub fn set_menu_target(&mut self, key: Option<String>) -> bool {
        let changed = self.menu_target != key;
        self.menu_target = key;
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAMERA: Camera = Camera { x: 100., y: 50., zoom: 0.5 };

    #[test]
    fn a_press_on_the_ground_pans_after_three_pixels() {
        let mut g = Gestures::default();
        g.press_ground((200., 200.), CAMERA);
        assert!(g.active());
        assert_eq!(g.moved((202., 201.), 0.5, 1.), None, "within the threshold");
        assert_eq!(g.moved((210., 190.), 0.5, 1.), Some(Motion::Pan(Camera { x: 90., y: 60., zoom: 0.5 })));
        // Once panning, coming back within the threshold still pans.
        assert_eq!(g.moved((201., 200.), 0.5, 1.), Some(Motion::Pan(Camera { x: 99., y: 50., zoom: 0.5 })));
        g.release();
        assert!(!g.active());
        assert_eq!(g.moved((300., 300.), 0.5, 1.), None);
    }

    #[test]
    fn shift_and_a_drag_draws_a_box_instead_of_panning() {
        let mut g = Gestures::default();
        g.press_marquee((100., 100.));
        assert!(g.active(), "followed window-wide like a pan");
        assert_eq!(g.moved((180., 150.), 0.5, 1.), Some(Motion::Marquee), "no pan");
        assert_eq!(g.marquee(), Some(((100., 100.), (180., 150.))));
        g.release();
        assert_eq!(g.take_marquee(), Some(((100., 100.), (180., 150.))), "the box is there to be taken at the release");
        assert!(!g.active() && g.marquee().is_none());
        // A carry under way is not turned into a box.
        g.press_companion("mina", (10., 10.), Pt { x: 0., y: 0. });
        g.press_marquee((10., 10.));
        assert!(g.marquee().is_none());
    }

    #[test]
    fn a_press_on_a_companion_carries_it_after_four_pixels_on_screen() {
        let mut g = Gestures::default();
        g.press_companion("mina", (100., 100.), Pt { x: 30., y: 40. });
        // Should the field's own press handler see the same press, it must not start a pan.
        g.press_ground((100., 100.), CAMERA);
        assert_eq!(g.pressed(), Some("mina"));
        assert!(!g.carrying("mina"));
        assert_eq!(g.moved((103., 100.), 0.5, 1.), None);
        // 6 px on screen at zoom 0.5 is 12 in the clearing.
        assert_eq!(g.moved((106., 100.), 0.5, 1.), Some(Motion::Carry { key: "mina".into(), to: Pt { x: 42., y: 40. } }));
        assert!(g.carrying("mina"));
        assert!(!g.carrying("yuki"));
    }

    /// The islands are drawn flattened: a move down the screen is a longer way across the clearing.
    #[test]
    fn a_carry_down_the_screen_covers_more_ground_on_a_flattened_island() {
        let mut g = Gestures::default();
        g.press_companion("mina", (100., 100.), Pt { x: 0., y: 0. });
        assert_eq!(g.moved((100., 110.), 1., 0.5), Some(Motion::Carry { key: "mina".into(), to: Pt { x: 0., y: 20. } }));
    }

    #[test]
    fn setting_a_companion_down_does_not_open_its_chat() {
        let mut g = Gestures::default();
        g.press_companion("mina", (100., 100.), Pt::default());
        g.moved((120., 100.), 1., 1.);
        g.release();
        assert!(!g.click_opens("mina"), "the click that ends the carry");
        assert!(g.click_opens("mina"), "the next click");
    }

    #[test]
    fn a_press_and_release_in_place_opens_the_chat() {
        let mut g = Gestures::default();
        g.press_companion("mina", (100., 100.), Pt::default());
        g.moved((101., 101.), 1., 1.);
        g.release();
        assert!(g.click_opens("mina"));
    }

    /// A carry that ended over another companion: that one's click is not the suppressed one, and
    /// a later press clears what an unanswered carry left behind.
    #[test]
    fn a_carry_suppresses_only_its_own_companions_click() {
        let mut g = Gestures::default();
        g.press_companion("mina", (100., 100.), Pt::default());
        g.moved((150., 100.), 1., 1.);
        g.release();
        assert!(g.click_opens("yuki"));
        g.press_companion("mina", (100., 100.), Pt::default());
        g.moved((150., 100.), 1., 1.);
        g.release();
        g.press_companion("mina", (150., 100.), Pt::default());
        g.release();
        assert!(g.click_opens("mina"), "a fresh press forgot the old carry");
    }

    #[test]
    fn the_other_button_ends_a_press_without_a_carry() {
        let mut g = Gestures::default();
        g.press_companion("mina", (100., 100.), Pt::default());
        g.drop_carry();
        assert_eq!(g.pressed(), None);
        assert_eq!(g.moved((200., 200.), 1., 1.), None);
    }

    #[test]
    fn a_clearing_that_moves_takes_the_pressed_companion_with_it() {
        let mut g = Gestures::default();
        g.press_companion("mina", (100., 100.), Pt { x: 10., y: 10. });
        g.clearing_moved("yuki", 50., 50.);
        g.clearing_moved("mina", 5., -5.);
        assert_eq!(g.moved((110., 100.), 1., 1.), Some(Motion::Carry { key: "mina".into(), to: Pt { x: 25., y: 5. } }));
    }

    #[test]
    fn hovered_pressed_and_spotlit_companions_are_selected() {
        let mut g = Gestures::default();
        let t0 = Instant::now();
        assert!(!g.selected("mina", || t0));
        g.hover("mina", true);
        assert!(g.selected("mina", || t0));
        // The leave of a companion that is no longer the hovered one changes nothing.
        g.hover("yuki", true);
        g.hover("mina", false);
        assert!(g.selected("yuki", || t0) && !g.selected("mina", || t0));
        g.hover("yuki", false);
        g.press_companion("mina", (0., 0.), Pt::default());
        assert!(g.selected("mina", || t0));
        g.release();
        assert!(!g.selected("mina", || t0));
    }

    #[test]
    fn a_spotlight_lasts_four_seconds() {
        let mut g = Gestures::default();
        let t0 = Instant::now();
        g.spotlight("mina".into(), t0);
        assert!(g.selected("mina", || t0 + Duration::from_millis(3_999)));
        assert!(!g.expire_spotlight(t0 + Duration::from_millis(3_999)));
        assert!(!g.selected("mina", || t0 + SPOTLIGHT));
        assert!(g.expire_spotlight(t0 + SPOTLIGHT));
        assert!(!g.expire_spotlight(t0 + SPOTLIGHT), "already dropped");
    }

    #[test]
    fn the_menus_target_reports_only_changes() {
        let mut g = Gestures::default();
        assert!(g.set_menu_target(Some("mina".into())));
        assert!(!g.set_menu_target(Some("mina".into())));
        assert_eq!(g.menu_target(), Some("mina"));
        assert!(g.set_menu_target(None));
    }

    #[test]
    fn the_pointer_hovers_the_companion_it_is_over_in_whichever_clearing() {
        let mut g = Gestures::default();
        let t0 = Instant::now();
        let (here, there) = (["mina", "yuki"], ["boggi"]);
        let (p, q) = ((10., 10.), (300., 40.));
        assert!(g.hover_among(here.into_iter(), Some("mina"), p, 0));
        assert!(!g.hover_among(here.into_iter(), Some("mina"), p, 0), "still the same");
        // Another clearing with nothing under the pointer does not take the hover away.
        assert!(!g.hover_among(there.into_iter(), None, p, 1));
        assert!(g.selected("mina", || t0));
        assert!(g.hover_among(there.into_iter(), Some("boggi"), q, 1));
        assert!(!g.hover_among(here.into_iter(), None, q, 0), "mina is no longer the hovered one");
        assert!(g.hover_among(there.into_iter(), None, (500., 500.), 1));
        assert!(!g.selected("boggi", || t0));
    }

    /// The companion on top leaves: nothing of its clearing reports any more, and the one under
    /// the still pointer has to be believed again.
    #[test]
    fn a_companion_that_is_gone_gives_up_the_hover_and_its_claim() {
        let mut g = Gestures::default();
        let p = (10., 10.);
        assert!(!g.drawn(2, false), "nothing was hovered");
        assert!(g.hover_among(["boggi"].into_iter(), Some("boggi"), p, 1));
        assert!(!g.hover_among(["mina"].into_iter(), Some("mina"), p, 0));
        assert!(!g.drawn(2, true));
        assert!(g.drawn(1, false), "boggi was not drawn");
        assert_eq!(g.hovered(), None);
        assert!(g.hover_among(["mina"].into_iter(), Some("mina"), p, 0));
        // The order changed while mina stayed: an old claim is for another order.
        assert!(g.hover_among(["boggi"].into_iter(), Some("boggi"), p, 1));
        assert!(!g.drawn(3, true));
        assert!(g.hover_among(["mina"].into_iter(), Some("mina"), p, 2));
    }

    /// Two clearings overlap under a still pointer: both say they are under it, in whichever
    /// order, and the one drawn on top keeps the hover.
    #[test]
    fn where_clearings_overlap_the_one_on_top_is_hovered() {
        let mut g = Gestures::default();
        let t0 = Instant::now();
        let p = (10., 10.);
        // Events reach the top clearing first, the one under it after.
        assert!(g.hover_among(["boggi"].into_iter(), Some("boggi"), p, 1));
        assert!(!g.hover_among(["mina"].into_iter(), Some("mina"), p, 0));
        assert!(g.selected("boggi", || t0));
        // A drawing reports the other way round: the lower clearing first.
        assert!(!g.hover_among(["mina"].into_iter(), Some("mina"), p, 0));
        assert!(!g.hover_among(["boggi"].into_iter(), Some("boggi"), p, 1));
        assert!(g.selected("boggi", || t0));
        // The pointer moves to where only the lower clearing is.
        assert!(g.hover_among(["mina"].into_iter(), Some("mina"), (40., 10.), 0));
    }

    #[test]
    fn a_click_is_a_press_and_a_release_on_the_same_companion() {
        let mut g = Gestures::default();
        g.press_companion("mina", (0., 0.), Pt::default());
        // The clearing that does not hold her leaves the click to the one that does.
        assert_eq!(g.pressed_for_click(["boggi"].into_iter()), None);
        assert_eq!(g.pressed_for_click(["mina", "yuki"].into_iter()), Some("mina".to_string()));
        assert_eq!(g.pressed_for_click(["mina", "yuki"].into_iter()), None, "one release, one click");
        // A press on the ground forgets a press that never saw its release.
        g.press_companion("mina", (0., 0.), Pt::default());
        g.press_ground((5., 5.), CAMERA);
        assert_eq!(g.pressed_for_click(["mina"].into_iter()), None);
        // A companion without a walker cannot be carried but can be clicked.
        g.release();
        g.press_nothing("yuki");
        assert_eq!(g.pressed(), None);
        assert_eq!(g.pressed_for_click(["yuki"].into_iter()), Some("yuki".to_string()));
    }
}
