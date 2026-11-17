//! The pace of a background read that is asked for far more often than it should run: the board
//! file, the observer helper. One run at a time, a few seconds apart, slower while nothing happens.
use std::time::{Duration, Instant};

/// The shortest time between two runs nobody forced.
const BRISK: Duration = Duration::from_secs(5);
/// The time between two runs while nothing is happening.
const IDLE: Duration = Duration::from_secs(20);

pub(crate) struct Poll {
    /// A forced run asked for while one is under way follows it (an action's re-read must not be
    /// lost to a poll already running); otherwise the run under way serves it.
    queues: bool,
    /// When the last run started.
    at: Option<Instant>,
    running: bool,
    /// A forced run was asked for while one was under way: run again when it answers.
    again: bool,
}

impl Poll {
    /// A poll for which a run under way serves a forced one asked for meanwhile.
    pub fn dropping() -> Self {
        Self { queues: false, at: None, running: false, again: false }
    }

    /// A poll that runs again after a run during which a forced one was asked for.
    pub fn queueing() -> Self {
        Self { queues: true, ..Self::dropping() }
    }

    pub fn running(&self) -> bool {
        self.running
    }

    /// Whether to start a run now; it is then under way until `finished`. A forced run starts
    /// unless one is under way, and then follows it if the poll queues. An unforced one waits five seconds after the last, and twenty
    /// unless `lively` says something is happening.
    pub fn start(&mut self, now: Instant, force: bool, lively: impl FnOnce() -> bool) -> bool {
        if self.running {
            self.again |= force && self.queues;
            return false;
        }
        if !force {
            let since = self.at.map(|at| now.duration_since(at));
            if since.is_some_and(|d| d < BRISK) || (since.is_some_and(|d| d < IDLE) && !lively()) {
                return false;
            }
        }
        self.at = Some(now);
        self.running = true;
        true
    }

    /// The run answered. True when a forced run was asked for meanwhile and the poll queues:
    /// start one now.
    pub fn finished(&mut self) -> bool {
        self.running = false;
        std::mem::take(&mut self.again)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(t0: Instant, secs: u64) -> Instant {
        t0 + Duration::from_secs(secs)
    }

    #[test]
    fn the_first_run_starts_at_once_and_only_one_runs() {
        let t0 = Instant::now();
        let mut p = Poll::queueing();
        assert!(p.start(t0, false, || false));
        assert!(p.running());
        assert!(!p.start(at(t0, 60), false, || true));
        assert!(!p.start(at(t0, 60), true, || true), "not even a forced one");
        assert!(p.finished(), "the forced one follows");
        // A poll that does not queue: the run under way served the forced one.
        let mut p = Poll::dropping();
        assert!(p.start(t0, false, || false));
        assert!(!p.start(at(t0, 1), true, || true));
        assert!(!p.finished());
        assert!(!p.running());
        assert!(!p.running());
    }

    #[test]
    fn unforced_runs_are_five_seconds_apart_while_something_happens() {
        let t0 = Instant::now();
        let mut p = Poll::queueing();
        p.start(t0, false, || true);
        p.finished();
        assert!(!p.start(at(t0, 4), false, || true));
        assert!(p.start(at(t0, 5), false, || true));
    }

    #[test]
    fn unforced_runs_are_twenty_seconds_apart_while_nothing_happens() {
        let t0 = Instant::now();
        let mut p = Poll::queueing();
        p.start(t0, false, || false);
        p.finished();
        assert!(!p.start(at(t0, 19), false, || false));
        assert!(p.start(at(t0, 20), false, || false));
    }

    /// Whether something is happening is asked only where it decides.
    #[test]
    fn liveliness_is_not_asked_within_five_seconds_or_after_twenty() {
        let t0 = Instant::now();
        let mut p = Poll::queueing();
        p.start(t0, false, || unreachable!("the first run"));
        p.finished();
        assert!(!p.start(at(t0, 2), false, || unreachable!("too soon either way")));
        assert!(p.start(at(t0, 30), false, || unreachable!("due either way")));
    }

    #[test]
    fn a_forced_run_ignores_the_pace() {
        let t0 = Instant::now();
        let mut p = Poll::queueing();
        p.start(t0, false, || false);
        p.finished();
        assert!(p.start(at(t0, 1), true, || unreachable!()));
    }

    #[test]
    fn a_forced_run_asked_for_during_a_run_follows_it() {
        let t0 = Instant::now();
        let mut p = Poll::queueing();
        p.start(t0, false, || false);
        assert!(!p.start(at(t0, 1), false, || true), "an unforced one is dropped");
        assert!(!p.finished());
        p.start(at(t0, 30), false, || false);
        assert!(!p.start(at(t0, 31), true, || true));
        assert!(p.finished(), "run again now");
        assert!(!p.finished(), "asked for once");
    }
}
