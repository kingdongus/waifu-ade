//! The write path, through the helpers `waifu install` puts in the app home
//! (`<app home>/helpers/companion-*`): the same programs the mod runs. Spawning,
//! dismissing, quest actions and worktree administration stay in the TS CLI for
//! now; this client only drives them and shows their answers.

use companion_state::observe::ObserveSnapshot;
use serde_json::Value;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Actions (spawns, git) may take a while; a helper that never answers must not pin a busy key forever.
pub const ACTION_TIMEOUT: Duration = Duration::from_secs(180);
/// The observer runs every few seconds; one that hangs would stop all polling.
pub const OBSERVE_TIMEOUT: Duration = Duration::from_secs(60);

pub fn helper_path(app_home: &Path, name: &str) -> PathBuf {
    app_home.join("helpers").join(name)
}

/// Runs a helper to completion and parses its stdout as JSON. Call from a background task.
pub fn run_helper(app_home: &Path, name: &str, args: &[String]) -> Result<Value, String> {
    run_helper_timeout(app_home, name, args, ACTION_TIMEOUT)
}

/// New native actions use the installed runtime and the current checkout's CLI.
/// A packaged helper takes precedence (also useful for isolated UI fixtures).
pub fn run_cli(repo: &Path, app_home: &Path, action: &str, args: &[String]) -> Result<Value, String> {
    let helper = format!("companion-{action}");
    if helper_path(app_home, &helper).exists() {
        return run_helper(app_home, &helper, args);
    }
    let runtime = std::fs::read_to_string(helper_path(app_home, "companion-runtime"))
        .map_err(|_| "Run waifu install to set up the helper runtime.".to_string())?;
    let mut cmd = Command::new(runtime.trim());
    cmd.arg("--disable-warning=ExperimentalWarning").arg(repo.join("src/cli.ts")).arg(action).args(args);
    run_command(cmd, action, ACTION_TIMEOUT)
}

/// `run_helper` with a deadline: a helper still running at it is killed and reported.
pub fn run_helper_timeout(app_home: &Path, name: &str, args: &[String], timeout: Duration) -> Result<Value, String> {
    let path = helper_path(app_home, name);
    if !path.exists() {
        return Err(format!("{} is not installed: run `waifu install`.", path.display()));
    }
    let mut cmd = Command::new(&path);
    cmd.args(args);
    run_command(cmd, name, timeout)
}

/// `waifu spawn <agent> --cwd <dir> --json`: the first companion of a project, through the
/// `companion-spawn` helper. An install from before that helper existed still has `companion-add`,
/// whose exec line (the same Node and CLI) serves with `add` swapped for `spawn`.
pub fn spawn_in(app_home: &Path, agent: &str, cwd: &Path, no_worktree: bool) -> Result<Value, String> {
    if !cwd.is_absolute() || !cwd.is_dir() {
        return Err(format!("{} is not a folder.", cwd.display()));
    }
    let mut args = vec![agent.to_string(), "--cwd".to_string(), cwd.to_string_lossy().to_string(), "--json".to_string()];
    if no_worktree {
        args.push("--no-worktree".into());
    }
    if helper_path(app_home, "companion-spawn").exists() {
        return run_helper(app_home, "companion-spawn", &args);
    }
    let helper = helper_path(app_home, "companion-add");
    let script = std::fs::read_to_string(&helper).map_err(|_| format!("{} is not installed: run `waifu install`.", helper.display()))?;
    let line = script.lines().find(|l| l.trim_start().starts_with("exec ")).ok_or("companion-add: no exec line")?;
    let Some(head) = line.trim_end().strip_suffix(r#" add "$@""#) else {
        return Err("companion-spawn is missing and companion-add is unexpected: run `waifu install`.".into());
    };
    let mut cmd = Command::new("/bin/sh");
    cmd.arg("-c").arg(format!(r#"{head} spawn "$@""#)).arg("waifu").args(&args);
    run_command(cmd, "waifu spawn", ACTION_TIMEOUT)
}

fn run_command(mut cmd: Command, name: &str, timeout: Duration) -> Result<Value, String> {
    // Started from a companion's terminal, the app would otherwise pass that terminal on: the helpers would
    // act as that companion (quest edits gated to its project, spawns recorded as its children).
    cmd.env_remove("HC_TERMINAL_ID");
    // Never the Herdr desktop app: the helpers skip its tabs and panes (src/herdr.ts `standalone`), and so does
    // whatever they start, such as a quest's launcher.
    cmd.env("COMPANION_STANDALONE", "1");
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| format!("{name}: {e}"))?;
    // Both pipes are drained on their own threads, so a chatty helper cannot block on a full pipe.
    let drain = |pipe: Option<std::process::ChildStdout>| {
        pipe.map(|mut p| {
            std::thread::spawn(move || {
                let mut s = String::new();
                let _ = p.read_to_string(&mut s);
                s
            })
        })
    };
    let out = drain(child.stdout.take());
    let err = child.stderr.take().map(|mut p| {
        std::thread::spawn(move || {
            let mut s = String::new();
            let _ = p.read_to_string(&mut s);
            s
        })
    });
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < timeout => std::thread::sleep(Duration::from_millis(40)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("{name} did not answer within {} s.", timeout.as_secs()));
            }
            Err(e) => return Err(format!("{name}: {e}")),
        }
    };
    let text = out.and_then(|t| t.join().ok()).unwrap_or_default();
    let stderr = err.and_then(|t| t.join().ok()).unwrap_or_default();
    if !status.success() {
        let err = stderr.trim().to_string();
        let msg = if err.is_empty() { text.trim().to_string() } else { err };
        // The CLI's own message is its "waifu: …" line; anything before it (a runtime warning) is noise.
        let line = msg.lines().find(|l| l.starts_with("waifu:")).or_else(|| msg.lines().next()).unwrap_or("");
        return Err(if msg.is_empty() { format!("{name} failed ({status})") } else { line.to_string() });
    }
    if text.trim().is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_str(&text).map_err(|e| format!("{name}: unreadable answer: {e}"))
}

/// One observer pass (`companion-observe`): the quest board, workspaces, children and vitals.
pub fn observe(app_home: &Path) -> Result<ObserveSnapshot, String> {
    let v = run_helper_timeout(app_home, "companion-observe", &[], OBSERVE_TIMEOUT)?;
    serde_json::from_value(v).map_err(|e| format!("observe: {e}"))
}

/// The helper's warnings, joined, when its answer carries any.
pub fn warnings(v: &Value) -> String {
    v.get("warnings")
        .and_then(Value::as_array)
        .map(|w| w.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" "))
        .unwrap_or_default()
}
