import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, existsSync, mkdirSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { claudeVitals, codexVitals } from "../src/vitals.ts";
import { installStatusDispatcher, preserveStatusLine } from "../src/adapters/claude.ts";
import { writeSpawn, forgetTerminal, gc } from "../src/store.ts";
import { paths } from "../src/paths.ts";
import { runTap } from "../src/tap.ts";
const now = Date.parse("2026-11-07T17:00:00Z");
const token = (info: any, rate_limits: any, offset = 0) => JSON.stringify({ timestamp: new Date(now + offset).toISOString(), type: "event_msg", payload: { type: "token_count", info, rate_limits } });

test("Claude meters drain reported allowance and context, preserving null and zero", () => {
  const r = claudeVitals({ context_window: { used_percentage: 25, context_window_size: 200000 }, rate_limits: { five_hour: { used_percentage: 70, resets_at: now / 1000 + 60 } } }, now);
  assert.equal(r.health?.remaining, 30); assert.equal(r.mana?.remaining, 75);
  assert.equal(claudeVitals({ context_window: { remaining_percentage: 0 } }, now).mana?.remaining, 0);
  assert.equal(claudeVitals({ context_window: { used_percentage: null } }, now).mana, null);
  assert.equal(claudeVitals({ rate_limits: { five_hour: { used_percentage: 50, resets_at: now / 1000 - 1 } } }, now).health, null);
  assert.equal(claudeVitals({ rate_limits: { seven_day: { used_percentage: 0 } } }, now).health?.remaining, 100);
  assert.equal(claudeVitals({ context_window: { remaining_percentage: 101 } }, now).mana, null);
});

test("Codex uses last request context rather than cumulative spend and refills after compaction", () => {
  const limits = { primary: { used_percent: 30, window_minutes: 10080 }, secondary: { used_percent: 90, window_minutes: 300 } };
  const before = token({ model_context_window: 100000, total_token_usage: { total_tokens: 9000000 }, last_token_usage: { total_tokens: 80000 } }, limits);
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
  preserveStatusLine(saved, generated, "new"); preserveStatusLine(saved, generated, "new");
  assert.equal(JSON.parse(readFileSync(paths.statusForward("new"), "utf8")).command, "printf preserved");
  assert.equal(saved.statusLine.padding, 2);
  const input = JSON.stringify({ context_window: { remaining_percentage: 80 }, rate_limits: { five_hour: { used_percentage: 25 } } });
  const argv = (spawn: string) => ["claude", "vitals", "--character", "mina", "--spawn", spawn];
  runTap(argv("old"), { HC_TERMINAL_ID: "t1" }, () => input, () => now);
  assert.ok(!existsSync(paths.vitals("t1")));
  const original = process.stdout.write; let output = "";
  process.stdout.write = ((chunk: any) => { output += chunk; return true; }) as any;
  try { runTap(argv("new"), { HC_TERMINAL_ID: "t1" }, () => input, () => now); } finally { process.stdout.write = original; }
  assert.equal(output, "preserved");
  const recorded = JSON.parse(readFileSync(paths.vitals("t1"), "utf8"));
  assert.equal(recorded.spawn, "new"); assert.equal(recorded.health.remaining, 75); assert.equal(recorded.mana.remaining, 80);
  gc(new Set(["t1"]), 0, Date.now() + 1000);
  assert.ok(existsSync(paths.statusForward("new")), "live status-line forwarder survives cleanup");
  forgetTerminal("t1"); assert.ok(!existsSync(paths.vitals("t1")));
  assert.ok(!existsSync(paths.statusForward("new")));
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
    installStatusDispatcher(); installStatusDispatcher();
    const saved = JSON.parse(readFileSync(file, "utf8"));
    assert.equal(saved.theme, "dark"); assert.equal(saved.statusLine.padding, 2);
    assert.equal(saved.statusLine.refreshInterval, 30);
    assert.equal(JSON.parse(readFileSync(paths.statusForward("global"), "utf8")).command, "cat");
    const input = JSON.stringify({ context_window: { remaining_percentage: 60 } });
    const original = process.stdout.write; let output = "";
    process.stdout.write = ((chunk: any) => { output += chunk; return true; }) as any;
    try {
      runTap(["claude", "statusline"], {}, () => input, () => now);
      assert.equal(output, input, "ordinary Claude sessions retain their status line");
      writeSpawn({ terminal: "t1", character: "mina", agent: "claude", spawn: "active", cwd: "/", ts: now });
      runTap(["claude", "statusline"], { HC_TERMINAL_ID: "t1" }, () => input, () => now);
      assert.equal(JSON.parse(readFileSync(paths.vitals("t1"), "utf8")).mana.remaining, 60);
    } finally { process.stdout.write = original; }
    const perSession: any = {};
    preserveStatusLine(perSession, { statusLine: { type: "command", command: "node cli.ts tap claude vitals --spawn active" } }, "active", process.env.HOME);
    assert.equal(JSON.parse(readFileSync(paths.statusForward("active"), "utf8")).command, "cat", "per-session wrapper cannot recurse through the global dispatcher");
    forgetTerminal("t1"); gc(new Set(), 0, Date.now() + 1000);
    assert.ok(existsSync(paths.statusForward("global")), "global forwarder survives cleanup without any companions");
  } finally {
    if (previousHome === undefined) delete process.env.HOME; else process.env.HOME = previousHome;
    if (previousState === undefined) delete process.env.COMPANION_STATE_DIR; else process.env.COMPANION_STATE_DIR = previousState;
  }
});
