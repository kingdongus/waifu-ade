import { test, beforeEach } from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const home = mkdtempSync(join(tmpdir(), "waifu-lock-"));
process.env.WAIFU_HOME = join(home, "waifu");
process.env.COMPANION_STATE_DIR = join(home, "state");
const { setLocked } = await import("../src/lock.ts");
const { dismiss, release } = await import("../src/commands.ts");
const { writeSpawn, readSpawn } = await import("../src/store.ts");

function fake() {
  const target = {
    address: "t7",
    state: "live",
    labels: { "companion.character": "mina", "companion.spawn": "s1" } as Record<string, string>,
  };
  const stops: string[] = [];
  const h: any = {
    terminal: () => target,
    stop: (t: string) => {
      stops.push(t);
      target.state = "finished";
    },
    label: (_: string, labels: Record<string, string>) => {
      for (const [k, v] of Object.entries(labels))
        if (v) target.labels[k] = v;
        else delete target.labels[k];
    },
  };
  return { target, stops, h };
}

beforeEach(() => {
  delete process.env.HC_TERMINAL_ID;
  writeSpawn({ terminal: "t7", spawn: "s1", character: "mina", agent: "claude", cwd: home, ts: 1 });
});

test("a locked waifu cannot be dismissed or released until it is unlocked", () => {
  const { target, stops, h } = fake();
  assert.deepEqual(setLocked("t7", true, "s1", h), { terminal: "t7", spawn: "s1", locked: true });
  assert.equal(target.labels["companion.locked"], "1");
  assert.throws(() => dismiss("t7", "s1", h), /Mina is locked: unlock Mina before dismissing it/);
  assert.throws(() => release("t7", h), /Mina is locked: unlock Mina before releasing it/);
  assert.deepEqual(stops, [], "nothing was stopped");
  assert.ok(readSpawn("t7"), "and nothing forgotten");
  setLocked("t7", false, "s1", h);
  assert.equal(target.labels["companion.locked"], undefined);
  dismiss("t7", "s1", h);
  assert.deepEqual(stops, ["t7"]);
});

test("a waifu may lock or unlock itself, never another", () => {
  const { target, h } = fake();
  process.env.HC_TERMINAL_ID = "t2";
  assert.throws(() => setLocked("t7", true, undefined, h), /cannot lock or unlock another waifu/);
  assert.throws(() => setLocked("t7", false, undefined, h), /cannot lock or unlock another waifu/);
  assert.equal(target.labels["companion.locked"], undefined);
  process.env.HC_TERMINAL_ID = "t7";
  setLocked("t7", true, undefined, h);
  assert.equal(target.labels["companion.locked"], "1");
});

test("locking checks the session it was asked about", () => {
  const { h } = fake();
  assert.throws(() => setLocked("t7", true, "stale", h), /changed/);
  assert.throws(() => setLocked("remote/t7", true, "s1", h), /local/);
});

test("release refuses when it cannot read the lock", () => {
  const { h } = fake();
  h.terminal = () => {
    throw new Error("core down");
  };
  assert.throws(() => release("t7", h), /Could not read t7 to check its lock: core down/);
  assert.ok(readSpawn("t7"), "nothing was forgotten");
});
