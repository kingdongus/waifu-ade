//! Saved chat bookmarks, scoped to an actor and session. Writes are transactional.
use rusqlite::{Connection, params};
use std::{collections::HashSet, path::Path};

fn open(home: &Path) -> Result<Connection, String> {
    std::fs::create_dir_all(home).map_err(|e| e.to_string())?;
    let path = home.join("chat-pins.sqlite3");
    let db = Connection::open(&path).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).map_err(|e| e.to_string())?;
    }
    db.execute_batch("CREATE TABLE IF NOT EXISTS pins(actor TEXT NOT NULL, session TEXT NOT NULL, message TEXT NOT NULL, PRIMARY KEY(actor,session,message));").map_err(|e| e.to_string())?;
    db.execute_batch("CREATE TABLE IF NOT EXISTS snapshots(actor TEXT NOT NULL, session TEXT NOT NULL, message TEXT NOT NULL, payload TEXT NOT NULL, PRIMARY KEY(actor,session,message));").map_err(|e|e.to_string())?;
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS drafts(actor TEXT NOT NULL, session TEXT NOT NULL, payload TEXT NOT NULL, PRIMARY KEY(actor,session));",
    )
    .map_err(|e| e.to_string())?;
    Ok(db)
}
pub fn read(home: &Path, actor: &str, session: &str) -> Result<HashSet<String>, String> {
    let db = open(home)?;
    let mut q = db.prepare("SELECT message FROM pins WHERE actor=?1 AND session=?2").map_err(|e| e.to_string())?;
    q.query_map(params![actor, session], |r| r.get(0)).map_err(|e| e.to_string())?.collect::<Result<_, _>>().map_err(|e| e.to_string())
}
/// A snapshot keeps a bookmark readable after the live adapter trims its log.
pub fn save(home: &Path, actor: &str, session: &str, item: &crate::Item, pinned: bool) -> Result<(), String> {
    let mut db = open(home)?;
    let tx = db.transaction().map_err(|e| e.to_string())?;
    if pinned {
        let payload = serde_json::to_string(item).map_err(|e| e.to_string())?;
        tx.execute("INSERT OR REPLACE INTO snapshots VALUES (?1,?2,?3,?4)", params![actor, session, item.id, payload])
            .map_err(|e| e.to_string())?;
        tx.execute("INSERT OR IGNORE INTO pins VALUES (?1,?2,?3)", params![actor, session, item.id]).map_err(|e| e.to_string())?;
    } else {
        tx.execute("DELETE FROM snapshots WHERE actor=?1 AND session=?2 AND message=?3", params![actor, session, item.id])
            .map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM pins WHERE actor=?1 AND session=?2 AND message=?3", params![actor, session, item.id])
            .map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())
}
pub fn snapshots(home: &Path, actor: &str, session: &str) -> Result<Vec<crate::Item>, String> {
    let db = open(home)?;
    let mut q = db.prepare("SELECT payload FROM snapshots WHERE actor=?1 AND session=?2").map_err(|e| e.to_string())?;
    let payloads = q
        .query_map(params![actor, session], |r| r.get::<_, String>(0))
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    payloads.iter().map(|s| serde_json::from_str(s).map_err(|e| e.to_string())).collect()
}
pub fn draft(home: &Path, actor: &str, session: &str) -> Result<Option<String>, String> {
    use rusqlite::OptionalExtension;
    open(home)?
        .query_row("SELECT payload FROM drafts WHERE actor=?1 AND session=?2", params![actor, session], |r| r.get(0))
        .optional()
        .map_err(|e| e.to_string())
}
pub fn save_draft(home: &Path, actor: &str, session: &str, payload: &str) -> Result<(), String> {
    open(home)?.execute("INSERT OR REPLACE INTO drafts VALUES (?1,?2,?3)", params![actor, session, payload]).map_err(|e| e.to_string())?;
    Ok(())
}
#[cfg(test)]
mod tests {
    #[test]
    fn bookmarks_survive_reopen_and_stay_in_their_session() {
        let home = std::env::temp_dir().join(format!("chat-pins-{}", std::process::id()));
        let item: crate::Item = serde_json::from_value(
            serde_json::json!({"v":2,"kind":"say","id":"message","text":"Keep this after the log rotates","parts":[]}),
        )
        .unwrap();
        super::save(&home, "a", "session-a", &item, true).unwrap();
        assert_eq!(super::snapshots(&home, "a", "session-a").unwrap(), vec![item.clone()]);
        super::save_draft(&home, "a", "session-a", "draft and attachments").unwrap();
        assert_eq!(super::draft(&home, "a", "session-a").unwrap().as_deref(), Some("draft and attachments"));
        assert!(super::draft(&home, "a", "session-b").unwrap().is_none());
        assert!(super::read(&home, "a", "session-a").unwrap().contains("message"));
        assert!(super::read(&home, "a", "session-b").unwrap().is_empty());
        assert!(super::read(&home, "b", "session-a").unwrap().is_empty());
        super::save(&home, "a", "session-a", &item, false).unwrap();
        assert!(super::snapshots(&home, "a", "session-a").unwrap().is_empty());
        assert!(super::read(&home, "a", "session-a").unwrap().is_empty());
        let _ = std::fs::remove_dir_all(home);
    }
}
