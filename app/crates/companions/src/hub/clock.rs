//! When the world steps. The display calls back before each of its frames; the world moves at
//! 60 frames a second at most, on a schedule of its own.
use std::time::{Duration, Instant};

/// The world's frame: 60 a second.
const FRAME: Duration = Duration::from_micros(16_667);
/// A display's call this much ahead of the next frame's time still draws it (half a 120 Hz frame:
/// calls arrive a little early or late).
const EARLY: Duration = Duration::from_micros(4_000);

pub(super) struct Frames {
    /// A next-frame callback is registered and has not arrived.
    pub pending: bool,
    /// When the next step is due.
    due: Instant,
    /// Something noticed while drawing asks for one more drawing with the next step.
    pub redraw_due: bool,
}

impl Frames {
    pub fn new(now: Instant) -> Self {
        Self { pending: false, due: now, redraw_due: false }
    }

    /// The display called back at `now`. True when the world steps in this call. A faster display
    /// (120 Hz) calls twice as often, and a call well ahead of the next step only asks for the
    /// next call. A late call still steps, and does not push the following step back; after a
    /// pause of more than a frame the schedule starts again from now.
    pub fn called(&mut self, now: Instant) -> bool {
        self.pending = false;
        if now + EARLY < self.due {
            return false;
        }
        self.due = if now > self.due + FRAME { now + FRAME } else { self.due + FRAME };
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steps(period_us: u64, jitter_us: &[i64], calls: u64) -> u64 {
        let start = Instant::now();
        let mut frames = Frames::new(start);
        (0..calls)
            .filter(|i| {
                let jitter = jitter_us[*i as usize % jitter_us.len()];
                frames.called(start + Duration::from_micros((i * period_us).saturating_add_signed(jitter)))
            })
            .count() as u64
    }

    #[test]
    fn a_60_hz_display_steps_on_every_call() {
        assert_eq!(steps(16_667, &[0], 600), 600);
        // Calls a little early or late still step every time.
        assert_eq!(steps(16_667, &[0, 1_500, -1_500, 900], 600), 600);
    }

    #[test]
    fn a_120_hz_display_steps_on_every_other_call() {
        assert_eq!(steps(8_333, &[0], 1200), 600);
        let jittered = steps(8_333, &[0, 1_200, -1_200, 700, -300], 1200);
        assert!((599..=601).contains(&jittered), "{jittered}");
    }

    #[test]
    fn a_slower_display_steps_on_every_call() {
        assert_eq!(steps(33_333, &[0], 100), 100);
    }

    /// One call arrives 10 ms late: it steps, and the step after it is not pushed back.
    #[test]
    fn a_late_call_keeps_the_schedule() {
        let start = Instant::now();
        let at = |us: u64| start + Duration::from_micros(us);
        let mut frames = Frames::new(start);
        assert!(frames.called(at(0)));
        assert!(frames.called(at(16_667 + 10_000)));
        assert!(frames.called(at(2 * 16_667)), "the next step is due at its old time");
    }

    /// After a hitch of several frames the missed steps are not made up one call after another.
    #[test]
    fn a_hitch_restarts_the_schedule() {
        let start = Instant::now();
        let at = |us: u64| start + Duration::from_micros(us);
        let mut frames = Frames::new(start);
        assert!(frames.called(at(0)));
        assert!(frames.called(at(200_000)));
        assert!(!frames.called(at(208_333)), "half a frame later is too early");
        assert!(frames.called(at(216_667)));
    }

    #[test]
    fn a_call_clears_the_pending_mark_whether_it_steps_or_not() {
        let start = Instant::now();
        let mut frames = Frames::new(start);
        frames.pending = true;
        assert!(frames.called(start));
        assert!(!frames.pending);
        frames.pending = true;
        assert!(!frames.called(start + Duration::from_micros(1_000)));
        assert!(!frames.pending);
    }
}
