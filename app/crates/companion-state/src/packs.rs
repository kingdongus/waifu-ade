//! Character packs (src/roster/packs.ts, docs/PACKS.md): waifus a user defines in
//! `~/.config/waifu/packs/<pack>/`. The app reads only what `waifu pack build` wrote into each pack's
//! `build/` folder: `roster.json`, `portraits/`, `walks/` and `walk-bounds.json`, laid out as in
//! `app/assets`, and `characters.json`, which the CLI reads: a pack counts once both are there, so the
//! app and the CLI know the same waifus.

use std::path::{Path, PathBuf};

/// The `build/` folder of every pack under `home/packs` that has been built, by pack name (as the CLI orders them).
pub fn pack_builds(home: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(home.join("packs")) else { return vec![] };
    let mut builds: Vec<PathBuf> = entries
        .flatten()
        .filter(|e| e.file_name().to_str().is_some_and(valid_id))
        .map(|e| e.path().join("build"))
        .filter(|b| b.join("roster.json").is_file() && b.join("characters.json").is_file())
        .collect();
    builds.sort();
    builds
}

/// A character or pack id: lower-case letters, digits and dashes, starting with a letter or digit.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !id.starts_with('-')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_built_packs_with_valid_names_count() {
        let home = std::env::temp_dir().join(format!("waifu-packs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        for (name, built) in [("mine", true), ("later", false), ("Bad Name", true), ("alpha", true)] {
            let dir = home.join("packs").join(name);
            std::fs::create_dir_all(dir.join("build")).unwrap();
            if built {
                std::fs::write(dir.join("build/roster.json"), "{}").unwrap();
                std::fs::write(dir.join("build/characters.json"), "{}").unwrap();
            }
        }
        // Art without the CLI's characters (a build cut short) does not count either.
        std::fs::remove_file(home.join("packs/alpha/build/characters.json")).unwrap();
        let builds = pack_builds(&home);
        assert_eq!(builds, vec![home.join("packs/mine/build")]);
        assert!(pack_builds(&home.join("nowhere")).is_empty());
        assert!(valid_id("astrid-2") && !valid_id("-x") && !valid_id("A") && !valid_id("../x") && !valid_id(""));
        let _ = std::fs::remove_dir_all(&home);
    }
}
