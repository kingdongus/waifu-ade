//! Per-character entries. Independent files allow concurrent session proposals;
//! revision checks protect user edits, approvals and deletion from stale editors.
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    pub terminal: String,
    pub spawn: String,
    pub project: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Memory {
    pub version: u32,
    pub id: String,
    pub character: String,
    pub revision: u64,
    #[serde(default)]
    pub title: String,
    pub body: String,
    pub project: Option<String>,
    pub status: String,
    pub author: String,
    #[serde(default)]
    pub created: u64,
    #[serde(default)]
    pub updated: u64,
    pub source: Option<Source>,
}
fn key(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 101
        && s.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        && s.as_bytes()[0] != b'-'
}
fn folder(home: &Path, character: &str) -> Result<PathBuf, String> {
    if !key(character) {
        return Err("Invalid waifu identity".into());
    }
    Ok(home.join("memories").join(character))
}
fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() as u64
}
pub fn draft(character: &str) -> Memory {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let time = now();
    Memory {
        version: 1,
        id: format!("user-{}-{}-{}", time, std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed)),
        character: character.into(),
        revision: 0,
        title: String::new(),
        body: String::new(),
        project: None,
        status: "approved".into(),
        author: "user".into(),
        created: time,
        updated: time,
        source: None,
    }
}
fn validate(m: &Memory, strict_title: bool) -> Result<(), String> {
    if m.version != 1
        || !key(&m.id)
        || !key(&m.character)
        || m.revision == 0
        || !["approved", "proposed"].contains(&m.status.as_str())
        || !["user", "agent"].contains(&m.author.as_str())
    {
        return Err("Invalid memory metadata".into());
    }
    if (strict_title && m.title.trim().is_empty())
        || m.title.encode_utf16().count() > 160
        || m.body.trim().is_empty()
        || m.body.encode_utf16().count() > 6000
    {
        return Err("Enter a title (up to 160 characters) and a takeaway (up to 6000).".into());
    }
    if m.project.as_ref().is_some_and(|p| !Path::new(p).is_absolute()) {
        return Err("Choose an absolute project path, or leave blank for general memory.".into());
    }
    Ok(())
}
pub fn read(home: &Path, character: &str) -> Result<Vec<Memory>, String> {
    let dir = folder(home, character)?;
    let entries = match fs::read_dir(&dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e.to_string()),
    };
    let mut out = vec![];
    for entry in entries {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        let m: Memory = serde_json::from_str(&fs::read_to_string(&path).map_err(|e| e.to_string())?)
            .map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
        validate(&m, false)?;
        if m.character != character || path.file_stem().and_then(|s| s.to_str()) != Some(m.id.as_str()) {
            return Err("Memory identity mismatch".into());
        }
        out.push(m);
    }
    out.sort_by(|a, b| b.updated.cmp(&a.updated).then(a.id.cmp(&b.id)));
    Ok(out)
}
struct Lock(PathBuf);
impl Drop for Lock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
fn locked(home: &Path, m: &Memory) -> Result<(PathBuf, Lock), String> {
    if !key(&m.id) {
        return Err("Invalid memory identity".into());
    }
    let dir = folder(home, &m.character)?;
    // Only the user's account reads what the waifus remember.
    std::os::unix::fs::DirBuilderExt::mode(fs::DirBuilder::new().recursive(true), 0o700).create(&dir).map_err(|e| e.to_string())?;
    // A folder made before kept the default mode.
    for d in [dir.parent().unwrap_or(&dir), dir.as_path()] {
        let _ = fs::set_permissions(d, std::os::unix::fs::PermissionsExt::from_mode(0o700));
    }
    let lock = dir.join(format!("{}.lock", m.id));
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&lock)
        .map_err(|_| "This memory is being edited. Refresh and retry.".to_string())?;
    let guard = Lock(lock);
    let path = dir.join(format!("{}.json", m.id));
    match fs::read_to_string(&path) {
        Ok(text) => {
            let before: Memory = serde_json::from_str(&text).map_err(|e| e.to_string())?;
            validate(&before, false)?;
            if before.revision != m.revision {
                return Err("This memory changed. Refresh before editing again.".into());
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && m.revision == 0 => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err("This memory was removed. Refresh the notebook.".into()),
        Err(e) => return Err(e.to_string()),
    };
    Ok((path, guard))
}
pub fn save(home: &Path, m: &Memory) -> Result<Memory, String> {
    let (path, _guard) = locked(home, m)?;
    let mut next = m.clone();
    next.revision += 1;
    next.updated = now();
    if let Some(p) = &next.project {
        next.project = Some(crate::key_items::canonical_project(p));
    }
    validate(&next, true)?;
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    let result = (|| {
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&tmp).map_err(|e| e.to_string())?;
        file.write_all(serde_json::to_string_pretty(&next).map_err(|e| e.to_string())?.as_bytes()).map_err(|e| e.to_string())?;
        file.sync_all().map_err(|e| e.to_string())?;
        fs::rename(&tmp, &path).map_err(|e| e.to_string())
    })();
    let _ = fs::remove_file(tmp);
    result?;
    Ok(next)
}
pub fn delete(home: &Path, m: &Memory) -> Result<(), String> {
    let (path, _guard) = locked(home, m)?;
    fs::remove_file(path).map_err(|e| e.to_string())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn absent_metadata_is_read_without_inventing_or_persisting_values() {
        let home = std::env::temp_dir().join(format!("memory-metadata-{}-{}", now(), std::process::id()));
        let mut m = draft("miso");
        m.body = "A useful takeaway".into();
        m.revision = 1;
        let mut value = serde_json::to_value(&m).unwrap();
        for field in ["title", "created", "updated"] {
            value.as_object_mut().unwrap().remove(field);
        }
        let dir = folder(&home, "miso").unwrap();
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("{}.json", m.id));
        let original = serde_json::to_string(&value).unwrap();
        fs::write(&path, &original).unwrap();
        let read = read(&home, "miso").unwrap();
        assert_eq!(read[0].title, "");
        assert_eq!((read[0].created, read[0].updated), (0, 0));
        assert_eq!(fs::read_to_string(path).unwrap(), original);
        fs::remove_dir_all(home).unwrap();
    }
    #[test]
    fn stale_edits_and_deleted_entries_cannot_overwrite_user_work() {
        let home = std::env::temp_dir().join(format!("memory-test-{}-{}", now(), std::process::id()));
        let mut m = draft("miso");
        m.title = "Learned".into();
        m.body = "Evidence".into();
        let first = save(&home, &m).unwrap();
        let mut edited = first.clone();
        edited.body = "User correction".into();
        let second = save(&home, &edited).unwrap();
        assert!(save(&home, &first).is_err());
        assert!(delete(&home, &first).is_err());
        assert_eq!(read(&home, "miso").unwrap()[0].body, "User correction");
        delete(&home, &second).unwrap();
        assert!(save(&home, &second).is_err());
        assert!(read(&home, "../x").is_err());
        fs::remove_dir_all(home).unwrap();
    }
}
