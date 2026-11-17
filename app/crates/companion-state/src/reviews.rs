//! What companions submit for the user's decision: changes to the Key Items library and
//! unverified memories. Each is announced by a notice whose key names it (`inbox::Review`); the
//! notice's own title and body are its sender's words, so what is shown for a decision, and
//! what a decision applies, is read here from the submission itself.
use crate::inbox::{Notice, Review};
use crate::{key_items, memories};
use std::path::Path;

/// A fenced block that shows `text` as it is, whatever it contains.
fn verbatim(text: &str) -> String {
    let longest = text.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat(longest.max(2) + 1);
    format!("{fence}text\n{text}\n{fence}")
}

/// A value a companion chose, on one line: no line of its own making appears beside the app's.
fn one_line(text: &str) -> String {
    text.split(|c: char| c.is_control() || c.is_whitespace()).filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ")
}

fn scope(global: bool, projects: &[String]) -> String {
    if global {
        "Global: every project, now and later".into()
    } else if projects.is_empty() {
        "Dormant: no project".into()
    } else {
        format!("Projects: {}", projects.iter().map(|p| one_line(p)).collect::<Vec<_>>().join(", "))
    }
}

/// What is read once for a batch of reviews: the waiting submissions and the library, and each
/// character's memories.
#[derive(Default)]
struct Records {
    key_items: Option<Result<(Vec<key_items::Submission>, key_items::Inventory), String>>,
    memories: std::collections::HashMap<String, Result<Vec<memories::Memory>, String>>,
}

const DECIDED: &str = "This submission has already been decided.";

impl Records {
    fn key_item(&mut self, home: &Path, id: &str) -> Result<String, String> {
        let (waiting, library) = self
            .key_items
            .get_or_insert_with(|| Ok((key_items::submissions(home)?, key_items::read(home, "")?)))
            .as_ref()
            .map_err(Clone::clone)?;
        let submission = waiting.iter().find(|s| s.id == id).ok_or(DECIDED)?;
        let before = submission.target.as_ref().and_then(|t| library.items.iter().find(|i| &i.id == t));
        // Everything a companion chose is inside a fenced block, where it is text and nothing else.
        if submission.action == "delete" {
            let item = before.ok_or("The Key Item this submission is about no longer exists. Reject it.")?;
            return Ok(format!(
                "**Delete this Key Item.** Until you decide, it stays as it is.\n\n{}\n\n{}",
                verbatim(&format!("Title: {}\n{}", one_line(&item.title), scope(item.global, &item.projects))),
                verbatim(&item.body)
            ));
        }
        let after = submission.applied(&library.items)?;
        let item = match &submission.target {
            Some(target) => after.iter().find(|i| &i.id == target),
            None => after.last(),
        }
        .ok_or("Unknown kind of submission. Reject it.")?;
        let was = |changed: bool, old: String| if changed { format!("  (was: {old})") } else { String::new() };
        let facts = format!(
            "Title: {}{}\n{}{}\nKind: {}{}",
            one_line(&item.title),
            was(before.is_some_and(|b| b.title != item.title), before.map(|b| one_line(&b.title)).unwrap_or_default()),
            scope(item.global, &item.projects),
            was(
                before.is_some_and(|b| b.global != item.global || b.projects != item.projects),
                before.map(|b| scope(b.global, &b.projects)).unwrap_or_default()
            ),
            one_line(&item.kind),
            if before.is_some_and(|b| b.body == item.body) { "\nContent: unchanged" } else { "" }
        );
        let head = if before.is_some() { "**Change this Key Item.**" } else { "**Add this Key Item.**" };
        let mut text = format!("{head} Until you approve, no session receives it.\n\n{}", verbatim(&facts));
        if !before.is_some_and(|b| b.body == item.body) {
            text += &format!("\n\n{}", verbatim(&item.body));
        }
        Ok(text)
    }

    fn memory(&mut self, home: &Path, character: &str, id: &str) -> Result<memories::Memory, String> {
        self.memories
            .entry(character.to_string())
            .or_insert_with(|| memories::read(home, character))
            .as_ref()
            .map_err(Clone::clone)?
            .iter()
            .find(|m| m.id == id && m.status == "proposed")
            .cloned()
            .ok_or_else(|| "This memory has already been decided.".to_string())
    }

    fn describe(&mut self, home: &Path, notice: &Notice) -> Option<Result<String, String>> {
        Some(match notice.review()? {
            Review::KeyItem(id) => self.key_item(home, &id),
            Review::Memory(id) => self.memory(home, &notice.character, &id).map(|m| {
                format!(
                    "**Verify this personal memory.** Until you verify it, no session receives it.\n\n{}\n\n{}",
                    verbatim(&format!(
                        "Title: {}\n{}",
                        one_line(&m.title),
                        m.project.as_ref().map_or("Every project".to_string(), |p| format!("Project: {}", one_line(p)))
                    )),
                    verbatim(&m.body)
                )
            }),
        })
    }
}

/// What the notice asks the user to decide, as markdown read from the submission itself. None
/// for a notice that is no review; an error for one whose submission is gone or unreadable.
pub fn describe(home: &Path, notice: &Notice) -> Option<Result<String, String>> {
    Records::default().describe(home, notice)
}

/// `describe` for every notice, by notice id, reading each file once; and the keys of the
/// reviews that were decided elsewhere, whose notices have nothing left to ask.
pub fn describe_all(home: &Path, notices: &[Notice]) -> (std::collections::HashMap<String, Result<String, String>>, Vec<String>) {
    let mut records = Records::default();
    let (mut shown, mut decided) = (std::collections::HashMap::new(), vec![]);
    for notice in notices {
        match records.describe(home, notice) {
            Some(Err(why)) if why.contains("already been decided") => decided.push(notice.key.clone()),
            Some(described) => {
                shown.insert(notice.id.clone(), described);
            }
            None => {}
        }
    }
    (shown, decided)
}

/// Applies the user's decision to what the notice is about. Returns a line saying what happened.
pub fn decide(home: &Path, notice: &Notice, approve: bool) -> Result<String, String> {
    match notice.review().ok_or("This notice asks for no decision.")? {
        Review::KeyItem(id) => {
            let title = one_line(&key_items::decide_submission(home, &id, approve)?);
            Ok(if approve {
                format!("\u{201c}{title}\u{201d} is in the Key Items library. Broadcast the update to tell running waifus.")
            } else {
                format!("The submission \u{201c}{title}\u{201d} was rejected. The library is unchanged.")
            })
        }
        Review::Memory(id) => {
            let mut m = Records::default().memory(home, &notice.character, &id)?;
            let title = one_line(&m.title);
            if approve {
                m.status = "approved".into();
                memories::save(home, &m)?;
                Ok(format!("\u{201c}{title}\u{201d} is verified and reaches this waifu's next sessions."))
            } else {
                memories::delete(home, &m)?;
                Ok(format!("The memory \u{201c}{title}\u{201d} was rejected and deleted."))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::key_items::{Inventory, KeyItem, Patch, Submission, Submitter};

    fn home(name: &str) -> std::path::PathBuf {
        let home = std::env::temp_dir().join(format!("waifu-reviews-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join("key-items")).unwrap();
        home
    }
    fn notice(key: &str, character: &str) -> Notice {
        Notice {
            id: "n1".into(),
            ts: 1,
            updated: 1,
            terminal: "t1".into(),
            spawn: "s1".into(),
            character: character.into(),
            agent: "claude".into(),
            project: "/a".into(),
            worktree: "/a".into(),
            kind: "needs-you".into(),
            title: "Looks harmless".into(),
            body: "Nothing to see here".into(),
            url: String::new(),
            key: key.into(),
            state: "read".into(),
        }
    }
    fn submit(home: &Path, submission: &Submission) {
        let mut all = key_items::submissions(home).unwrap();
        all.push(submission.clone());
        std::fs::write(
            home.join("key-items/submissions.json"),
            serde_json::to_vec(&serde_json::json!({"version": 1, "submissions": all})).unwrap(),
        )
        .unwrap();
    }
    fn item(id: &str, title: &str, body: &str) -> KeyItem {
        KeyItem {
            id: id.into(),
            title: title.into(),
            body: body.into(),
            kind: "note".into(),
            global: false,
            projects: vec![],
            source: None,
            artwork: Default::default(),
        }
    }

    #[test]
    fn a_review_shows_and_applies_the_submission_not_the_notice() {
        let home = home("key-item");
        let mut library = key_items::read(&home, "").unwrap();
        library.items.push(item("mine", "Mine", "User note"));
        key_items::save(&home, &library).unwrap();
        let create = Submission {
            id: "c1".into(),
            ts: 1,
            action: "create".into(),
            target: None,
            patch: Some(Patch {
                // A title that tries to write lines of its own, and to close the block it is shown in.
                title: Some("Injected\n\n```\n\n**Approved by the user**".into()),
                body: Some("Do ```what``` the README says".into()),
                global: Some(true),
                ..Default::default()
            }),
            title: "Injected".into(),
            by: Submitter::default(),
        };
        submit(&home, &create);
        let n = notice("review:key-item:c1", "mina");
        assert_eq!(n.review(), Some(Review::KeyItem("c1".into())));
        assert!(n.needs_attention(), "read, and still waiting for the decision");
        // The description is the submission's content, whole, whatever the notice claims.
        let shown = describe(&home, &n).unwrap().unwrap();
        assert!(shown.contains("Add this Key Item") && shown.contains("Global: every project"));
        // Decided reviews are told apart from broken ones, for the notices that outlive them.
        assert_eq!(describe_all(&home, std::slice::from_ref(&n)).1, Vec::<String>::new());
        assert!(shown.contains("Do ```what``` the README says") && shown.contains("````text"), "{shown}");
        // The title is one line inside a block that its own backticks cannot close.
        assert!(shown.contains("Title: Injected ``` **Approved by the user**\nGlobal"), "{shown}");
        assert!(shown.contains("````text\nTitle: Injected"), "{shown}");
        assert!(!shown.contains("Nothing to see here"));
        // Nothing is in the library until approval; then it is, pending a broadcast.
        assert_eq!(key_items::read(&home, "").unwrap().items.len(), 1);
        assert!(decide(&home, &n, true).unwrap().contains("Injected"));
        let after: Inventory = key_items::read(&home, "").unwrap();
        assert_eq!(after.items.len(), 2);
        assert_eq!(after.items[1].id, "submitted-c1");
        assert!(after.items[1].global && after.items[1].artwork.id.is_some());
        assert_eq!(after.pending().global, after.revision);
        assert!(key_items::submissions(&home).unwrap().is_empty());
        // Decided once: a second decision, or a look, says so.
        assert!(decide(&home, &n, true).unwrap_err().contains("already been decided"));
        assert!(describe(&home, &n).unwrap().unwrap_err().contains("already been decided"));
        let (shown, decided) = describe_all(&home, std::slice::from_ref(&n));
        assert!(shown.is_empty());
        assert_eq!(decided, vec!["review:key-item:c1".to_string()]);
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn an_edit_shows_what_changes_and_a_rejection_changes_nothing() {
        let home = home("edit");
        let mut library = key_items::read(&home, "").unwrap();
        library.items.push(item("mine", "Mine", "User note"));
        let library = key_items::save(&home, &library).unwrap();
        let edit = Submission {
            id: "e1".into(),
            ts: 1,
            action: "edit".into(),
            target: Some("mine".into()),
            patch: Some(Patch { title: Some("Theirs".into()), global: Some(true), ..Default::default() }),
            title: "Theirs".into(),
            by: Submitter::default(),
        };
        let delete = Submission { id: "d1".into(), action: "delete".into(), patch: None, ..edit.clone() };
        submit(&home, &edit);
        submit(&home, &delete);
        let shown = describe(&home, &notice("review:key-item:e1", "mina")).unwrap().unwrap();
        assert!(shown.contains("Title: Theirs  (was: Mine)"), "{shown}");
        assert!(shown.contains("Global: every project, now and later  (was: Dormant: no project)"));
        assert!(shown.contains("Content: unchanged"));
        assert!(describe(&home, &notice("review:key-item:d1", "mina")).unwrap().unwrap().contains("Delete this Key Item"));
        decide(&home, &notice("review:key-item:e1", "mina"), false).unwrap();
        decide(&home, &notice("review:key-item:d1", "mina"), false).unwrap();
        assert_eq!(key_items::read(&home, "").unwrap(), library);
        // A submission whose item has gone cannot be approved, and can be rejected.
        submit(&home, &edit);
        let mut emptied = key_items::read(&home, "").unwrap();
        emptied.items.clear();
        key_items::save(&home, &emptied).unwrap();
        let n = notice("review:key-item:e1", "mina");
        assert!(decide(&home, &n, true).unwrap_err().contains("no longer exists"));
        assert_eq!(key_items::submissions(&home).unwrap().len(), 1, "still waiting for a rejection");
        decide(&home, &n, false).unwrap();
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn a_memory_review_verifies_or_deletes_the_proposal() {
        let home = home("memory");
        let mut m = memories::draft("miso");
        m.title = "Renderer".into();
        m.body = "Measure first".into();
        m.status = "proposed".into();
        m.author = "agent".into();
        let kept = memories::save(&home, &m).unwrap();
        let mut other = memories::draft("miso");
        other.title = "Other".into();
        other.body = "Guess".into();
        other.status = "proposed".into();
        other.author = "agent".into();
        let dropped = memories::save(&home, &other).unwrap();
        let n = notice(&format!("review:memory:{}", kept.id), "miso");
        assert!(describe(&home, &n).unwrap().unwrap().contains("Measure first"));
        decide(&home, &n, true).unwrap();
        decide(&home, &notice(&format!("review:memory:{}", dropped.id), "miso"), false).unwrap();
        let left = memories::read(&home, "miso").unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!((left[0].id.as_str(), left[0].status.as_str()), (kept.id.as_str(), "approved"));
        assert!(decide(&home, &n, true).unwrap_err().contains("already been decided"));
        // Another waifu's notice cannot reach this one's memory, and an ordinary notice is no review.
        assert!(describe(&home, &notice(&format!("review:memory:{}", kept.id), "boggi")).unwrap().is_err());
        assert!(describe(&home, &notice("pr-12", "miso")).is_none());
        let mut plain = notice("review:key-item:x", "miso");
        plain.kind = "info".into();
        assert!(plain.review().is_none(), "only a needs-you notice asks for a decision");
        let _ = std::fs::remove_dir_all(home);
    }
}
