//! Who is waiting for the user, and the order ⌘J visits them in: whoever has waited longest first.

/// A waifu waiting for the user: its terminal, and since when (ms) it has waited.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Waiting {
    pub terminal: String,
    pub since: u64,
}

/// Longest waiting first; at the same time, by terminal, so the order holds from one press to the next.
pub fn order(mut waiting: Vec<Waiting>) -> Vec<Waiting> {
    waiting.sort_by(|a, b| a.since.cmp(&b.since).then_with(|| a.terminal.cmp(&b.terminal)));
    waiting
}

/// The waifu ⌘J goes to: the first one after `last` (where it went before) in the order, so pressing it
/// again goes on through the list and round. Opening a chat with an unread reply reads it and that waifu
/// leaves the list; the next press still goes on from where that waifu stood in it, so one left waiting
/// (one that asks, skipped for now) does not come back on every other press. With no `last`, the longest wait.
pub fn next<'a>(ordered: &'a [Waiting], last: Option<&Waiting>) -> Option<&'a Waiting> {
    let key = |w: &Waiting| (w.since, w.terminal.clone());
    let after = last.and_then(|l| ordered.iter().position(|w| w.terminal != l.terminal && key(w) > key(l)));
    after.and_then(|i| ordered.get(i)).or_else(|| ordered.first())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(terminal: &str, since: u64) -> Waiting {
        Waiting { terminal: terminal.into(), since }
    }

    #[test]
    fn the_longest_wait_comes_first() {
        let o = order(vec![w("t3", 300), w("t1", 100), w("t2", 100)]);
        assert_eq!(o.iter().map(|w| w.terminal.as_str()).collect::<Vec<_>>(), ["t1", "t2", "t3"]);
    }

    fn go(ordered: &[Waiting], last: Option<&Waiting>) -> Option<String> {
        next(ordered, last).map(|w| w.terminal.clone())
    }

    #[test]
    fn pressing_again_goes_on_and_round() {
        let o = order(vec![w("t1", 1), w("t2", 2), w("t3", 3)]);
        assert_eq!(go(&o, None).as_deref(), Some("t1"));
        assert_eq!(go(&o, Some(&w("t1", 1))).as_deref(), Some("t2"));
        assert_eq!(go(&o, Some(&w("t3", 3))).as_deref(), Some("t1"));
        // Nobody waits.
        assert_eq!(go(&[], Some(&w("t1", 1))), None);
        // Only that one waits, still: back to it.
        assert_eq!(go(&order(vec![w("t1", 1)]), Some(&w("t1", 1))).as_deref(), Some("t1"));
    }

    #[test]
    fn a_waifu_left_waiting_does_not_come_back_on_every_other_press() {
        // A asks and has waited longest; B and C have unread replies.
        let all = order(vec![w("A", 1), w("B", 2), w("C", 3)]);
        assert_eq!(go(&all, Some(&w("A", 1))).as_deref(), Some("B"));
        // B's reply is read: B leaves the list. The next press goes on to C, not back to A.
        let without_b = order(vec![w("A", 1), w("C", 3)]);
        assert_eq!(go(&without_b, Some(&w("B", 2))).as_deref(), Some("C"));
        // C read as well: round again to A.
        assert_eq!(go(&order(vec![w("A", 1)]), Some(&w("C", 3))).as_deref(), Some("A"));
    }
}
