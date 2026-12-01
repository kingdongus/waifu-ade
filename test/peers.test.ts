import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, mkdirSync, symlinkSync, realpathSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { execFileSync } from "node:child_process";
import { Herdr } from "../src/herdr.ts";
import { peerDirectory, PEER_INSTRUCTIONS } from "../src/peers.ts";
import { runTap } from "../src/tap.ts";
import { writeSpawn, readItems } from "../src/store.ts";
const terminal = (address: string, character: string, worktree: string, project = worktree) => ({
  address,
  state: "live",
  cwd: worktree,
  labels: {
    "companion.character": character,
    "companion.spawn": `spawn-${address}`,
    "companion.agent": "claude",
    "companion.worktree": worktree,
    "companion.project": project,
  },
});
test("peer discovery is live, worktree-scoped, identifies duplicate names and includes other backends", () => {
  const rows = [
    terminal("t1", "mina", "/project"),
    terminal("t2", "miso", "/project"),
    terminal("t3", "miso", "/project"),
    terminal("t4", "blobfish", "/other", "/project"),
    terminal("t5", "vera", "/unrelated"),
    { ...terminal("t6", "soleil", "/project"), state: "finished" },
    terminal("remote/t7", "mina", "/project"),
  ];
  rows[2].labels["companion.agent"] = "codex";
  const h = new Herdr((cmd, args) => {
    assert.equal(cmd, "hc");
    assert.ok(["events", "ls"].includes(args[0]), "a listing: the events snapshot, else ls");
    return { code: 0, stdout: JSON.stringify(args[0] === "events" ? { terminals: rows } : rows), stderr: "" };
  });
  let d = peerDirectory("t1", false, h);
  assert.deepEqual(
    d.peers.map((p) => p.terminal),
    ["t2", "t3"],
  );
  assert.equal(d.peers[1].agent, "codex");
  assert.deepEqual(
    peerDirectory("t1", true, h).peers.map((p) => p.terminal),
    ["t4", "t2", "t3"],
  );
  rows.splice(1, 1);
  d = peerDirectory("t1", false, h);
  assert.deepEqual(
    d.peers.map((p) => p.terminal),
    ["t3"],
  );
  assert.throws(() => peerDirectory("t6", false, h), /not a live/);
});
test("legacy sessions in nested folders and symlink paths resolve to the same checkout", () => {
  const root = mkdtempSync(join(tmpdir(), "peers-git-")),
    repo = join(root, "repo"),
    alias = join(root, "alias");
  mkdirSync(repo);
  mkdirSync(join(repo, "sub"));
  execFileSync("git", ["init", "-q", repo]);
  symlinkSync(repo, alias);
  const a = terminal("t1", "mina", repo),
    b = terminal("t2", "miso", join(alias, "sub"));
  a.labels = {} as any;
  b.labels = {} as any;
  for (const [t, c] of [
    [a, "mina"],
    [b, "miso"],
  ] as const)
    t.labels = { "companion.character": c, "companion.spawn": "s" } as any;
  const h = new Herdr(() => ({ code: 0, stdout: JSON.stringify([a, b]), stderr: "" }));
  assert.equal(peerDirectory("t1", false, h).peers[0].worktree, realpathSync(repo));
});
test("Claude prompt hook provides hidden directory context without contaminating chat or using stale sessions", () => {
  const previous = process.env.COMPANION_STATE_DIR;
  process.env.COMPANION_STATE_DIR = mkdtempSync(join(tmpdir(), "peer-hook-"));
  let output = "",
    calls = 0;
  const original = process.stdout.write;
  process.stdout.write = ((text: any) => {
    output += text;
    return true;
  }) as any;
  try {
    writeSpawn({ terminal: "t1", character: "mina", agent: "claude", spawn: "s1", ts: Date.now() } as any);
    const context = (t: string, s: string) => {
      calls++;
      assert.equal(t, "t1");
      assert.equal(s, "s1");
      return "Miso: t2";
    };
    runTap(
      ["claude", "prompt", "--character", "mina", "--spawn", "s1"],
      { HC_TERMINAL_ID: "t1" },
      () => JSON.stringify({ prompt: "Talk to Miso", session_id: "session" }),
      Date.now,
      context,
    );
    assert.equal(JSON.parse(output).hookSpecificOutput.additionalContext, "Miso: t2");
    assert.equal(readItems("t1").at(-1)?.text, "Talk to Miso");
    output = "";
    runTap(
      ["claude", "prompt", "--character", "mina", "--spawn", "old"],
      { HC_TERMINAL_ID: "t1" },
      () => JSON.stringify({ prompt: "old" }),
      Date.now,
      context,
    );
    assert.equal(output, "");
    assert.equal(calls, 1);
    assert.match(PEER_INSTRUCTIONS, /waifu peers/);
    assert.match(PEER_INSTRUCTIONS, /hc send/);
  } finally {
    process.stdout.write = original;
    if (previous === undefined) delete process.env.COMPANION_STATE_DIR;
    else process.env.COMPANION_STATE_DIR = previous;
  }
});
