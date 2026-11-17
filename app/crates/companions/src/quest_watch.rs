//! What the quests' last reading means for the Hub: who is on a quest (a badge over the head), and
//! which quests were completed since the reading before (their companion delivers coins and skulls).
use crate::panels::estimate_level;
use companion_state::observe::ObservedQuest;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// A completion on its way to the Hall of Legends: the quest, the session that finished it, and one
/// coin per level of payoff and one skull per level of effort.
pub(crate) type Reward = (String, String, u8, u8);

#[derive(Default)]
pub(crate) struct QuestWatch {
    /// The quests as last read from the snapshot, the board and the field.
    quests: Rc<Vec<ObservedQuest>>,
    /// Each quest's state as last seen (none before the first reading: what is done then is not news).
    states: Option<HashMap<String, String>>,
    /// Sessions on a quest that is starting or active.
    questing: HashSet<String>,
    efforts: HashMap<String, u8>,
    /// Completions not yet handed to the Hub.
    rewards: Vec<Reward>,
}

impl QuestWatch {
    pub fn quests(&self) -> Rc<Vec<ObservedQuest>> {
        self.quests.clone()
    }

    pub fn questing(&self) -> &HashSet<String> {
        &self.questing
    }

    pub fn efforts(&self) -> &HashMap<String, u8> {
        &self.efforts
    }

    /// Take in a new reading of the quests.
    pub fn read(&mut self, quests: Vec<ObservedQuest>) {
        let level = |e: &Option<_>| estimate_level(e.as_ref()).unwrap_or(0);
        let mut questing = HashSet::new();
        let mut efforts = HashMap::new();
        let mut states = HashMap::new();
        for q in &quests {
            states.insert(q.id.clone(), q.state.clone());
            let Some(key) = q.attempt.as_ref().and_then(|a| a.terminal.as_ref().map(|t| format!("{t}:{}", a.spawn))) else { continue };
            if matches!(q.state.as_str(), "starting" | "active") {
                questing.insert(key.clone());
                if let Some(effort) = estimate_level(q.effort.as_ref()) {
                    efforts.insert(key.clone(), effort);
                }
            }
            let was = self.states.as_ref().and_then(|s| s.get(&q.id));
            if q.state == "completed" && was.is_some_and(|s| s != "completed") {
                self.rewards.push((q.id.clone(), key, level(&q.impact), level(&q.effort)));
            }
        }
        self.quests = Rc::new(quests);
        self.states = Some(states);
        self.questing = questing;
        self.efforts = efforts;
    }

    /// The completions since they were last taken.
    pub fn take_rewards(&mut self) -> Vec<Reward> {
        std::mem::take(&mut self.rewards)
    }

    /// The self-test's reward: a completion by `session` with three coins and two skulls.
    pub fn demo(&mut self, session: String) {
        self.rewards.push(("selftest-reward".into(), session.clone(), 3, 2));
        self.questing.insert(session);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use companion_state::types::{Attempt, Estimate};

    fn attempt(terminal: &str, spawn: &str) -> Attempt {
        serde_json::from_value(serde_json::json!({
            "id": "a1", "spawn": spawn, "character": "mina", "worktree": "/p/w", "name": "quest", "ts": 1, "terminal": terminal
        }))
        .unwrap()
    }

    fn quest(id: &str, state: &str, session: Option<(&str, &str)>) -> ObservedQuest {
        ObservedQuest {
            id: id.into(),
            state: state.into(),
            impact: Some(Estimate::Level(4)),
            effort: Some(Estimate::Level(2)),
            attempt: session.map(|(terminal, spawn)| attempt(terminal, spawn)),
            ..Default::default()
        }
    }

    #[test]
    fn effort_tracks_only_the_current_active_quest_session() {
        let mut watch = QuestWatch::default();
        let mut q = quest("a", "starting", Some(("t1", "s1")));
        q.effort = Some(Estimate::Level(5));
        watch.read(vec![q.clone()]);
        assert_eq!(watch.efforts().get("t1:s1"), Some(&5));
        assert!(!watch.efforts().contains_key("t1:s2"));
        q.state = "active".into();
        q.effort = None;
        watch.read(vec![q.clone()]);
        assert!(watch.efforts().is_empty());
        assert!(watch.questing().contains("t1:s1"));
        q.effort = Some(Estimate::Level(3));
        watch.read(vec![q.clone()]);
        assert_eq!(watch.efforts().get("t1:s1"), Some(&3));
        q.state = "completed".into();
        watch.read(vec![q]);
        assert!(watch.efforts().is_empty());
        assert!(watch.questing().is_empty());
    }

    #[test]
    fn what_is_done_at_the_first_reading_is_not_news() {
        let mut watch = QuestWatch::default();
        watch.read(vec![quest("a", "completed", Some(("t1", "s1")))]);
        assert!(watch.take_rewards().is_empty());
        assert_eq!(watch.quests().len(), 1);
    }

    #[test]
    fn a_quest_that_turns_completed_is_rewarded_once() {
        let mut watch = QuestWatch::default();
        watch.read(vec![quest("a", "active", Some(("t1", "s1")))]);
        assert!(watch.questing().contains("t1:s1"));
        assert!(watch.take_rewards().is_empty());
        watch.read(vec![quest("a", "completed", Some(("t1", "s1")))]);
        assert!(watch.questing().is_empty());
        assert_eq!(watch.take_rewards(), [("a".to_string(), "t1:s1".to_string(), 4, 2)]);
        watch.read(vec![quest("a", "completed", Some(("t1", "s1")))]);
        assert!(watch.take_rewards().is_empty(), "the same completion read again");
    }

    #[test]
    fn rewards_wait_until_they_are_taken() {
        let mut watch = QuestWatch::default();
        watch.read(vec![quest("a", "active", Some(("t1", "s1"))), quest("b", "starting", Some(("t2", "s2")))]);
        assert_eq!(watch.questing().len(), 2);
        watch.read(vec![quest("a", "completed", Some(("t1", "s1"))), quest("b", "active", Some(("t2", "s2")))]);
        watch.read(vec![quest("a", "completed", Some(("t1", "s1"))), quest("b", "completed", Some(("t2", "s2")))]);
        assert_eq!(watch.take_rewards().len(), 2);
        assert!(watch.take_rewards().is_empty());
    }

    #[test]
    fn a_quest_nobody_took_and_a_new_quest_bring_nothing() {
        let mut watch = QuestWatch::default();
        watch.read(vec![quest("a", "open", None)]);
        // Completed without a session: no companion to deliver. New and already completed: not seen before.
        watch.read(vec![quest("a", "completed", None), quest("new", "completed", Some(("t1", "s1")))]);
        assert!(watch.take_rewards().is_empty());
        assert!(watch.questing().is_empty());
    }

    #[test]
    fn a_quest_without_estimates_brings_no_coins_or_skulls() {
        let mut watch = QuestWatch::default();
        let bare = |state: &str| ObservedQuest { impact: None, effort: None, ..quest("a", state, Some(("t1", "s1"))) };
        watch.read(vec![bare("active")]);
        watch.read(vec![bare("completed")]);
        assert_eq!(watch.take_rewards(), [("a".to_string(), "t1:s1".to_string(), 0, 0)]);
    }
}
