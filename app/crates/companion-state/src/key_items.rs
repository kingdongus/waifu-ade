//! Item-first library, with optional project scopes or the universal global scope.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyItem {
    pub id: String,
    pub title: String,
    pub body: String,
    pub kind: String,
    pub global: bool,
    pub projects: Vec<String>,
    pub source: Option<String>,
    #[serde(flatten)]
    pub artwork: Artwork,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Artwork {
    #[serde(default, rename = "artifactId", skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, rename = "artifactCatalogVersion", skip_serializing_if = "Option::is_none")]
    pub version: Option<u32>,
    #[serde(default, rename = "artifactAssignment", skip_serializing_if = "Option::is_none")]
    pub assignment: Option<String>,
}
#[derive(Deserialize)]
pub struct Artifact {
    pub id: String,
    pub name: String,
}
pub fn artifacts() -> &'static [Artifact] {
    static DATA: std::sync::LazyLock<Vec<Artifact>> = std::sync::LazyLock::new(|| {
        #[derive(Deserialize)]
        struct Catalog {
            artifacts: Vec<Artifact>,
        }
        serde_json::from_str::<Catalog>(include_str!("../../../assets/ui/key_items/artifact_catalog.json"))
            .expect("artifact catalogue")
            .artifacts
    });
    &DATA
}
fn allocate(items: &mut [KeyItem]) -> bool {
    let mut counts: BTreeMap<String, usize> = artifacts().iter().map(|a| (a.id.clone(), 0)).collect();
    for item in items.iter() {
        if let Some(n) = item.artwork.id.as_ref().and_then(|id| counts.get_mut(id)) {
            *n += 1;
        }
    }
    let mut changed = false;
    // Stable across imported library order as well as subsequent filtering/sorting.
    let mut indices: Vec<_> = (0..items.len()).filter(|i| items[*i].artwork.id.is_none()).collect();
    indices.sort_by(|a, b| items[*a].id.cmp(&items[*b].id));
    for i in indices {
        let min = *counts.values().min().unwrap();
        let choices: Vec<_> = counts.iter().filter(|(_, n)| **n == min).map(|(id, _)| id.clone()).collect();
        let hash = items[i].id.encode_utf16().fold(2166136261u32, |h, c| (h ^ c as u32).wrapping_mul(16777619));
        let id = choices[hash as usize % choices.len()].clone();
        *counts.get_mut(&id).unwrap() += 1;
        items[i].artwork = Artwork { id: Some(id), version: Some(1), assignment: Some("auto".into()) };
        changed = true;
    }
    changed
}
impl KeyItem {
    pub fn applies_to(&self, project: &str) -> bool {
        self.global || (!project.is_empty() && self.projects.iter().any(|p| canonical_project(p) == canonical_project(project)))
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingScopes {
    pub global: u64,
    pub projects: BTreeMap<String, u64>,
}
impl PendingScopes {
    pub fn applies_to(&self, project: &str, since: u64) -> bool {
        self.global > since || self.projects.get(&canonical_project(project)).is_some_and(|r| *r > since)
    }
    pub fn is_empty_since(&self, since: u64) -> bool {
        self.global <= since && self.projects.values().all(|r| *r <= since)
    }
    fn changed(&mut self, before: &[KeyItem], after: &[KeyItem], revision: u64) {
        for item in before.iter().chain(after) {
            let a = before.iter().find(|i| i.id == item.id);
            let b = after.iter().find(|i| i.id == item.id);
            if a.zip(b).is_some_and(|(a, b)| {
                a.id == b.id
                    && a.title == b.title
                    && a.body == b.body
                    && a.kind == b.kind
                    && a.global == b.global
                    && a.projects == b.projects
                    && a.source == b.source
            }) {
                continue;
            }
            if item.global {
                self.global = revision;
            } else {
                for p in &item.projects {
                    self.projects.insert(canonical_project(p), revision);
                }
            }
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Inventory {
    pub version: u32,
    pub revision: u64,
    pub broadcast_revision: u64,
    pub items: Vec<KeyItem>,
    #[serde(default)]
    pub pending_scopes: Option<PendingScopes>,
}
impl Default for Inventory {
    fn default() -> Self {
        Self { version: 2, revision: 0, broadcast_revision: 0, items: vec![], pending_scopes: Some(PendingScopes::default()) }
    }
}
impl Inventory {
    pub fn applicable_titles(&self, project: &str) -> Vec<String> {
        self.items.iter().filter(|i| i.applies_to(project)).map(|i| i.title.clone()).collect()
    }
    pub fn pending(&self) -> PendingScopes {
        // One conservative catch-up for pre-history pending edits: their old
        // scopes (especially deleted global items) cannot be reconstructed.
        self.pending_scopes.clone().unwrap_or_else(|| PendingScopes {
            global: if self.revision > self.broadcast_revision { self.revision } else { 0 },
            projects: BTreeMap::new(),
        })
    }
}
pub fn canonical_project(project: &str) -> String {
    fs::canonicalize(project).unwrap_or_else(|_| PathBuf::from(project)).to_string_lossy().into_owned()
}
pub fn path(home: &Path) -> PathBuf {
    home.join("key-items/library.json")
}
struct Lock(PathBuf);
impl Drop for Lock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
fn lock(home: &Path) -> Result<Lock, String> {
    let p = path(home).with_extension("lock");
    fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
    if fs::metadata(&p).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age.as_secs() > 30) {
        let _ = fs::remove_file(&p);
    }
    fs::OpenOptions::new().write(true).create_new(true).open(&p).map_err(|_| "Key Items are being saved elsewhere. Retry.".to_string())?;
    Ok(Lock(p))
}
fn write(home: &Path, data: &Inventory) -> Result<(), String> {
    use std::io::Write;
    let p = path(home);
    let tmp = p.with_extension(format!("{}.tmp", std::process::id()));
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let result = (|| {
        options.open(&tmp).and_then(|mut f| f.write_all(&serde_json::to_vec_pretty(data)?)).map_err(|e| e.to_string())?;
        fs::rename(&tmp, &p).map_err(|e| e.to_string())
    })();
    let _ = fs::remove_file(tmp);
    result
}
fn saved(home: &Path) -> Result<Option<Inventory>, String> {
    match fs::read_to_string(path(home)) {
        Ok(s) => {
            let data = serde_json::from_str(&s).map_err(|e| e.to_string())?;
            validate(&data, false)?;
            Ok(Some(data))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}
pub fn read(home: &Path, _project: &str) -> Result<Inventory, String> {
    if let Some(data) = saved(home)?
        && data.items.iter().all(|i| i.artwork.id.is_some())
    {
        return Ok(data);
    }
    let _lock = lock(home)?;
    if let Some(mut data) = saved(home)? {
        if allocate(&mut data.items) {
            write(home, &data)?;
        }
        return Ok(data);
    }
    let mut data = Inventory::default();
    let mut files: Vec<_> =
        fs::read_dir(home.join("key-items")).map_err(|e| e.to_string())?.collect::<Result<_, _>>().map_err(|e| e.to_string())?;
    files.sort_by_key(|f| f.file_name());
    for file in files {
        let name = file.file_name().to_string_lossy().into_owned();
        if name.len() != 69
            || !name.ends_with(".json")
            || !name.as_bytes()[..64].iter().copied().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        {
            continue;
        }
        let mut old: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(file.path()).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        let project = old["project"].as_str().ok_or("Invalid legacy project inventory")?.to_string();
        if name != format!("{:x}.json", Sha256::digest(project.as_bytes())) {
            return Err("Invalid legacy project inventory".into());
        }
        for item in old["items"].as_array_mut().ok_or("Invalid legacy items")? {
            let shared = item["shared"].as_bool().ok_or("Invalid legacy scope")?;
            item["global"] = false.into();
            item["projects"] = serde_json::json!(if shared { vec![canonical_project(&project)] } else { vec![] });
            let mut item: KeyItem = serde_json::from_value(item.clone()).map_err(|e| e.to_string())?;
            if data.items.iter().any(|i| i.id == item.id) {
                item.id = format!("{}:{}", &name[..64], item.id);
            }
            data.items.push(item);
        }
    }
    let instructions = match fs::read_to_string(home.join("instructions.md")) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.to_string()),
    };
    let mut chunk = String::new();
    let mut size = 0;
    let mut index = 0;
    let add = |chunk: &mut String, index: &mut usize, data: &mut Inventory| {
        if !chunk.trim().is_empty() {
            data.items.push(KeyItem {
                id: format!("legacy-global-instructions-{index}"),
                title: if *index == 0 {
                    "Migrated global instructions".into()
                } else {
                    format!("Migrated global instructions · {}", *index + 1)
                },
                body: chunk.clone(),
                kind: "note".into(),
                global: true,
                projects: vec![],
                source: Some("instructions.md".into()),
                artwork: Default::default(),
            });
            *index += 1;
        }
        chunk.clear();
    };
    for c in instructions.chars() {
        if size + c.len_utf16() > 8000 {
            add(&mut chunk, &mut index, &mut data);
            size = 0;
        }
        chunk.push(c);
        size += c.len_utf16();
    }
    add(&mut chunk, &mut index, &mut data);
    if !data.items.is_empty() {
        data.revision = 1;
        data.pending_scopes.as_mut().unwrap().changed(&[], &data.items, 1);
    }
    allocate(&mut data.items);
    validate(&data, false)?;
    write(home, &data)?;
    Ok(data)
}
pub fn projects(home: &Path) -> Vec<String> {
    let mut out: Vec<_> = read(home, "").map(|v| v.items.into_iter().flat_map(|i| i.projects).collect()).unwrap_or_default();
    out.sort();
    out.dedup();
    out
}
fn validate(value: &Inventory, strict_title: bool) -> Result<(), String> {
    if value.version != 2 || value.broadcast_revision > value.revision {
        return Err("Invalid key item library".into());
    }
    if value.pending_scopes.as_ref().is_some_and(|p| {
        p.global > value.revision || p.projects.iter().any(|(path, r)| !Path::new(path).is_absolute() || *r == 0 || *r > value.revision)
    }) {
        return Err("Invalid pending key item scopes".into());
    }
    let mut ids = std::collections::HashSet::new();
    for i in &value.items {
        if i.id.is_empty()
            || !ids.insert(&i.id)
            || (strict_title && i.title.trim().is_empty())
            || i.title.chars().count() > 120
            || i.body.trim().is_empty()
            || i.body.encode_utf16().count() > 8000
            || !matches!(i.kind.as_str(), "note" | "message" | "file")
        {
            return Err("Invalid Key Item. Add a title (1–120 characters) and content (1–8,000).".into());
        }
        let unique: std::collections::HashSet<_> = i.projects.iter().collect();
        if (i.global && !i.projects.is_empty())
            || unique.len() != i.projects.len()
            || i.projects.iter().any(|p| !Path::new(p).is_absolute())
        {
            return Err("Choose global OR project scopes.".into());
        }
    }
    Ok(())
}
pub fn save(home: &Path, value: &Inventory) -> Result<Inventory, String> {
    validate(value, true)?;
    read(home, "")?;
    let _lock = lock(home)?;
    let old = saved(home)?.ok_or("Missing library")?;
    if old.revision != value.revision {
        return Err("Key Items changed elsewhere. Refresh before saving; your draft is still here.".into());
    }
    let mut next = value.clone();
    next.revision = old.revision;
    commit(home, &old, next)
}
/// Writes `next` as the revision after `old` (the caller holds the lock): artwork kept or
/// allotted, and every scope the change touches pending a broadcast.
fn commit(home: &Path, old: &Inventory, mut next: Inventory) -> Result<Inventory, String> {
    for item in &mut next.items {
        if item.artwork.id.is_none()
            && let Some(prior) = old.items.iter().find(|i| i.id == item.id)
        {
            item.artwork = prior.artwork.clone();
        }
    }
    allocate(&mut next.items);
    next.revision = old.revision + 1;
    next.broadcast_revision = old.broadcast_revision;
    let mut pending = old.pending();
    pending.changed(&old.items, &next.items, next.revision);
    next.pending_scopes = Some(pending);
    write(home, &next)?;
    Ok(next)
}

/// A change to the library that a companion asked for and the user has not decided on
/// (`src/key-items.ts` writes them). They live in a file of their own: nothing in it reaches a
/// session's prompt, whatever reads the library.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Submission {
    pub id: String,
    #[serde(default)]
    pub ts: u64,
    /// `create`, `edit` or `delete`.
    pub action: String,
    /// The item to edit or delete.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    /// The fields to create the item with, or to change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub patch: Option<Patch>,
    #[serde(default)]
    pub title: String,
    pub by: Submitter,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Patch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub global: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub projects: Option<Vec<String>>,
    /// Absent: unchanged. Null: cleared.
    #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
    pub source: Option<Option<String>>,
}
fn present<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Option<String>>, D::Error> {
    Option::<String>::deserialize(d).map(Some)
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Submitter {
    #[serde(default)]
    pub terminal: String,
    #[serde(default)]
    pub spawn: String,
    #[serde(default)]
    pub character: String,
    #[serde(default)]
    pub project: Option<String>,
}
#[derive(Serialize, Deserialize)]
struct Submissions {
    version: u32,
    submissions: Vec<Submission>,
}
fn submissions_path(home: &Path) -> PathBuf {
    home.join("key-items/submissions.json")
}
/// The submissions awaiting the user's decision, oldest first.
pub fn submissions(home: &Path) -> Result<Vec<Submission>, String> {
    match fs::read_to_string(submissions_path(home)) {
        Ok(s) => {
            let data: Submissions = serde_json::from_str(&s).map_err(|e| e.to_string())?;
            if data.version != 1 {
                return Err("Invalid Key Item submissions".into());
            }
            Ok(data.submissions)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(e.to_string()),
    }
}
fn write_submissions(home: &Path, submissions: Vec<Submission>) -> Result<(), String> {
    use std::io::Write;
    let p = submissions_path(home);
    let tmp = p.with_extension(format!("{}.tmp", std::process::id()));
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let result = (|| {
        let bytes = serde_json::to_vec_pretty(&Submissions { version: 1, submissions }).map_err(|e| e.to_string())?;
        options.open(&tmp).and_then(|mut f| f.write_all(&bytes)).map_err(|e| e.to_string())?;
        fs::rename(&tmp, &p).map_err(|e| e.to_string())
    })();
    let _ = fs::remove_file(tmp);
    result
}
impl Submission {
    /// The library's items as this submission would leave them.
    pub fn applied(&self, items: &[KeyItem]) -> Result<Vec<KeyItem>, String> {
        let mut next = items.to_vec();
        let patch = self.patch.clone().unwrap_or_default();
        if self.action == "create" {
            next.push(KeyItem {
                id: format!("submitted-{}", self.id),
                title: patch.title.unwrap_or_default(),
                body: patch.body.unwrap_or_default(),
                kind: patch.kind.unwrap_or_else(|| "note".into()),
                global: patch.global.unwrap_or(false),
                projects: patch.projects.unwrap_or_default(),
                source: patch.source.flatten(),
                artwork: Default::default(),
            });
            return Ok(next);
        }
        let Some(at) = next.iter().position(|i| Some(&i.id) == self.target.as_ref()) else {
            return Err("The Key Item this submission is about no longer exists. Reject it.".into());
        };
        match self.action.as_str() {
            "delete" => {
                next.remove(at);
            }
            "edit" => {
                let item = &mut next[at];
                item.title = patch.title.unwrap_or_else(|| item.title.clone());
                item.body = patch.body.unwrap_or_else(|| item.body.clone());
                item.kind = patch.kind.unwrap_or_else(|| item.kind.clone());
                item.global = patch.global.unwrap_or(item.global);
                item.projects = patch.projects.unwrap_or_else(|| item.projects.clone());
                if let Some(source) = patch.source {
                    item.source = source;
                }
            }
            _ => return Err("Unknown kind of submission. Reject it.".into()),
        }
        Ok(next)
    }
}
/// The user's decision on a submission: approved, it is applied to the library as it is now;
/// either way it is gone from the waiting ones. Returns the title it was shown under.
pub fn decide_submission(home: &Path, id: &str, approve: bool) -> Result<String, String> {
    read(home, "")?;
    let _lock = lock(home)?;
    let mut waiting = submissions(home)?;
    let Some(at) = waiting.iter().position(|s| s.id == id) else {
        return Err("This submission has already been decided.".into());
    };
    if approve {
        let old = saved(home)?.ok_or("Missing library")?;
        let mut next = old.clone();
        next.items = waiting[at].applied(&old.items)?;
        validate(&next, true)?;
        commit(home, &old, next)?;
    }
    let decided = waiting.remove(at);
    write_submissions(home, waiting)?;
    Ok(decided.title)
}
/// Acknowledge only the sent snapshot; edits during delivery remain pending.
pub fn mark_broadcast(home: &Path, revision: u64) -> Result<Inventory, String> {
    let _lock = lock(home)?;
    let mut data = saved(home)?.ok_or("Missing library")?;
    if revision > data.revision {
        return Err("Invalid broadcast revision".into());
    }
    let mut pending = data.pending();
    data.broadcast_revision = data.broadcast_revision.max(revision);
    if pending.global <= data.broadcast_revision {
        pending.global = 0;
    }
    pending.projects.retain(|_, r| *r > data.broadcast_revision);
    data.pending_scopes = Some(pending);
    write(home, &data)?;
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn artwork_balances_persists_and_survives_restore_and_stale_writers() {
        let home = std::env::temp_dir().join(format!("waifu-artifacts-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let mut data = read(&home, "").unwrap();
        for n in 0..150 {
            data.items.push(KeyItem {
                id: format!("art-{n}"),
                title: "Note".into(),
                body: "Text".into(),
                kind: "note".into(),
                global: false,
                projects: vec![],
                source: None,
                artwork: Default::default(),
            });
        }
        data = save(&home, &data).unwrap();
        let mut counts = BTreeMap::new();
        for i in &data.items {
            *counts.entry(i.artwork.id.clone().unwrap()).or_insert(0) += 1;
        }
        assert_eq!(counts.len(), 128);
        assert!(counts.values().all(|n| *n == 1 || *n == 2));
        assert_eq!(read(&home, "").unwrap(), data);
        let original = data.items[0].clone();
        let stale = data.clone();
        data.items[0].title = "Renamed".into();
        data.items[0].global = true;
        data.items[0].artwork = Default::default();
        data = save(&home, &data).unwrap();
        assert_eq!(data.items[0].artwork, original.artwork);
        assert!(save(&home, &stale).is_err());
        let removed = data.items.remove(0);
        data = save(&home, &data).unwrap();
        data.items.push(removed.clone());
        data = save(&home, &data).unwrap();
        assert_eq!(data.items.last().unwrap().artwork, removed.artwork);
        data.items[0].artwork.id = Some("future-unknown".into());
        save(&home, &data).unwrap();
        assert_eq!(read(&home, "").unwrap().items[0].artwork.id.as_deref(), Some("future-unknown"));
        fs::remove_dir_all(home).unwrap();
    }
    #[test]
    fn scope_audiences_survive_removal_and_concurrent_acknowledgement() {
        let home = std::env::temp_dir().join(format!("waifu-library-scopes-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let mut data = read(&home, "").unwrap();
        data.items.push(KeyItem {
            id: "a".into(),
            title: "Plan".into(),
            body: "First".into(),
            kind: "note".into(),
            global: false,
            projects: vec!["/a".into()],
            source: None,
            artwork: Default::default(),
        });
        data = save(&home, &data).unwrap();
        assert!(data.pending().applies_to("/a", 0));
        assert!(!data.pending().applies_to("/b", 0));
        data = mark_broadcast(&home, data.revision).unwrap();
        data.items[0].projects = vec!["/b".into()];
        data = save(&home, &data).unwrap();
        assert!(data.pending().applies_to("/a", data.broadcast_revision));
        assert!(data.pending().applies_to("/b", data.broadcast_revision));
        assert!(!data.pending().applies_to("/c", data.broadcast_revision));
        let sending = data.revision;
        data.items[0].body = "During delivery".into();
        save(&home, &data).unwrap();
        data = mark_broadcast(&home, sending).unwrap();
        assert!(!data.pending().applies_to("/a", data.broadcast_revision));
        assert!(data.pending().applies_to("/b", data.broadcast_revision));
        data.items[0].global = true;
        data.items[0].projects.clear();
        data = save(&home, &data).unwrap();
        data = mark_broadcast(&home, data.revision).unwrap();
        data.items[0].global = false;
        data.items[0].projects = vec!["/b".into()];
        data = save(&home, &data).unwrap();
        assert!(data.pending().applies_to("/unrelated", data.broadcast_revision), "previous global audience survives scope removal");
        data = mark_broadcast(&home, data.revision).unwrap();
        data.items.clear();
        data = save(&home, &data).unwrap();
        assert!(data.pending().applies_to("/b", data.broadcast_revision));
        assert!(!data.pending().applies_to("/a", data.broadcast_revision));
        data = mark_broadcast(&home, data.revision).unwrap();
        assert!(data.pending().is_empty_since(data.broadcast_revision));
        fs::remove_dir_all(home).unwrap();
    }
    #[test]
    fn migration_scopes_conflicts_and_broadcast_snapshot() {
        let home = std::env::temp_dir().join(format!("waifu-library-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(home.join("key-items")).unwrap();
        let legacy = home.join("key-items").join(format!("{:x}.json", Sha256::digest(b"/project-a")));
        fs::write(
            &legacy,
            serde_json::json!({"project":"/project-a","revision":7,"items":[
                {"id":"a","title":"Plan","body":"Ship","kind":"note","shared":true,"source":null},
                {"id":"b","title":"Later","body":"Investigate","kind":"note","shared":false,"source":null}
            ]})
            .to_string(),
        )
        .unwrap();
        fs::write(home.join("instructions.md"), "😀".repeat(5000)).unwrap();
        let data = read(&home, "").unwrap();
        assert_eq!(data.items.len(), 4);
        assert_eq!(data.items[0].projects, vec!["/project-a"]);
        assert!(data.items[1].projects.is_empty());
        assert_eq!(data.items.iter().filter(|i| i.global).map(|i| i.body.clone()).collect::<String>(), "😀".repeat(5000));
        assert_eq!(read(&home, "/other").unwrap(), data);
        let mut edited = data.clone();
        edited.items[0].projects.push("/project-b".into());
        let next = save(&home, &edited).unwrap();
        assert!(save(&home, &edited).unwrap_err().contains("changed elsewhere"));
        let marked = mark_broadcast(&home, data.revision).unwrap();
        assert_eq!(marked.revision, next.revision);
        assert!(marked.broadcast_revision < marked.revision, "newer edits stay pending");
        let mut invalid = marked.clone();
        invalid.items[0].global = true;
        assert!(save(&home, &invalid).is_err());
        let mut deleted = marked;
        deleted.items.clear();
        save(&home, &deleted).unwrap();
        assert!(read(&home, "").unwrap().items.is_empty(), "migration never resurrects deleted items");
        assert!(legacy.exists());
        fs::write(path(&home), "broken").unwrap();
        assert!(read(&home, "").is_err());
        assert_eq!(fs::read_to_string(path(&home)).unwrap(), "broken");
        fs::remove_dir_all(home).unwrap();
    }
}

#[cfg(test)]
mod scoped_preview_tests {
    use super::*;
    #[test]
    fn previews_follow_scope_changes_and_exclude_dormant_items() {
        let mut library = Inventory::default();
        for (id, global, projects) in [
            ("global", true, vec![]),
            ("a", false, vec!["/project-a".into()]),
            ("b", false, vec!["/project-b".into()]),
            ("dormant", false, vec![]),
        ] {
            library.items.push(KeyItem {
                id: id.into(),
                title: id.into(),
                body: "body".into(),
                kind: "note".into(),
                global,
                projects,
                source: None,
                artwork: Default::default(),
            });
        }
        assert_eq!(library.applicable_titles("/project-a"), vec!["global", "a"]);
        assert_eq!(library.applicable_titles("/project-b"), vec!["global", "b"]);
        assert_eq!(library.applicable_titles(""), vec!["global"]);
        library.items[1].projects = vec!["/project-b".into()];
        assert_eq!(library.applicable_titles("/project-a"), vec!["global"]);
        assert_eq!(library.applicable_titles("/project-b"), vec!["global", "a", "b"]);
    }
}
