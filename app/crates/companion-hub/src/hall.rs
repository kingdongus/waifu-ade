//! Hall presentation rules. The existing leaderboard remains authoritative;
//! filters operate on source sums/counts, never averages of averages.
use crate::panels::{Completion, Row, leaderboard};
use std::collections::BTreeSet;

pub const PAGE_SIZE: usize = 30;
pub const METRICS: &str = "Completed quests rank first, then higher average impact, lower average effort, and name. Estimates use a 1–5 scale; unknown values are excluded from averages. Direct waifu turns do not count. Dismissed completed quests retain their credit.";

pub fn ranked(groups: &[Completion], project: Option<&str>) -> Vec<Row> {
    leaderboard(&groups.iter().filter(|g| project.is_none_or(|p| g.project == p)).cloned().collect::<Vec<_>>())
}
pub fn projects(groups: &[Completion]) -> Vec<String> {
    groups.iter().map(|g| g.project.clone()).collect::<BTreeSet<_>>().into_iter().collect()
}
pub fn selection(rows: &[Row], previous: Option<&str>) -> Option<String> {
    previous.and_then(|id| rows.iter().find(|r| r.character == id)).or_else(|| rows.first()).map(|r| r.character.clone())
}
pub fn layout(width: f32) -> (bool, bool) {
    (width >= 850., width >= 1020.) // podium, persistent detail pane
}
pub fn podium_slot(index: usize, count: usize) -> usize {
    if count == 3 { [1, 0, 2][index] } else { index }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn group(character: &str, project: &str, count: u64, effort: [f64; 2], impact: [f64; 2]) -> Completion {
        Completion { character: character.into(), project: project.into(), count, effort, impact }
    }
    #[test]
    fn ranks_are_authoritative_and_filtered_from_source_totals() {
        let groups = vec![
            group("mina", "a", 1, [2., 1.], [5., 1.]),
            group("mina", "b", 4, [12., 4.], [8., 4.]),
            group("soleil", "a", 2, [2., 2.], [6., 2.]),
            group("miso", "a", 1, [0., 0.], [0., 0.]),
        ];
        assert_eq!(ranked(&groups, None), leaderboard(&groups));
        let all = ranked(&groups, None);
        assert_eq!(all[0].character, "mina");
        assert_eq!(all[0].impact, Some(2.6));
        let filtered = ranked(&groups, Some("a"));
        assert_eq!(filtered[0].character, "soleil");
        assert_eq!(filtered[1].impact, Some(5.));
        assert_eq!(filtered[2].impact, None);
        assert!(ranked(&groups, Some("missing")).is_empty());
        assert_eq!(projects(&groups), vec!["a", "b"]);
    }
    #[test]
    fn ties_and_live_updates_keep_identity_and_do_not_steal_selection() {
        let mut groups = vec![group("soleil", "a", 2, [3., 1.], [4., 1.]), group("mina", "a", 2, [3., 1.], [4., 1.])];
        let rows = ranked(&groups, None);
        assert_eq!(rows[0].character, "mina");
        assert_eq!(selection(&rows, Some("soleil")).as_deref(), Some("soleil"));
        groups[0].count += 1;
        let rows = ranked(&groups, None);
        assert_eq!(rows[0].character, "soleil");
        assert_eq!(selection(&rows, Some("mina")).as_deref(), Some("mina"));
        assert_eq!(selection(&rows, Some("gone")).as_deref(), Some("soleil"));
        assert_eq!(selection(&[], Some("mina")), None);
    }
    #[test]
    fn responsive_podium_and_large_rosters_preserve_rank_order() {
        assert_eq!(layout(550.), (false, false));
        assert_eq!(layout(720.), (false, false));
        assert_eq!(layout(1250.), (true, true));
        for count in [0, 1, 2, 3, 10, 101] {
            let groups: Vec<_> = (0..count).map(|i| group(&format!("legend-{i:03}"), "p", 1, [0., 0.], [0., 0.])).collect();
            let rows = ranked(&groups, None);
            assert_eq!(rows.len(), count);
            assert_eq!(rows.chunks(PAGE_SIZE).flatten().count(), count);
            assert_eq!(
                (0..count.min(3)).map(|i| podium_slot(i, count.min(3))).collect::<Vec<_>>(),
                match count.min(3) {
                    3 => vec![1, 0, 2],
                    n => (0..n).collect(),
                }
            );
        }
    }
}
