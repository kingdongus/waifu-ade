//! The user's prompt snippets: `<waifu home>/snippets.json`. A snippet is offered in every chat's `/` list,
//! whatever the harness, and the app writes its text into the message itself; blanks (`{pr}`) are filled
//! there or from the words after its name (`companion_chat::snippets`).

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snippet {
    /// What follows the `/`: lowercase letters and hyphens.
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub text: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct File {
    #[serde(default)]
    snippets: Vec<Snippet>,
}

pub fn path(home: &Path) -> PathBuf {
    home.join("snippets.json")
}

/// A name a snippet can have: it is typed after `/`, where the chat offers names of letters and hyphens.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 40 && !name.starts_with('-') && name.chars().all(|c| c.is_ascii_lowercase() || c == '-')
}

/// The snippets, by name. A missing file is none; one that does not parse is an error, so that nothing writes
/// over it.
pub fn read(home: &Path) -> Result<Vec<Snippet>, String> {
    match std::fs::read_to_string(path(home)) {
        Ok(text) => {
            let mut s = serde_json::from_str::<File>(&text).map_err(|e| format!("{}: {e}", path(home).display()))?.snippets;
            s.retain(|s| valid_name(&s.name));
            s.sort_by(|a, b| a.name.cmp(&b.name));
            Ok(s)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(format!("{}: {e}", path(home).display())),
    }
}

pub fn write(home: &Path, snippets: &[Snippet]) -> Result<(), String> {
    std::fs::create_dir_all(home).map_err(|e| e.to_string())?;
    let mut sorted = snippets.to_vec();
    sorted.sort_by(|a, b| a.name.cmp(&b.name));
    let text = serde_json::to_string_pretty(&File { snippets: sorted }).map_err(|e| e.to_string())?;
    let tmp = path(home).with_extension("json.tmp");
    std::fs::write(&tmp, text).and_then(|_| std::fs::rename(&tmp, path(home))).map_err(|e| e.to_string())
}

/// Adds a snippet, or replaces the one called `was` (or by its own name). `Err` says what is wrong with it.
pub fn save(home: &Path, was: Option<&str>, snippet: Snippet) -> Result<(), String> {
    if !valid_name(&snippet.name) {
        return Err("A name is lowercase letters and hyphens, as it is typed after /.".into());
    }
    if snippet.text.trim().is_empty() {
        return Err("A snippet needs some text.".into());
    }
    let mut all = read(home)?;
    if was != Some(snippet.name.as_str()) && all.iter().any(|s| s.name == snippet.name) {
        return Err(format!("There is a snippet called {} already.", snippet.name));
    }
    all.retain(|s| Some(s.name.as_str()) != was && s.name != snippet.name);
    all.push(snippet);
    write(home, &all)
}

pub fn remove(home: &Path, name: &str) -> Result<(), String> {
    let mut all = read(home)?;
    all.retain(|s| s.name != name);
    write(home, &all)
}

/// The file the snippets were read from, when it was changed, and what it held.
type Cached = (PathBuf, Option<SystemTime>, Vec<Snippet>);

/// The snippets as last read, read again only when the file changed: the chat asks on every keystroke.
pub fn cached(home: &Path) -> Vec<Snippet> {
    static CACHE: Mutex<Option<Cached>> = Mutex::new(None);
    let at = std::fs::metadata(path(home)).and_then(|m| m.modified()).ok();
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((p, m, s)) = cache.as_ref()
        && *p == path(home)
        && *m == at
    {
        return s.clone();
    }
    let snippets = read(home).unwrap_or_default();
    *cache = Some((path(home), at, snippets.clone()));
    snippets
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(name: &str, text: &str) -> Snippet {
        Snippet { name: name.into(), description: String::new(), text: text.into() }
    }

    #[test]
    fn snippets_are_saved_renamed_and_removed() {
        let home = std::env::temp_dir().join(format!("snippets-{}", std::process::id()));
        assert_eq!(read(&home).unwrap(), vec![], "no file, no snippets");
        save(&home, None, s("ship", "Push and open a PR")).unwrap();
        save(&home, None, s("review-pr", "Review PR {pr}")).unwrap();
        assert_eq!(read(&home).unwrap().iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["review-pr", "ship"]);
        assert!(save(&home, None, s("ship", "again")).unwrap_err().contains("already"));
        assert!(save(&home, None, s("Ship It", "x")).is_err(), "a name as typed after /");
        assert!(save(&home, None, s("empty", "  ")).is_err());
        save(&home, Some("ship"), s("ship-it", "Push, then open a PR")).unwrap();
        let names: Vec<String> = read(&home).unwrap().into_iter().map(|s| s.name).collect();
        assert_eq!(names, ["review-pr", "ship-it"], "renamed in place");
        remove(&home, "review-pr").unwrap();
        assert_eq!(cached(&home).len(), 1);
        std::fs::write(path(&home), "not json").unwrap();
        assert!(read(&home).is_err(), "a broken file is not written over");
        let _ = std::fs::remove_dir_all(home);
    }
}
