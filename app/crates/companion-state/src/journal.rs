//! Quest Journal V2's read-only projection. Filters never change board data.
use crate::{observe::ObservedQuest, types::Estimate};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Active,
    /// The part of Active that someone is working on: a quest that is starting or running.
    InProgress,
    Completed,
    Failed,
}
impl Tab {
    pub const ALL: [Self; 4] = [Self::Active, Self::InProgress, Self::Completed, Self::Failed];
    pub fn label(self) -> &'static str {
        match self {
            Self::Active => "Active",
            Self::InProgress => "In progress",
            Self::Completed => "Completed",
            Self::Failed => "Failed",
        }
    }
    pub fn contains(self, state: &str) -> bool {
        match self {
            Self::InProgress => matches!(state, "starting" | "active" | "working"),
            Self::Completed => state == "completed",
            Self::Failed => state == "failed",
            // Future/unknown states stay visible rather than silently disappearing.
            Self::Active => !matches!(state, "completed" | "failed"),
        }
    }
    pub fn initial(quests: &[ObservedQuest]) -> Self {
        Self::ALL.into_iter().find(|t| quests.iter().any(|q| t.contains(&q.state))).unwrap_or_default()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Scope {
    #[default]
    All,
    Project(String),
    Workspace {
        project: String,
        path: String,
    },
}
impl Scope {
    pub fn contains(&self, q: &ObservedQuest) -> bool {
        match self {
            Self::All => true,
            Self::Project(p) => q.project == *p,
            Self::Workspace { project, path } => q.project == *project && q.attempt.as_ref().is_some_and(|a| a.worktree == *path),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Updated,
    Created,
    Impact,
}
impl Sort {
    pub const ALL: [Self; 3] = [Self::Updated, Self::Created, Self::Impact];
    pub fn label(self) -> &'static str {
        match self {
            Self::Updated => "Last updated",
            Self::Created => "Newest posted",
            Self::Impact => "Highest impact",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Filter {
    pub tab: Tab,
    pub scope: Scope,
    pub sort: Sort,
    pub query: String,
}

pub fn estimate(v: Option<&Estimate>) -> Option<u8> {
    match v {
        Some(Estimate::Level(n)) if (1..=5).contains(n) => Some(*n),
        _ => None,
    }
}

impl Filter {
    pub fn indices(&self, quests: &[ObservedQuest]) -> Vec<usize> {
        let words: Vec<String> = self.query.split_whitespace().map(str::to_lowercase).collect();
        let mut indices: Vec<usize> = quests
            .iter()
            .enumerate()
            .filter_map(|(i, q)| {
                if !self.tab.contains(&q.state) || !self.scope.contains(q) {
                    return None;
                }
                if !words.is_empty() {
                    let haystack = format!("{} {} {}", q.title, q.summary, q.details).to_lowercase();
                    if !words.iter().all(|w| haystack.contains(w)) {
                        return None;
                    }
                }
                Some(i)
            })
            .collect();
        indices.sort_by(|&a, &b| {
            let (a, b) = (&quests[a], &quests[b]);
            match self.sort {
                Sort::Updated => b.updated.max(b.ts).cmp(&a.updated.max(a.ts)),
                Sort::Created => b.ts.cmp(&a.ts),
                Sort::Impact => estimate(b.impact.as_ref()).cmp(&estimate(a.impact.as_ref())),
            }
            .then_with(|| a.id.cmp(&b.id))
        });
        indices
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn quest(id: &str, state: &str) -> ObservedQuest {
        ObservedQuest { id: id.into(), state: state.into(), ..Default::default() }
    }
    #[test]
    fn default_tab_follows_real_work_and_preserves_domain_states() {
        let mut qs = vec![quest("c", "completed"), quest("f", "failed")];
        assert_eq!(Tab::initial(&qs), Tab::Completed);
        for state in ["open", "starting", "active", "future-state"] {
            qs.push(quest(state, state));
            assert_eq!(Tab::initial(&qs), Tab::Active);
        }
        assert_eq!(Filter::default().indices(&qs).len(), 4);
        assert_eq!(Tab::initial(&[quest("f", "failed")]), Tab::Failed);
        assert_eq!(Tab::initial(&[]), Tab::Active);
        // In progress is the running part of Active: open quests are not in it, running ones are in both.
        for (state, running) in [("open", false), ("starting", true), ("active", true), ("completed", false), ("failed", false)] {
            assert_eq!(Tab::InProgress.contains(state), running, "{state}");
            assert!(!running || Tab::Active.contains(state));
        }
        assert_eq!(Tab::initial(&[quest("r", "active")]), Tab::Active, "the Journal still opens on Active");
    }
    #[test]
    fn search_includes_details_and_combines_with_scope_and_state() {
        let mut a = quest("a", "open");
        a.project = "/one/app".into();
        a.title = "Fix rendering".into();
        a.details = "CRYSTAL tiles".into();
        let mut b = a.clone();
        b.id = "b".into();
        b.project = "/two/app".into();
        let mut c = a.clone();
        c.id = "c".into();
        c.state = "completed".into();
        let f = Filter { scope: Scope::Project(a.project.clone()), query: "crystal FIX".into(), ..Default::default() };
        assert_eq!(f.indices(&[a, b, c]), vec![0]);
    }
    #[test]
    fn sorts_stably_with_missing_and_invalid_estimates_last() {
        let mut a = quest("a", "open");
        a.ts = 30;
        a.impact = Some(Estimate::Level(2));
        let mut b = quest("b", "open");
        b.ts = 20;
        b.updated = 40;
        b.impact = Some(Estimate::Level(5));
        let mut c = quest("c", "open");
        c.ts = 10;
        c.impact = Some(Estimate::Level(9));
        let qs = vec![a, b, c];
        assert_eq!(Filter::default().indices(&qs), vec![1, 0, 2]);
        assert_eq!(Filter { sort: Sort::Created, ..Default::default() }.indices(&qs), vec![0, 1, 2]);
        assert_eq!(Filter { sort: Sort::Impact, ..Default::default() }.indices(&qs), vec![1, 0, 2]);
        assert!(!Scope::Workspace { project: "/one/app".into(), path: "/worktree".into() }.contains(&qs[0]));
    }
    #[test]
    fn workspace_filter_uses_identity_and_survives_display_renames() {
        let q: ObservedQuest = serde_json::from_value(serde_json::json!({
            "project":"/one/app", "attempt":{"id":"a", "spawn":"s", "character":"mina", "worktree":"/worktree", "name":"A new name", "ts":1}
        }))
        .unwrap();
        assert!(Scope::Workspace { project: "/one/app".into(), path: "/worktree".into() }.contains(&q));
        assert!(!Scope::Workspace { project: "/two/app".into(), path: "/worktree".into() }.contains(&q));
    }
}
