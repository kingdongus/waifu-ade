//! Where the core's client socket is, following herdr-core's endpoint rules
//! (docs/security.md, "State and endpoints"):
//!
//! 1. `HC_SOCKET` overrides everything.
//! 2. `$XDG_RUNTIME_DIR/herdr-core/<session>.sock` when `XDG_RUNTIME_DIR` is set.
//! 3. `/run/user/<uid>/herdr-core/<session>.sock` when that runtime directory exists.
//! 4. Otherwise the session's state directory:
//!    `${XDG_STATE_HOME:-~/.local/state}/herdr-core/<session>/<session>.sock`.
//!
//! The session is `HC_SESSION`, else `default`. A `socket` setting in
//! herdr-core's config.toml can also move it; that is not read here yet.

use std::path::{Path, PathBuf};

/// Environment lookups, injectable for tests.
pub trait Env {
    fn var(&self, key: &str) -> Option<String>;
    fn dir_exists(&self, path: &Path) -> bool;
    fn uid(&self) -> u32;
}

pub struct ProcessEnv;

impl Env for ProcessEnv {
    fn var(&self, key: &str) -> Option<String> {
        std::env::var(key).ok().filter(|v| !v.is_empty())
    }
    fn dir_exists(&self, path: &Path) -> bool {
        path.is_dir()
    }
    fn uid(&self) -> u32 {
        // SAFETY: getuid has no preconditions and cannot fail.
        unsafe { getuid() }
    }
}

unsafe extern "C" {
    fn getuid() -> u32;
}

pub fn session(env: &impl Env) -> String {
    env.var("HC_SESSION").unwrap_or_else(|| "default".into())
}

/// The client socket path for the current environment.
pub fn socket_path(env: &impl Env) -> PathBuf {
    if let Some(p) = env.var("HC_SOCKET") {
        return p.into();
    }
    let session = session(env);
    let file = format!("{session}.sock");
    if let Some(runtime) = env.var("XDG_RUNTIME_DIR") {
        return Path::new(&runtime).join("herdr-core").join(file);
    }
    let run_user = PathBuf::from(format!("/run/user/{}", env.uid()));
    if env.dir_exists(&run_user) {
        return run_user.join("herdr-core").join(file);
    }
    let state = env
        .var("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env.var("HOME").unwrap_or_default()).join(".local/state"));
    state.join("herdr-core").join(&session).join(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    struct Fake(HashMap<&'static str, &'static str>, bool);
    impl Env for Fake {
        fn var(&self, key: &str) -> Option<String> {
            self.0.get(key).map(|s| s.to_string())
        }
        fn dir_exists(&self, _: &Path) -> bool {
            self.1
        }
        fn uid(&self) -> u32 {
            501
        }
    }

    #[test]
    fn precedence() {
        let home = |extra: &[(&'static str, &'static str)], run_user| {
            let mut m = HashMap::from([("HOME", "/Users/x")]);
            m.extend(extra.iter().copied());
            socket_path(&Fake(m, run_user))
        };
        assert_eq!(home(&[], false), PathBuf::from("/Users/x/.local/state/herdr-core/default/default.sock"));
        assert_eq!(home(&[("HC_SESSION", "scratch")], false), PathBuf::from("/Users/x/.local/state/herdr-core/scratch/scratch.sock"));
        assert_eq!(home(&[("XDG_STATE_HOME", "/s")], false), PathBuf::from("/s/herdr-core/default/default.sock"));
        assert_eq!(home(&[], true), PathBuf::from("/run/user/501/herdr-core/default.sock"));
        assert_eq!(home(&[("XDG_RUNTIME_DIR", "/r")], true), PathBuf::from("/r/herdr-core/default.sock"));
        assert_eq!(home(&[("HC_SOCKET", "/tmp/h.sock"), ("XDG_RUNTIME_DIR", "/r")], true), PathBuf::from("/tmp/h.sock"));
    }
}
