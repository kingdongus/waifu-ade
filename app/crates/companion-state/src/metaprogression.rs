//! Save-local defeat ledger. Legacy totals remain unattributed; event and enemy-life
//! identities are unique across processes. Version 2 rejects old counter writers.
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::Path, sync::LazyLock, time::Duration};

pub type Counts = BTreeMap<(String, String), u64>;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Defeat {
    pub event: String,
    pub instance: String,
    pub biome: String,
    pub enemy: String,
    pub actor: Option<String>,
    pub actor_label: Option<String>,
    /// UTC milliseconds from the authoritative successful episode, not the UI clock.
    pub occurred_at: u64,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Progress {
    pub total: u64,
    pub legacy: u64,
    pub unattributed: u64,
    pub first_at: Option<u64>,
    pub first_actor: Option<String>,
    pub slayers: BTreeMap<String, u64>,
    pub new: bool,
}
#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub creatures: BTreeMap<(String, String), Progress>,
    pub actors: BTreeMap<String, String>,
}
fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() as u64
}
fn open(home: &Path) -> Result<Connection, String> {
    std::fs::create_dir_all(home).map_err(|e| e.to_string())?;
    let mut db = Connection::open(home.join("metaprogression.sqlite3")).map_err(|e| e.to_string())?;
    db.busy_timeout(Duration::from_secs(5)).map_err(|e| e.to_string())?;
    db.execute_batch("CREATE TABLE IF NOT EXISTS progression_meta (id INTEGER PRIMARY KEY CHECK(id=1), version INTEGER NOT NULL, reset_at INTEGER NOT NULL);
        INSERT OR IGNORE INTO progression_meta VALUES(1,1,0);
        CREATE TABLE IF NOT EXISTS enemy_kills (biome TEXT NOT NULL, enemy TEXT NOT NULL, kills INTEGER NOT NULL, PRIMARY KEY(biome,enemy));
        CREATE TABLE IF NOT EXISTS combat_receipts (receipt TEXT PRIMARY KEY);").map_err(|e| e.to_string())?;
    let version: i64 = db.query_row("SELECT version FROM progression_meta WHERE id=1", [], |r| r.get(0)).map_err(|e| e.to_string())?;
    if !matches!(version, 1..=3) {
        return Err("Unsupported metaprogression version".into());
    }
    if version == 1 {
        let backup = home.join("metaprogression-v1-backup.sqlite3");
        if !backup.exists() {
            // SQLite supplies a consistent backup, including any concurrent committed writes.
            if let Err(e) = db.execute("VACUUM INTO ?1", [backup.to_string_lossy().as_ref()])
                && !backup.exists()
            {
                return Err(format!("Could not back up progression: {e}"));
            }
        }
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).map_err(|e| e.to_string())?;
        let version: i64 = tx.query_row("SELECT version FROM progression_meta WHERE id=1", [], |r| r.get(0)).map_err(|e| e.to_string())?;
        if version == 1 {
            tx.execute_batch("CREATE TABLE bestiary_legacy (biome TEXT NOT NULL, enemy TEXT NOT NULL, kills INTEGER NOT NULL CHECK(kills>=0), PRIMARY KEY(biome,enemy));
                INSERT INTO bestiary_legacy SELECT biome,enemy,kills FROM enemy_kills;
                CREATE TABLE defeat_events (event TEXT PRIMARY KEY, instance TEXT NOT NULL UNIQUE, biome TEXT NOT NULL, enemy TEXT NOT NULL, actor TEXT, occurred_at INTEGER NOT NULL, recorded_at INTEGER NOT NULL, counted INTEGER NOT NULL, schema_version INTEGER NOT NULL DEFAULT 1);
                CREATE TABLE defeat_aliases (event TEXT PRIMARY KEY, instance TEXT NOT NULL);
                CREATE TABLE bestiary_actors (id TEXT PRIMARY KEY, label TEXT NOT NULL);
                CREATE TABLE bestiary_seen (biome TEXT NOT NULL, enemy TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY(biome,enemy));
                INSERT INTO bestiary_seen SELECT biome,enemy,0 FROM enemy_kills WHERE kills>0;
                CREATE TRIGGER progression_insert_guard BEFORE INSERT ON enemy_kills WHEN NEW.kills != COALESCE((SELECT kills FROM bestiary_legacy WHERE biome=NEW.biome AND enemy=NEW.enemy),0)+(SELECT COUNT(*) FROM defeat_events WHERE biome=NEW.biome AND enemy=NEW.enemy AND counted=1) BEGIN SELECT RAISE(ABORT,'Outdated progression writer'); END;
                CREATE TRIGGER progression_update_guard BEFORE UPDATE ON enemy_kills WHEN NEW.kills != COALESCE((SELECT kills FROM bestiary_legacy WHERE biome=NEW.biome AND enemy=NEW.enemy),0)+(SELECT COUNT(*) FROM defeat_events WHERE biome=NEW.biome AND enemy=NEW.enemy AND counted=1) BEGIN SELECT RAISE(ABORT,'Outdated progression writer'); END;
                CREATE TRIGGER progression_delete_guard BEFORE DELETE ON enemy_kills WHEN EXISTS(SELECT 1 FROM bestiary_legacy WHERE biome=OLD.biome AND enemy=OLD.enemy AND kills>0) OR EXISTS(SELECT 1 FROM defeat_events WHERE biome=OLD.biome AND enemy=OLD.enemy AND counted=1) BEGIN SELECT RAISE(ABORT,'Outdated progression reset'); END;
                UPDATE progression_meta SET version=2 WHERE id=1;").map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())?;
    }
    if version < 3 {
        migrate_roster(&mut db, home)?;
    }
    Ok(db)
}
/// One-time identity migration, including the event ledger and read markers.
/// Temporary names prevent collisions when an old ID is reused by another slot.
fn migrate_roster(db: &mut Connection, home: &Path) -> Result<(), String> {
    let backup = home.join("metaprogression-roster-v1-backup.sqlite3");
    if !backup.exists()
        && let Err(e) = db.execute("VACUUM INTO ?1", [backup.to_string_lossy().as_ref()])
        && !backup.exists()
    {
        return Err(format!("Could not back up roster progression: {e}"));
    }
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).map_err(|e| e.to_string())?;
    let version: i64 = tx.query_row("SELECT version FROM progression_meta WHERE id=1", [], |r| r.get(0)).map_err(|e| e.to_string())?;
    if version == 2 {
        let mappings: BTreeMap<String, BTreeMap<String, String>> =
            serde_json::from_str(include_str!("../../../assets/combat/roster_revision_2_map.json")).map_err(|e| e.to_string())?;
        let guards: Vec<String> = {
            let mut statement = tx.prepare("SELECT sql FROM sqlite_master WHERE type='trigger' AND name IN ('progression_insert_guard','progression_update_guard','progression_delete_guard')").map_err(|e|e.to_string())?;
            statement.query_map([], |r| r.get(0)).map_err(|e| e.to_string())?.collect::<Result<_, _>>().map_err(|e| e.to_string())?
        };
        tx.execute_batch(
            "DROP TRIGGER progression_insert_guard; DROP TRIGGER progression_update_guard; DROP TRIGGER progression_delete_guard;",
        )
        .map_err(|e| e.to_string())?;
        for table in ["enemy_kills", "bestiary_legacy", "defeat_events", "bestiary_seen"] {
            for (biome, entries) in &mappings {
                for old in entries.keys() {
                    tx.execute(
                        &format!("UPDATE {table} SET enemy=?3 WHERE biome=?1 AND enemy=?2"),
                        params![biome, old, format!("__roster_v2__:{old}")],
                    )
                    .map_err(|e| e.to_string())?;
                }
                for (old, new) in entries {
                    tx.execute(
                        &format!("UPDATE {table} SET enemy=?3 WHERE biome=?1 AND enemy=?2"),
                        params![biome, format!("__roster_v2__:{old}"), new],
                    )
                    .map_err(|e| e.to_string())?;
                }
            }
        }
        for sql in guards {
            tx.execute_batch(&sql).map_err(|e| e.to_string())?;
        }
        tx.execute("UPDATE progression_meta SET version=3 WHERE id=1", []).map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())
}

fn valid(k: &Defeat) -> bool {
    static ENEMIES: LazyLock<serde_json::Value> =
        LazyLock::new(|| serde_json::from_str(include_str!("../../../assets/combat/enemies.json")).unwrap());
    static ACTORS: LazyLock<serde_json::Value> =
        LazyLock::new(|| serde_json::from_str(include_str!("../../../assets/roster.json")).unwrap());
    !k.event.is_empty()
        && !k.instance.is_empty()
        && k.occurred_at > 0
        && k.occurred_at <= now().saturating_add(300_000)
        && ENEMIES[&k.biome].as_array().is_some_and(|es| es.iter().any(|e| e["id"].as_str() == Some(&k.enemy)))
        && k.actor.as_ref().is_none_or(|a| ACTORS["characters"].get(a).is_some())
}
pub fn record_defeat(home: &Path, k: &Defeat) -> Result<bool, String> {
    if !valid(k) {
        return Err("Invalid defeat identity, creature, actor or timestamp".into());
    }
    let mut db = open(home)?;
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).map_err(|e| e.to_string())?;
    let prior = tx
        .query_row(
            "SELECT instance,biome,enemy,actor,occurred_at FROM defeat_events WHERE event=?1 OR instance=?2 OR instance=(SELECT instance FROM defeat_aliases WHERE event=?1) ORDER BY event=?1 DESC, instance=?2 ASC",
            params![k.event, k.instance],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, Option<String>>(3)?,
                    r.get::<_, u64>(4)?,
                ))
            },
        )
        .optional()
        .map_err(|e| e.to_string())?;
    if let Some(p) = prior {
        if p != (k.instance.clone(), k.biome.clone(), k.enemy.clone(), k.actor.clone(), k.occurred_at) {
            return Err("Conflicting defeat identity reuse".into());
        }
        tx.execute("INSERT OR IGNORE INTO defeat_aliases VALUES(?1,?2)", params![k.event, k.instance]).map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())?;
        return Ok(false);
    }
    let reset_at: u64 = tx.query_row("SELECT reset_at FROM progression_meta WHERE id=1", [], |r| r.get(0)).map_err(|e| e.to_string())?;
    let fresh = tx.execute("INSERT OR IGNORE INTO combat_receipts VALUES(?1)", [&k.event]).map_err(|e| e.to_string())? > 0;
    let counted = fresh && k.occurred_at > reset_at;
    tx.execute(
        "INSERT INTO defeat_events(event,instance,biome,enemy,actor,occurred_at,recorded_at,counted) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
        params![k.event, k.instance, k.biome, k.enemy, k.actor, k.occurred_at, now(), counted],
    )
    .map_err(|e| e.to_string())?;
    if let Some(actor) = &k.actor {
        tx.execute(
            "INSERT INTO bestiary_actors VALUES(?1,?2) ON CONFLICT(id) DO UPDATE SET label=excluded.label",
            params![actor, k.actor_label.as_deref().unwrap_or(actor)],
        )
        .map_err(|e| e.to_string())?;
    }
    if counted {
        tx.execute(
            "INSERT INTO enemy_kills VALUES(?1,?2,COALESCE((SELECT kills FROM bestiary_legacy WHERE biome=?1 AND enemy=?2),0)+(SELECT COUNT(*) FROM defeat_events WHERE biome=?1 AND enemy=?2 AND counted=1)) ON CONFLICT(biome,enemy) DO UPDATE SET kills=excluded.kills",
            params![k.biome, k.enemy],
        )
        .map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(counted)
}
pub fn snapshot(home: &Path) -> Result<Snapshot, String> {
    if !home.join("metaprogression.sqlite3").exists() {
        return Ok(Snapshot::default());
    }
    let mut db = open(home)?;
    let tx = db.transaction().map_err(|e| e.to_string())?;
    let mut out = Snapshot::default();
    {
        let mut stmt=tx.prepare("SELECT k.biome,k.enemy,k.kills,COALESCE(l.kills,0),s.at IS NULL FROM enemy_kills k LEFT JOIN bestiary_legacy l USING(biome,enemy) LEFT JOIN bestiary_seen s USING(biome,enemy)").map_err(|e|e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    (r.get::<_, String>(0)?, r.get::<_, String>(1)?),
                    Progress { total: r.get(2)?, legacy: r.get(3)?, unattributed: r.get(3)?, new: r.get(4)?, ..Default::default() },
                ))
            })
            .map_err(|e| e.to_string())?;
        for row in rows {
            let (key, p) = row.map_err(|e| e.to_string())?;
            out.creatures.insert(key, p);
        }
    }
    {
        let mut stmt = tx
            .prepare("SELECT biome,enemy,actor,occurred_at FROM defeat_events WHERE counted=1 ORDER BY occurred_at,event")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, u64>(3)?)))
            .map_err(|e| e.to_string())?;
        for row in rows {
            let (b, e, a, at) = row.map_err(|e| e.to_string())?;
            let p = out.creatures.entry((b, e)).or_default();
            if p.legacy == 0 && p.first_at.is_none() {
                p.first_at = Some(at);
                p.first_actor = a.clone();
            }
            if let Some(a) = a {
                *p.slayers.entry(a).or_default() += 1;
            } else {
                p.unattributed += 1;
            }
        }
    }
    {
        let mut stmt = tx.prepare("SELECT id,label FROM bestiary_actors").map_err(|e| e.to_string())?;
        out.actors = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(|e| e.to_string())?
            .collect::<Result<_, _>>()
            .map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(out)
}
pub fn counts(home: &Path) -> Result<Counts, String> {
    Ok(snapshot(home)?.creatures.into_iter().map(|(k, p)| (k, p.total)).collect())
}
pub fn mark_seen(home: &Path, biome: &str, enemy: &str) -> Result<(), String> {
    let db = open(home)?;
    db.execute("INSERT INTO bestiary_seen SELECT biome,enemy,?3 FROM enemy_kills WHERE biome=?1 AND enemy=?2 AND kills>0 ON CONFLICT(biome,enemy) DO UPDATE SET at=MAX(at,excluded.at)",params![biome,enemy,now()]).map_err(|e|e.to_string())?;
    Ok(())
}
/// Existing explicit reset also resets discovery; receipts and ledger remain to prevent replay.
pub fn reset(home: &Path, at: u64) -> Result<(), String> {
    let mut db = open(home)?;
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).map_err(|e| e.to_string())?;
    tx.execute_batch(
        "UPDATE defeat_events SET counted=0; DELETE FROM bestiary_legacy; DELETE FROM enemy_kills; DELETE FROM bestiary_seen;",
    )
    .map_err(|e| e.to_string())?;
    tx.execute("UPDATE progression_meta SET reset_at=MAX(reset_at,?1) WHERE id=1", [at]).map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    struct Home(std::path::PathBuf);
    impl Home {
        fn new() -> Self {
            static SEQ: AtomicU64 = AtomicU64::new(0);
            Self(std::env::temp_dir().join(format!("bestiary-ledger-{}-{}", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed))))
        }
    }
    impl Drop for Home {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn kill(id: &str, at: u64) -> Defeat {
        Defeat {
            event: id.into(),
            instance: format!("life-{id}"),
            biome: "forest".into(),
            enemy: "mossback_beetle".into(),
            actor: Some("mina".into()),
            actor_label: Some("Mina".into()),
            occurred_at: at,
        }
    }
    fn progress(h: &Home) -> Progress {
        snapshot(&h.0).unwrap().creatures[&("forest".into(), "mossback_beetle".into())].clone()
    }
    #[test]
    fn roster_revision_migrates_all_slots_ledger_and_seen_once() {
        let h = Home::new();
        let db = open(&h.0).unwrap();
        let mappings: BTreeMap<String, BTreeMap<String, String>> =
            serde_json::from_str(include_str!("../../../assets/combat/roster_revision_2_map.json")).unwrap();
        let mut expected = BTreeMap::new();
        let mut n = 0u64;
        for (biome, entries) in &mappings {
            for (old, new) in entries {
                n += 1;
                db.execute("INSERT INTO bestiary_legacy VALUES(?1,?2,?3)", params![biome, old, n]).unwrap();
                db.execute("INSERT INTO defeat_events VALUES(?1,?1,?2,?3,'mina',100,100,1,1)", params![format!("event-{n}"), biome, old])
                    .unwrap();
                db.execute("INSERT INTO enemy_kills VALUES(?1,?2,?3)", params![biome, old, n + 1]).unwrap();
                db.execute("INSERT INTO bestiary_seen VALUES(?1,?2,200)", params![biome, old]).unwrap();
                expected.insert((biome.clone(), new.clone()), n + 1);
            }
        }
        db.execute("UPDATE progression_meta SET version=2", []).unwrap();
        drop(db);
        // The fixture represents a pre-upgrade database; discard its earlier empty backup.
        std::fs::remove_file(h.0.join("metaprogression-roster-v1-backup.sqlite3")).unwrap();
        let first = snapshot(&h.0).unwrap();
        assert_eq!(first.creatures.len(), 420);
        for (key, total) in &expected {
            let p = &first.creatures[key];
            assert_eq!(p.total, *total);
            assert_eq!(p.legacy, total - 1);
            assert_eq!(p.slayers["mina"], 1);
            assert!(!p.new);
        }
        assert_eq!(counts(&h.0).unwrap(), expected);
        assert_eq!(counts(&h.0).unwrap(), expected, "reopening must not apply aliases twice");
        let backup = Connection::open(h.0.join("metaprogression-roster-v1-backup.sqlite3")).unwrap();
        assert_eq!(backup.query_row("SELECT version FROM progression_meta", [], |r| r.get::<_, u64>(0)).unwrap(), 2);
        assert_eq!(backup.query_row("SELECT COUNT(*) FROM defeat_events", [], |r| r.get::<_, u64>(0)).unwrap(), 420);
        let db = open(&h.0).unwrap();
        assert!(db.execute("UPDATE enemy_kills SET kills=kills+1", []).is_err());
        reset(&h.0, 300).unwrap();
        assert!(counts(&h.0).unwrap().is_empty());
    }

    #[test]
    fn retries_life_identity_conflicts_and_reset() {
        let h = Home::new();
        let k = kill("one", 100);
        assert!(record_defeat(&h.0, &k).unwrap());
        assert!(!record_defeat(&h.0, &k).unwrap());
        assert!(!record_defeat(&h.0, &Defeat { event: "alias".into(), ..k.clone() }).unwrap());
        assert!(record_defeat(&h.0, &Defeat { actor: None, ..k.clone() }).is_err());
        assert!(record_defeat(&h.0, &Defeat { event: "alias".into(), ..kill("different-life", 100) }).is_err());
        assert_eq!(progress(&h).total, 1);
        assert!(progress(&h).new);
        mark_seen(&h.0, "forest", "mossback_beetle").unwrap();
        assert!(!progress(&h).new);
        reset(&h.0, 200).unwrap();
        assert!(counts(&h.0).unwrap().is_empty());
        assert!(!record_defeat(&h.0, &k).unwrap());
        assert!(!record_defeat(&h.0, &kill("late", 199)).unwrap());
        assert!(record_defeat(&h.0, &kill("next", 201)).unwrap());
        assert_eq!(progress(&h).total, 1);
        assert!(progress(&h).new);
    }
    #[test]
    fn migration_preserves_legacy_and_never_invents_first_ever() {
        let h = Home::new();
        std::fs::create_dir_all(&h.0).unwrap();
        let db = Connection::open(h.0.join("metaprogression.sqlite3")).unwrap();
        db.execute_batch("CREATE TABLE enemy_kills(biome TEXT,enemy TEXT,kills INTEGER,PRIMARY KEY(biome,enemy));INSERT INTO enemy_kills VALUES('forest','mossback_beetle',9);").unwrap();
        drop(db);
        let p = progress(&h);
        assert_eq!(p.total, 9);
        assert_eq!(p.unattributed, 9);
        assert!(!p.new);
        assert!(p.first_at.is_none());
        assert!(h.0.join("metaprogression-v1-backup.sqlite3").exists());
        let backup = Connection::open(h.0.join("metaprogression-v1-backup.sqlite3")).unwrap();
        assert_eq!(backup.query_row("SELECT kills FROM enemy_kills", [], |r| r.get::<_, u64>(0)).unwrap(), 9);
        let old_writer = Connection::open(h.0.join("metaprogression.sqlite3")).unwrap();
        assert!(old_writer.execute("UPDATE enemy_kills SET kills=kills+1", []).is_err());
        assert!(old_writer.execute("DELETE FROM enemy_kills", []).is_err());
        record_defeat(&h.0, &kill("new", 200)).unwrap();
        let p = progress(&h);
        assert_eq!(p.total, 10);
        assert_eq!(p.legacy, 9);
        assert_eq!(p.slayers["mina"], 1);
        assert!(p.first_at.is_none());
        assert_eq!(progress(&h).total, 10);
    }
    #[test]
    fn chronological_first_and_unattributed_are_consistent() {
        let h = Home::new();
        record_defeat(&h.0, &kill("later", 200)).unwrap();
        record_defeat(&h.0, &Defeat { actor: None, ..kill("earlier", 100) }).unwrap();
        let p = progress(&h);
        assert_eq!(p.first_at, Some(100));
        assert_eq!(p.first_actor, None);
        assert_eq!(p.total, p.unattributed + p.slayers.values().sum::<u64>());
    }
    #[test]
    fn concurrent_writers_share_one_defeat_and_one_migration() {
        let h = Home::new();
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(4));
        let jobs: Vec<_> = (0..4)
            .map(|_| {
                let home = h.0.clone();
                let barrier = barrier.clone();
                std::thread::spawn(move || {
                    barrier.wait();
                    record_defeat(&home, &kill("one", 100))
                })
            })
            .collect();
        let results: Vec<_> = jobs.into_iter().map(|j| j.join().unwrap().unwrap()).collect();
        assert_eq!(results.iter().filter(|x| **x).count(), 1);
        assert_eq!(progress(&h).total, 1);
    }
    #[test]
    fn unknown_identity_rejected_and_unseen_silhouette_stays_unseen() {
        let h = Home::new();
        mark_seen(&h.0, "forest", "mossback_beetle").unwrap();
        assert!(record_defeat(&h.0, &Defeat { enemy: "not-real".into(), ..kill("bad", 100) }).is_err());
        record_defeat(&h.0, &kill("one", 100)).unwrap();
        assert!(progress(&h).new);
    }
}
