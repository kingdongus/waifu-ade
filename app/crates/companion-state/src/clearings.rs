//! A project's clearings as `waifu clearings <project> --json` reports them (`src/clearings.ts`): each
//! worktree's pull request and CI, whether everything in it is merged, who works there, and whether it may be
//! cleaned up. The app reads; removal goes through the CLI, which checks everything again first.

use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PullRequest {
    pub number: u64,
    #[serde(default)]
    pub url: String,
    /// `OPEN`, `MERGED` or `CLOSED`.
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub draft: bool,
    /// `pass`, `fail`, `pending` or `none`.
    #[serde(default)]
    pub ci: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Waifu {
    pub terminal: String,
    #[serde(default)]
    pub character: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Clearing {
    pub path: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub branch: String,
    #[serde(default)]
    pub head: String,
    /// Its last commit's subject (only where it may go).
    #[serde(default)]
    pub subject: String,
    #[serde(default)]
    pub pr: Option<PullRequest>,
    /// `pr`, `base` or empty.
    #[serde(default)]
    pub merged: String,
    /// Files changed or not committed (counted only where it is merged and nobody works).
    #[serde(default)]
    pub changes: u32,
    #[serde(default)]
    pub locked: bool,
    #[serde(default)]
    pub waifus: Vec<Waifu>,
    #[serde(default)]
    pub candidate: bool,
    /// Why it may go, or why it stays.
    #[serde(default)]
    pub why: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Report {
    pub project: String,
    /// The branch "merged" means merged into.
    #[serde(default)]
    pub base: Option<String>,
    /// Why there is no pull request information, when there is none.
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub clearings: Vec<Clearing>,
}

impl Report {
    pub fn clearing(&self, path: &str) -> Option<&Clearing> {
        self.clearings.iter().find(|c| c.path == path)
    }

    /// Why the ones that stay stay, in a line: how many have a waifu, are not merged, have changes or a lock.
    pub fn kept(&self) -> Option<String> {
        let stay: Vec<&Clearing> = self.clearings.iter().filter(|c| !c.candidate).collect();
        if stay.is_empty() {
            return None;
        }
        let count = |f: &dyn Fn(&Clearing) -> bool| stay.iter().filter(|c| f(c)).count();
        let parts: Vec<String> = [
            (count(&|c| c.locked), "locked"),
            (count(&|c| !c.locked && !c.waifus.is_empty()), "with a waifu"),
            (count(&|c| !c.locked && c.waifus.is_empty() && c.merged.is_empty()), "not merged"),
            (count(&|c| !c.locked && c.waifus.is_empty() && !c.merged.is_empty() && c.changes > 0), "with uncommitted changes"),
        ]
        .into_iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, what)| format!("{n} {what}"))
        .collect();
        let n = stay.len();
        Some(format!(
            "{n} other worktree{} {}: {}.",
            if n == 1 { "" } else { "s" },
            if n == 1 { "stays" } else { "stay" },
            parts.join(", ")
        ))
    }
}

/// What a clearing's pill says of its pull request, and in which colour: its number and, for an open one,
/// its CI; a merged or closed one says so.
pub fn badge(pr: &PullRequest) -> (String, u32) {
    const PASS: u32 = 0x7bd88f;
    const FAIL: u32 = 0xff8b83;
    const PENDING: u32 = 0xf0bc75;
    const MERGED: u32 = 0xc39bf0;
    const QUIET: u32 = 0x9a93b0;
    let n = pr.number;
    match (pr.state.as_str(), pr.ci.as_str()) {
        ("MERGED", _) => (format!("#{n} merged"), MERGED),
        ("CLOSED", _) => (format!("#{n} closed"), QUIET),
        (_, "fail") => (format!("#{n} ✗"), FAIL),
        (_, "pending") => (format!("#{n} …"), PENDING),
        (_, "pass") => (format!("#{n} ✓"), PASS),
        _ if pr.draft => (format!("#{n} draft"), QUIET),
        _ => (format!("#{n}"), QUIET),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cli_report_is_read() {
        let json = r#"{"project":"/p","base":"origin/main","clearings":[
            {"path":"/p-c/a","name":"a","branch":"companion/a","head":"abc","subject":"Fix","merged":"pr","changes":0,
             "pr":{"number":7,"url":"https://x/7","state":"MERGED","draft":false,"ci":"none","branch":"companion/a","head":"abc"},
             "waifus":[],"candidate":true,"why":"Merged in pull request #7.","locked":false},
            {"path":"/p-c/b","waifus":[{"terminal":"t1","spawn":"s","character":"monke"}],"candidate":false,"why":"A waifu works here."}]}"#;
        let r: Report = serde_json::from_str(json).unwrap();
        assert_eq!(r.clearing("/p-c/a").and_then(|c| c.pr.as_ref()).map(|p| p.number), Some(7));
        assert_eq!(r.clearings[1].waifus[0].character, "monke");
        assert_eq!(r.note, None);
        assert_eq!(r.kept().as_deref(), Some("1 other worktree stays: 1 with a waifu."));
    }

    #[test]
    fn a_pull_request_is_said_by_number_and_state() {
        let pr = |state: &str, ci: &str, draft| PullRequest { number: 12, url: String::new(), state: state.into(), draft, ci: ci.into() };
        assert_eq!(badge(&pr("OPEN", "pass", false)).0, "#12 ✓");
        assert_eq!(badge(&pr("OPEN", "fail", true)).0, "#12 ✗", "a failing check says more than draft");
        assert_eq!(badge(&pr("OPEN", "pending", false)).0, "#12 …");
        assert_eq!(badge(&pr("OPEN", "none", true)).0, "#12 draft");
        assert_eq!(badge(&pr("MERGED", "fail", false)).0, "#12 merged");
        assert_eq!(badge(&pr("CLOSED", "none", false)).0, "#12 closed");
    }
}
