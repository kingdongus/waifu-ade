//! A chat's unsent draft (its text and attachments), kept per actor and session.
//! The file keeps its name from when it also held bookmarked messages: drafts already saved stay readable.
use rusqlite::{Connection, params};
use std::path::Path;

fn open(home: &Path) -> Result<Connection, String> {
    std::fs::create_dir_all(home).map_err(|e| e.to_string())?;
    let path = home.join("chat-pins.sqlite3");
    let db = Connection::open(&path).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).map_err(|e| e.to_string())?;
    }
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS drafts(actor TEXT NOT NULL, session TEXT NOT NULL, payload TEXT NOT NULL, PRIMARY KEY(actor,session));",
    )
    .map_err(|e| e.to_string())?;
    Ok(db)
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
/// Every saved draft: (actor, session, payload). The app looks here when it starts for queues to take up again.
pub fn all(home: &Path) -> Result<Vec<(String, String, String)>, String> {
    let db = open(home)?;
    let mut statement = db.prepare("SELECT actor, session, payload FROM drafts").map_err(|e| e.to_string())?;
    let rows = statement.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}
#[cfg(test)]
mod tests {
    #[test]
    fn a_draft_stays_in_its_session() {
        let home = std::env::temp_dir().join(format!("chat-drafts-{}", std::process::id()));
        super::save_draft(&home, "a", "session-a", "draft and attachments").unwrap();
        assert_eq!(super::draft(&home, "a", "session-a").unwrap().as_deref(), Some("draft and attachments"));
        assert!(super::draft(&home, "a", "session-b").unwrap().is_none());
        assert!(super::draft(&home, "b", "session-a").unwrap().is_none());
        assert_eq!(super::all(&home).unwrap(), [("a".to_string(), "session-a".to_string(), "draft and attachments".to_string())]);
        let _ = std::fs::remove_dir_all(home);
    }
}
