import { test } from "node:test";
import assert from "node:assert/strict";
import {
  mkdtempSync,
  readFileSync,
  existsSync,
  lstatSync,
  mkdirSync,
  readdirSync,
  rmSync,
  statSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import { spawnSync } from "node:child_process";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { claudeVitals, codexVitals } from "../src/vitals.ts";
import { installStatusDispatcher, preserveStatusLine } from "../src/adapters/claude.ts";
import { writeSpawn, forgetTerminal, gc } from "../src/store.ts";
import { paths, STATUS_HOOK } from "../src/paths.ts";
import { subagentSnapshot } from "../src/subagents.ts";
import { runTap } from "../src/tap.ts";
const now = Date.parse("2026-11-07T17:00:00Z");
const token = (info: any, rate_limits: any, offset = 0) =>
  JSON.stringify({
    timestamp: new Date(now + offset).toISOString(),
    type: "event_msg",
    payload: { type: "token_count", info, rate_limits },
  });

test("Claude meters drain reported allowance and context, preserving null and zero", () => {
  const r = claudeVitals(
    {
      context_window: { used_percentage: 25, context_window_size: 200000 },
      rate_limits: { five_hour: { used_percentage: 70, resets_at: now / 1000 + 60 } },
    },
    now,
  );
  assert.equal(r.health?.remaining, 30);
  assert.equal(r.mana?.remaining, 75);
  assert.equal(claudeVitals({ context_window: { remaining_percentage: 0 } }, now).mana?.remaining, 0);
  assert.equal(claudeVitals({ context_window: { used_percentage: null } }, now).mana, null);
  assert.equal(claudeVitals({ rate_limits: { five_hour: { used_percentage: 50, resets_at: now / 1000 - 1 } } }, now).health, null);
  assert.equal(claudeVitals({ rate_limits: { seven_day: { used_percentage: 0 } } }, now).health?.remaining, 100);
  assert.equal(claudeVitals({ context_window: { remaining_percentage: 101 } }, now).mana, null);
});

test("Codex uses last request context rather than cumulative spend and refills after compaction", () => {
  const limits = { primary: { used_percent: 30, window_minutes: 10080 }, secondary: { used_percent: 90, window_minutes: 300 } };
  const before = token(
    { model_context_window: 100000, total_token_usage: { total_tokens: 9000000 }, last_token_usage: { total_tokens: 80000 } },
    limits,
  );
  assert.equal(codexVitals(before, now)?.mana?.remaining, 20);
  assert.equal(codexVitals(before, now)?.health?.remaining, 10);
  assert.equal(codexVitals(before, now)?.health?.windowMinutes, 300);
  const after = token({ model_context_window: 100000, last_token_usage: { total_tokens: 10000 } }, null, 1000);
  assert.equal(codexVitals(before + "\n" + after, now + 1000)?.mana?.remaining, 90);
  assert.equal(codexVitals(before + "\n" + after, now + 1000)?.health?.remaining, 10);
  assert.equal(codexVitals(token({ model_context_window: 100, last_token_usage: { total_tokens: 150 } }, null), now)?.mana?.remaining, 0);
  assert.equal(codexVitals(token({ model_context_window: 0, last_token_usage: { total_tokens: 0 } }, null), now)?.mana, null);
  assert.equal(codexVitals("invalid", now), null);
});

test("Claude status collector preserves existing output, is idempotent, and ignores an old spawn", () => {
  process.env.COMPANION_STATE_DIR = mkdtempSync(join(tmpdir(), "vitals-state-"));
  writeSpawn({ terminal: "t1", character: "mina", agent: "claude", spawn: "new", cwd: "/", ts: now });
  const saved: any = { statusLine: { type: "command", command: "printf preserved", padding: 2 } };
  const generated = { statusLine: { type: "command", command: "node cli.ts tap claude vitals --spawn new" } };
  preserveStatusLine(saved, generated, "new");
  preserveStatusLine(saved, generated, "new");
  assert.equal(JSON.parse(readFileSync(paths.statusForward("new"), "utf8")).command, "printf preserved");
  assert.equal(readFileSync(paths.statusCommand("new"), "utf8"), "printf preserved", "and as plain text for the shell hook");
  assert.equal(saved.statusLine.padding, 2);
  const input = JSON.stringify({ context_window: { remaining_percentage: 80 }, rate_limits: { five_hour: { used_percentage: 25 } } });
  const argv = (spawn: string) => ["claude", "vitals", "--character", "mina", "--spawn", spawn];
  runTap(
    argv("old"),
    { HC_TERMINAL_ID: "t1" },
    () => input,
    () => now,
  );
  assert.ok(!existsSync(paths.vitals("t1")));
  const original = process.stdout.write;
  let output = "";
  process.stdout.write = ((chunk: any) => {
    output += chunk;
    return true;
  }) as any;
  try {
    runTap(
      argv("new"),
      { HC_TERMINAL_ID: "t1" },
      () => input,
      () => now,
    );
  } finally {
    process.stdout.write = original;
  }
  assert.equal(output, "preserved");
  const recorded = JSON.parse(readFileSync(paths.vitals("t1"), "utf8"));
  assert.equal(recorded.spawn, "new");
  assert.equal(recorded.health.remaining, 75);
  assert.equal(recorded.mana.remaining, 80);
  gc(new Set(["t1"]), 0, Date.now() + 1000);
  assert.ok(existsSync(paths.statusForward("new")), "live status-line forwarder survives cleanup");
  forgetTerminal("t1");
  assert.ok(!existsSync(paths.vitals("t1")));
  assert.ok(!existsSync(paths.statusForward("new")));
});

test("the status dispatcher writes Claude's settings through a link onto its target, keeping its mode", () => {
  const previousHome = process.env.HOME;
  const previousState = process.env.COMPANION_STATE_DIR;
  process.env.HOME = mkdtempSync(join(tmpdir(), "status-dispatch-home-"));
  process.env.COMPANION_STATE_DIR = mkdtempSync(join(tmpdir(), "status-dispatch-state-"));
  const dotfiles = join(process.env.HOME, "dotfiles/claude-settings.json");
  mkdirSync(join(process.env.HOME, "dotfiles"));
  writeFileSync(dotfiles, JSON.stringify({ theme: "dark" }), { mode: 0o640 });
  mkdirSync(join(process.env.HOME, ".claude"));
  const file = join(process.env.HOME, ".claude/settings.json");
  symlinkSync(dotfiles, file);
  try {
    installStatusDispatcher();
    assert.ok(lstatSync(file).isSymbolicLink(), "the link stays a link");
    assert.equal(JSON.parse(readFileSync(dotfiles, "utf8")).theme, "dark");
    assert.match(JSON.parse(readFileSync(dotfiles, "utf8")).statusLine.command, /companion-statusline/);
    assert.equal(statSync(dotfiles).mode & 0o777, 0o640);
    assert.deepEqual(readdirSync(join(process.env.HOME, "dotfiles")), ["claude-settings.json"], "no temporary file left");
    // A link whose target is gone is written through too, not replaced by a file.
    rmSync(dotfiles);
    installStatusDispatcher();
    assert.ok(lstatSync(file).isSymbolicLink());
    assert.match(readFileSync(dotfiles, "utf8"), /companion-statusline/);
  } finally {
    process.env.HOME = previousHome;
    if (previousState === undefined) delete process.env.COMPANION_STATE_DIR;
    else process.env.COMPANION_STATE_DIR = previousState;
  }
});

test("watched status dispatcher preserves other settings/output and routes only companion usage", () => {
  const previousHome = process.env.HOME;
  const previousState = process.env.COMPANION_STATE_DIR;
  process.env.HOME = mkdtempSync(join(tmpdir(), "status-dispatch-home-"));
  process.env.COMPANION_STATE_DIR = mkdtempSync(join(tmpdir(), "status-dispatch-state-"));
  const file = join(process.env.HOME, ".claude/settings.json");
  mkdirSync(join(process.env.HOME, ".claude"));
  writeFileSync(file, JSON.stringify({ theme: "dark", statusLine: { type: "command", command: "cat", padding: 2 } }));
  try {
    installStatusDispatcher();
    installStatusDispatcher();
    const saved = JSON.parse(readFileSync(file, "utf8"));
    assert.equal(saved.theme, "dark");
    assert.equal(saved.statusLine.padding, 2);
    assert.equal(saved.statusLine.refreshInterval, 30);
    assert.equal(JSON.parse(readFileSync(paths.statusForward("global"), "utf8")).command, "cat");
    assert.equal(readFileSync(paths.statusCommand("global"), "utf8"), "cat");
    assert.ok(
      saved.statusLine.command.includes("companion-statusline") && !saved.statusLine.command.includes("node"),
      "the dispatcher is a shell script, not a Node process",
    );
    const input = JSON.stringify({ context_window: { remaining_percentage: 60 } });
    const original = process.stdout.write;
    let output = "";
    process.stdout.write = ((chunk: any) => {
      output += chunk;
      return true;
    }) as any;
    try {
      runTap(
        ["claude", "statusline"],
        {},
        () => input,
        () => now,
      );
      assert.equal(output, input, "ordinary Claude sessions retain their status line");
      writeSpawn({ terminal: "t1", character: "mina", agent: "claude", spawn: "active", cwd: "/", ts: now });
      runTap(
        ["claude", "statusline"],
        { HC_TERMINAL_ID: "t1" },
        () => input,
        () => now,
      );
      assert.equal(JSON.parse(readFileSync(paths.vitals("t1"), "utf8")).mana.remaining, 60);
    } finally {
      process.stdout.write = original;
    }
    const perSession: any = {};
    preserveStatusLine(
      perSession,
      { statusLine: { type: "command", command: "node cli.ts tap claude vitals --spawn active" } },
      "active",
      process.env.HOME,
    );
    assert.equal(
      JSON.parse(readFileSync(paths.statusForward("active"), "utf8")).command,
      "cat",
      "per-session wrapper cannot recurse through the global dispatcher",
    );
    forgetTerminal("t1");
    gc(new Set(), 0, Date.now() + 1000);
    assert.ok(existsSync(paths.statusForward("global")), "global forwarder survives cleanup without any companions");
  } finally {
    if (previousHome === undefined) delete process.env.HOME;
    else process.env.HOME = previousHome;
    if (previousState === undefined) delete process.env.COMPANION_STATE_DIR;
    else process.env.COMPANION_STATE_DIR = previousState;
  }
});

test("the shell status line keeps the companion's report and runs the previous status line, without Node", () => {
  const state = mkdtempSync(join(tmpdir(), "vitals-shell-"));
  process.env.COMPANION_STATE_DIR = state;
  writeSpawn({ terminal: "t1", character: "mina", agent: "claude", spawn: "s1", cwd: "/", ts: now });
  mkdirSync(join(state, "settings"), { recursive: true });
  writeFileSync(join(state, "settings/global.statusline.cmd"), "cat");
  const transcript = join(state, "transcript.jsonl");
  writeFileSync(transcript, "");
  const input = JSON.stringify({
    transcript_path: transcript,
    context_window: { remaining_percentage: 60 },
    rate_limits: { five_hour: { used_percentage: 25 } },
  });
  const run = (terminal: string, ...args: string[]) =>
    spawnSync("/bin/sh", [STATUS_HOOK, state, ...args], { input, encoding: "utf8", env: { ...process.env, HC_TERMINAL_ID: terminal } });
  assert.equal(run("").stdout, input, "a plain Claude session keeps its status line");
  assert.ok(!existsSync(paths.vitalsRaw("t1")));
  assert.equal(run("t1", "--spawn", "s1").stdout, input, "a companion's hook forwards too");
  const raw = JSON.parse(readFileSync(paths.vitalsRaw("t1"), "utf8"));
  assert.equal(raw.spawn, "s1");
  assert.deepEqual(raw.report, JSON.parse(input));
  rmSync(paths.vitalsRaw("t1"));
  run("t1");
  assert.equal(
    JSON.parse(readFileSync(paths.vitalsRaw("t1"), "utf8")).spawn,
    "s1",
    "the global dispatcher reads the spawn from the record",
  );
  rmSync(paths.vitalsRaw("t1"));
  run("t1", "--spawn", "old");
  assert.ok(!existsSync(paths.vitalsRaw("t1")), "a replaced session's hook writes nothing");
  writeFileSync(join(state, "settings/s1.statusline.cmd"), "printf session");
  assert.equal(run("t1", "--spawn", "s1").stdout, "session", "the session's own previous status line wins");
  writeFileSync(join(state, "settings/s1.statusline.cmd"), "");
  assert.equal(run("t1", "--spawn", "s1").stdout, "", "a session without a previous status line prints nothing");
  writeFileSync(join(state, "settings/s1.statusline.cmd"), "/bin/sh " + STATUS_HOOK + " " + state);
  assert.equal(run("t1", "--spawn", "s1").stdout, "", "never itself");
  const row = subagentSnapshot().find((r) => r.terminal === "t1");
  assert.equal(row?.vitals?.mana?.remaining, 60);
  assert.equal(row?.vitals?.health?.remaining, 75);
  assert.ok(Math.abs((row?.vitals?.ts ?? 0) - Date.now()) < 60000, "vitals are computed by the observer, dated by the report file");
  forgetTerminal("t1");
  assert.ok(!existsSync(paths.vitalsRaw("t1")) && !existsSync(paths.statusCommand("s1")));
});
