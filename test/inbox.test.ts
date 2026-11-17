import { test, beforeEach } from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { NOTIFY_INSTRUCTIONS, RATE_MAX, listNotices, notifyFromSession, postNotice, setNoticeState, type Sender } from "../src/inbox.ts";
import { Herdr } from "../src/herdr.ts";
import { LABEL } from "../src/paths.ts";
import { writeSpawn } from "../src/store.ts";

beforeEach(() => {
  process.env.COMPANION_STATE_DIR = mkdtempSync(join(tmpdir(), "inbox-state-"));
  process.env.HC_TERMINAL_ID = "t1";
});
const mina: Sender = { terminal: "t1", spawn: "s1", character: "mina", agent: "claude", project: "/repo", worktree: "/repo-wt" };
const herdr = (spawn: string, state = "live") =>
  new Herdr((_cmd, args) => ({
    code: 0,
    stderr: "",
    stdout: JSON.stringify({ address: args[1], state, labels: { [LABEL.spawn]: spawn, [LABEL.project]: "/repo" } }),
  }));

test("a notice is stored unread, newest first; read and dismiss change it in place", () => {
  const a = postNotice(mina, { kind: "done", title: "Research  done:\nDrive markers", body: "25 applied." }, 1000);
  const b = postNotice(mina, { kind: "needs-you", title: "Which statuses qualify?" }, 2000);
  assert.equal(a.title, "Research done: Drive markers", "a title is one line");
  assert.deepEqual(
    listNotices().map((n) => [n.id, n.state]),
    [
      [b.id, "unread"],
      [a.id, "unread"],
    ],
  );
  assert.equal(setNoticeState(a.id, "read"), 1);
  assert.equal(setNoticeState(a.id, "read"), 0, "already read");
  assert.equal(setNoticeState(b.id, "dismissed"), 1);
  assert.equal(setNoticeState(b.id, "read"), 0, "a dismissed notice stays dismissed");
  assert.deepEqual(
    listNotices().map((n) => [n.id, n.state]),
    [[a.id, "read"]],
  );
  assert.equal(listNotices(true).length, 2);
  assert.equal(setNoticeState("all", "dismissed"), 1);
  assert.equal(listNotices().length, 0);
});

test("a key replaces the sender's earlier notice and makes it unread again; another sender's key is its own", () => {
  const opened = postNotice(mina, { kind: "pr", title: "PR #12 is open", url: "https://github.com/o/r/pull/12", key: "pr-12" }, 1000);
  setNoticeState(opened.id, "read");
  const green = postNotice(mina, { kind: "pr", title: "PR #12: CI is green", url: "https://github.com/o/r/pull/12", key: "pr-12" }, 2000);
  assert.equal(green.id, opened.id);
  const [n] = listNotices();
  assert.deepEqual([n.title, n.state, n.ts, n.updated], ["PR #12: CI is green", "unread", 1000, 2000]);
  postNotice({ ...mina, terminal: "t2", spawn: "s2" }, { kind: "pr", title: "PR #13", key: "pr-12" }, 3000);
  assert.equal(listNotices().length, 2);
});

test("notices are validated and rate-limited per session", () => {
  assert.throws(() => postNotice(mina, { kind: "shout", title: "x" }), /Kind must be one of/);
  assert.throws(() => postNotice(mina, { kind: "done", title: "  " }), /Title is required/);
  assert.throws(() => postNotice(mina, { kind: "pr", title: "x", url: "javascript:alert(1)" }), /http/);
  assert.throws(() => postNotice(mina, { kind: "pr", title: "x", key: "has space" }), /Key/);
  for (let i = 0; i < RATE_MAX; i++) postNotice(mina, { kind: "info", title: `n${i}` }, 10_000 + i);
  assert.throws(() => postNotice(mina, { kind: "info", title: "one more" }, 20_000), /Too many notices/);
  postNotice({ ...mina, spawn: "s9" }, { kind: "info", title: "a new session has its own budget" }, 20_000);
  postNotice(mina, { kind: "info", title: "later again" }, 10_000 + 11 * 60_000);
});

test("waifu notify sends as the live session of its terminal, never as someone else", () => {
  assert.throws(() => notifyFromSession({ kind: "done", title: "x" }, herdr("s1")), /live companion/, "no spawn record");
  writeSpawn({ terminal: "t1", spawn: "s1", character: "mina", agent: "codex", cwd: "/repo-wt", worktree: "/repo-wt", ts: 1 });
  assert.throws(
    () => notifyFromSession({ kind: "done", title: "x" }, herdr("other")),
    /live companion/,
    "the terminal holds another session",
  );
  assert.throws(() => notifyFromSession({ kind: "done", title: "x" }, herdr("s1", "finished")), /live companion/);
  const n = notifyFromSession({ kind: "done", title: "Research done" }, herdr("s1"));
  assert.deepEqual([n.terminal, n.spawn, n.character, n.agent, n.project, n.worktree], ["t1", "s1", "mina", "codex", "/repo", "/repo-wt"]);
  process.env.HC_TERMINAL_ID = "m1/t1";
  assert.throws(() => notifyFromSession({ kind: "done", title: "x" }, herdr("s1")), /local companion/);
});

test("the companion prompt says when to notify and when not to", () => {
  assert.match(NOTIFY_INSTRUCTIONS, /waifu notify <kind>/);
  for (const kind of ["pr", "needs-you", "done", "subtasks"]) assert.match(NOTIFY_INSTRUCTIONS, new RegExp(`\\b${kind}\\b`));
  assert.match(NOTIFY_INSTRUCTIONS, /Do not send notices for routine progress/);
});
