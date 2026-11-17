//! The Hub's panels' pure parts (mod/companion/leaderboard.js, quest-board.js):
//! completions per companion and project, the ranked leaderboard, quest
//! preview lines and state words. Checked against the mod by tests/goldens.rs.

use crate::world::locale_compare;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

/// One quest as the leaderboard and the board view need it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuestLite {
    pub state: String,
    pub project: String,
    /// The character of the current attempt (the last one), when any.
    #[serde(default)]
    pub attempt_character: Option<String>,
    /// 1..=5, or None for "unknown".
    #[serde(default)]
    pub effort: Option<u8>,
    #[serde(default)]
    pub impact: Option<u8>,
}

/// leaderboard.js `completions`: `{ character, project, count, effort: [sum, n], impact: [sum, n] }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Completion {
    pub character: String,
    pub project: String,
    pub count: u64,
    pub effort: [f64; 2],
    pub impact: [f64; 2],
}

/// A valid estimate level (1..=5) as a number; anything else is "unknown".
pub fn estimate(v: Option<u8>) -> Option<f64> {
    v.filter(|n| (1..=5).contains(n)).map(f64::from)
}

/// Completions from the cards: a completed quest counts for the companion who completed it; one without a finisher counts for nobody.
pub fn completions(quests: &[QuestLite]) -> Vec<Completion> {
    let mut groups: Vec<Completion> = vec![];
    for q in quests {
        let Some(character) = q.attempt_character.as_ref().filter(|_| q.state == "completed") else { continue };
        let g = match groups.iter_mut().find(|g| g.character == *character && g.project == q.project) {
            Some(g) => g,
            None => {
                groups.push(Completion {
                    character: character.clone(),
                    project: q.project.clone(),
                    count: 0,
                    effort: [0.0, 0.0],
                    impact: [0.0, 0.0],
                });
                groups.last_mut().unwrap()
            }
        };
        g.count += 1;
        if let Some(v) = estimate(q.effort) {
            g.effort = [g.effort[0] + v, g.effort[1] + 1.0];
        }
        if let Some(v) = estimate(q.impact) {
            g.impact = [g.impact[0] + v, g.impact[1] + 1.0];
        }
    }
    groups
}

fn average(sum_n: [f64; 2]) -> Option<f64> {
    (sum_n[1] != 0.0).then(|| sum_n[0] / sum_n[1])
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectRow {
    pub project: String,
    pub completed: u64,
    pub effort: Option<f64>,
    pub impact: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Row {
    pub character: String,
    pub completed: u64,
    pub effort: Option<f64>,
    pub impact: Option<f64>,
    pub projects: Vec<ProjectRow>,
}

fn cmp_f64(a: f64, b: f64) -> Ordering {
    a.partial_cmp(&b).unwrap_or(Ordering::Equal)
}

/// leaderboard.js `leaderboard`: per companion, most completions first; ties go to the higher payoff, then the lower effort, then the name.
pub fn leaderboard(groups: &[Completion]) -> Vec<Row> {
    let mut by_character: Vec<(String, Vec<&Completion>)> = vec![];
    for g in groups {
        if g.character.is_empty() {
            continue;
        }
        match by_character.iter_mut().find(|(c, _)| *c == g.character) {
            Some((_, list)) => list.push(g),
            None => by_character.push((g.character.clone(), vec![g])),
        }
    }
    let mut rows: Vec<Row> = by_character
        .into_iter()
        .map(|(character, list)| {
            let (mut count, mut effort, mut impact) = (0u64, [0.0, 0.0], [0.0, 0.0]);
            for g in &list {
                count += g.count;
                effort = [effort[0] + g.effort[0], effort[1] + g.effort[1]];
                impact = [impact[0] + g.impact[0], impact[1] + g.impact[1]];
            }
            let mut projects: Vec<ProjectRow> = list
                .iter()
                .map(|g| ProjectRow {
                    project: g.project.clone(),
                    completed: g.count,
                    effort: average(g.effort),
                    impact: average(g.impact),
                })
                .collect();
            projects.sort_by(|a, b| b.completed.cmp(&a.completed).then_with(|| locale_compare(&a.project, &b.project)));
            Row { character, completed: count, effort: average(effort), impact: average(impact), projects }
        })
        .collect();
    rows.sort_by(|a, b| {
        b.completed
            .cmp(&a.completed)
            .then_with(|| cmp_f64(b.impact.unwrap_or(0.0), a.impact.unwrap_or(0.0)))
            .then_with(|| cmp_f64(a.effort.unwrap_or(6.0), b.effort.unwrap_or(6.0)))
            .then_with(|| locale_compare(&a.character, &b.character))
    });
    rows
}

/// leaderboard.js `fmt`: one decimal, or a dash.
pub fn fmt_metric(v: Option<f64>) -> String {
    match v {
        None => "—".into(),
        Some(v) => format!("{:.1}", crate::js::round(v * 10.0) / 10.0),
    }
}

/// leaderboard.js `metric`: the icon level for an average (1..5), or "unknown".
pub fn metric_level(v: Option<f64>) -> String {
    match v {
        None => "unknown".into(),
        Some(v) => format!("{}", crate::js::round(v).clamp(1.0, 5.0) as u8),
    }
}

/// quest-board.js `questStates`: the board's sections, in order.
pub const QUEST_STATES: [(&str, &str); 5] =
    [("open", "Open"), ("starting", "Starting"), ("active", "Working"), ("failed", "Failed"), ("completed", "Completed")];

/// quest-board.js `stateLabel`.
pub fn quest_state_label(state: &str, needs_you: bool) -> String {
    if state == "active" && needs_you {
        return "Needs you".into();
    }
    match state {
        "open" => "Open",
        "starting" => "Starting…",
        "active" => "Working",
        "failed" => "Failed",
        "completed" => "Completed",
        other => other,
    }
    .to_string()
}

/// quest-board.js `questPreview`: fixed-width preview lines with a visible truncation marker.
pub fn quest_preview(value: &str, columns: usize, max_lines: usize) -> Vec<String> {
    // `String(value).replace(/\s+/g, " ").trim()`, then `Array.from` (code points).
    let mut collapsed = String::new();
    let mut in_space = false;
    for c in value.chars() {
        if c.is_whitespace() {
            if !in_space {
                collapsed.push(' ');
            }
            in_space = true;
        } else {
            collapsed.push(c);
            in_space = false;
        }
    }
    let mut rest: Vec<char> = collapsed.trim().chars().collect();
    let mut lines = vec![];
    while !rest.is_empty() && lines.len() < max_lines {
        if rest.len() <= columns {
            lines.push(rest.iter().collect());
            break;
        }
        let last = lines.len() == max_lines - 1;
        let limit = if last { columns.saturating_sub(3) } else { columns };
        let head: Vec<char> = rest.iter().take(limit + 1).copied().collect();
        let mut end = head.iter().rposition(|c| *c == ' ').map_or(-1, |i| i as i64);
        if (end as f64) < limit as f64 / 2.0 {
            end = limit as i64;
        }
        let end = end as usize;
        let line: String = rest[..end].iter().collect();
        lines.push(format!("{}{}", line.trim_end(), if last { "..." } else { "" }));
        rest = rest[end..].to_vec();
        while rest.first() == Some(&' ') {
            rest.remove(0);
        }
    }
    lines
}
