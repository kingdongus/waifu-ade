use super::Routine;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Run {
    pub id: String,
    pub routine: Routine,
    pub scheduled: u64,
    pub updated: u64,
    pub status: String,
    pub terminal: String,
    pub spawn: String,
    pub note: String,
}

fn open(home: &Path) -> Result<Connection, String> {
    std::fs::create_dir_all(home).map_err(|error| error.to_string())?;
    let path = home.join("routine-history.sqlite3");
    let db = Connection::open(&path).map_err(|error| error.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).map_err(|error| error.to_string())?;
    }
    db.execute_batch("PRAGMA busy_timeout=5000; CREATE TABLE IF NOT EXISTS runs(id TEXT PRIMARY KEY, routine TEXT NOT NULL, scheduled INTEGER NOT NULL, payload TEXT NOT NULL, UNIQUE(routine,scheduled));")
        .map_err(|error| error.to_string())?;
    Ok(db)
}

pub fn claim(home: &Path, routine: &Routine, scheduled: u64, now: u64, terminal: &str, spawn: &str) -> Result<Option<Run>, String> {
    let run = Run {
        id: format!("{}-{scheduled}", routine.id),
        routine: routine.clone(),
        scheduled,
        updated: now,
        status: "dispatching".into(),
        terminal: terminal.into(),
        spawn: spawn.into(),
        note: String::new(),
    };
    let payload = serde_json::to_string(&run).map_err(|error| error.to_string())?;
    let changed = open(home)?
        .execute("INSERT OR IGNORE INTO runs VALUES (?1,?2,?3,?4)", params![run.id, routine.id, scheduled, payload])
        .map_err(|error| error.to_string())?;
    Ok((changed == 1).then_some(run))
}

pub fn dispatched(home: &Path, run: &Run, status: &str, note: &str) -> Result<(), String> {
    let mut run = run.clone();
    run.status = status.into();
    run.note = note.into();
    let payload = serde_json::to_string(&run).map_err(|error| error.to_string())?;
    open(home)?
        .execute("UPDATE runs SET payload=?2 WHERE id=?1 AND json_extract(payload,'$.status')='dispatching'", params![run.id, payload])
        .map_err(|error| error.to_string())?;
    Ok(())
}

pub fn list(home: &Path, routine: &str) -> Result<Vec<Run>, String> {
    let db = open(home)?;
    let mut query =
        db.prepare("SELECT payload FROM runs WHERE routine=?1 ORDER BY scheduled DESC LIMIT 50").map_err(|error| error.to_string())?;
    let rows = query.query_map([routine], |row| row.get::<_, String>(0)).map_err(|error| error.to_string())?;
    rows.map(|row| serde_json::from_str(&row.map_err(|error| error.to_string())?).map_err(|error| error.to_string())).collect()
}

pub fn delivery(home: &Path, id: &str, status: &str, note: &str, now: u64) -> Result<(), String> {
    let changed = open(home)?.execute("UPDATE runs SET payload=json_set(payload,'$.status',?2,'$.note',?3,'$.updated',?4) WHERE id=?1 AND json_extract(payload,'$.status') IN ('dispatching','queued','delivering')", params![id, status, note, now])
        .map_err(|error| error.to_string())?;
    if status == "delivering" && changed == 0 {
        return Err("This routine run is no longer waiting for delivery. Inspect its history before sending more work.".into());
    }
    Ok(())
}

pub fn prompt(run: &Run) -> String {
    format!(
        "{}\n\nRoutine run: {} (scheduled {}). Read previous results with `waifu routine history {}`. Before starting, run `waifu routine start {}`. When finished, report `waifu routine complete {} --note-file FILE` (or `fail` with the reason). Report actual verification and remaining work; a finished chat turn alone does not complete this run.",
        run.routine.text, run.id, run.scheduled, run.routine.id, run.id, run.id
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn occurrence_is_claimed_once_and_history_keeps_its_snapshot() {
        let home = std::env::temp_dir().join(format!("routine-history-{}", std::process::id()));
        let routine: super::Routine = serde_json::from_value(
            serde_json::json!({"id":"r1","name":"CI","character":"mina","project":"/p","text":"Check","at":"09:00"}),
        )
        .unwrap();
        let run = super::claim(&home, &routine, 100, 101, "t1", "s1").unwrap().unwrap();
        assert!(super::claim(&home, &routine, 100, 102, "t2", "s2").unwrap().is_none());
        super::dispatched(&home, &run, "queued", "").unwrap();
        super::dispatched(&home, &run, "failed", "late callback").unwrap();
        let history = super::list(&home, "r1").unwrap();
        assert_eq!(history[0].status, "queued");
        assert_eq!(history[0].terminal, "t1");
        assert_eq!(history[0].routine.text, "Check");
        super::delivery(&home, &run.id, "cancelled", "User removed it", 103).unwrap();
        assert!(super::delivery(&home, &run.id, "delivering", "", 104).is_err());
        let _ = std::fs::remove_dir_all(home);
    }
}
