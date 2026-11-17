/**
 * Notices: messages a companion sends the user — a pull request is open, it needs the user, work without
 * a PR is done, the companions it started are done. When to send one is the companion's own choice. The
 * app shows each as a toast and keeps it under "Needs you" with a way to jump to the sender, until the
 * user dismisses it. One SQLite table, a row per notice; the app marks rows read or dismissed in place
 * (app/crates/companion-state/src/inbox.rs reads and writes the same table).
 */
import { randomUUID } from "node:crypto";
import { existsSync, mkdirSync } from "node:fs";
import { DatabaseSync } from "node:sqlite";
import { join } from "node:path";
import { Herdr } from "./herdr.ts";
import { LABEL, stateDir } from "./paths.ts";
import { readSpawn } from "./store.ts";

export const NOTICE_KINDS = ["pr", "needs-you", "done", "subtasks", "info"] as const;
export type NoticeKind = (typeof NOTICE_KINDS)[number];
export type NoticeState = "unread" | "read" | "dismissed";
export interface Notice {
  id: string;
  ts: number;
  updated: number;
  terminal: string;
  spawn: string;
  character: string;
  agent: string;
  project: string;
  worktree: string;
  kind: NoticeKind;
  title: string;
  body: string;
  url: string;
  key: string;
  state: NoticeState;
}
/** A companion caught in a loop cannot flood the inbox: this many notices per session per window. */
export const RATE_MAX = 6;
export const RATE_WINDOW_MS = 10 * 60_000;
/** Dismissed notices are kept this long, and the table at most this many rows. */
const KEEP_DISMISSED_MS = 30 * 86_400_000;
const KEEP_ROWS = 500;

export const NOTIFY_INSTRUCTIONS = `\n\nNotices to the user:\n\`waifu notify <kind> "One-line title" [--body "…" | --body-file FILE] [--url URL] [--key KEY]\` puts a message in the user's inbox, with a button that jumps to you. You decide when to send one: only when it changes what the user should do next. Kinds: pr (you opened a pull request; give --url and --key pr-<number>, so a later update such as green CI replaces the notice instead of adding one), needs-you (you are blocked on something only the user can give: a decision, access, a review; say exactly what you need), done (you finished work that has no pull request, such as research or an investigation; give the result in a sentence or two), subtasks (the companions you started have all reported back; say what came of it). Do not send notices for routine progress, for every finished reply (the app already shows those), or for questions you can settle yourself. One notice per event. Subagents report to their parent, not to the user.`;

const file = () => join(stateDir(), "inbox", "inbox.sqlite");
const SCHEMA = `CREATE TABLE IF NOT EXISTS notices (
  id TEXT PRIMARY KEY, ts INTEGER NOT NULL, updated INTEGER NOT NULL,
  terminal TEXT NOT NULL, spawn TEXT NOT NULL, character TEXT NOT NULL, agent TEXT NOT NULL,
  project TEXT NOT NULL, worktree TEXT NOT NULL, kind TEXT NOT NULL, title TEXT NOT NULL,
  body TEXT NOT NULL, url TEXT NOT NULL, key TEXT NOT NULL, state TEXT NOT NULL)`;

/** One write transaction; SQLite releases its lock even after a killed writer. */
function edit<T>(fn: (db: DatabaseSync) => T): T {
  mkdirSync(join(stateDir(), "inbox"), { recursive: true, mode: 0o700 });
  const db = new DatabaseSync(file());
  try {
    db.exec(`PRAGMA busy_timeout=5000; ${SCHEMA}; BEGIN IMMEDIATE`);
    try {
      const result = fn(db);
      db.exec("COMMIT");
      return result;
    } catch (e) {
      db.exec("ROLLBACK");
      throw e;
    }
  } finally {
    db.close();
  }
}

const plain = /[\x00-\x08\x0b\x0c\x0e-\x1f]/;
function text(value: string | undefined, max: number, name: string, required: boolean): string {
  const v = (value ?? "").trim();
  if (required && !v) throw new Error(`${name} is required.`);
  if (v.length > max) throw new Error(`${name} must be at most ${max} characters.`);
  return v;
}

export interface NoticeInput {
  kind: string;
  title: string;
  body?: string;
  url?: string;
  key?: string;
}
export interface Sender {
  terminal: string;
  spawn: string;
  character: string;
  agent: string;
  project: string;
  worktree: string;
}

/** The key of the notice that asks the user to review a submission: a Key Item change or a memory proposal. */
export const reviewKey = (what: "key-item" | "memory", id: string) => `review:${what}:${id}`;

/**
 * Validates and stores a notice; a `key` the sender used before replaces that notice (unread again).
 * `counted: false` is for the notices this tool posts itself about a submission, which have a limit
 * of their own (how many submissions may wait): they neither use up nor are held by the session's allowance.
 */
export function postNotice(from: Sender, input: NoticeInput, now = Date.now(), counted = true): Notice {
  if (!(NOTICE_KINDS as readonly string[]).includes(input.kind)) throw new Error(`Kind must be one of: ${NOTICE_KINDS.join(", ")}.`);
  const title = text(input.title?.replace(/\s+/g, " "), 120, "Title", true);
  if (plain.test(title)) throw new Error("Title must be plain text.");
  const body = text(input.body, 4000, "Body", false);
  if (plain.test(body.replace(/\t/g, ""))) throw new Error("Body must be plain text or markdown.");
  const url = text(input.url, 500, "URL", false);
  if (url && !/^https?:\/\/\S+$/.test(url)) throw new Error("URL must be a single http(s) link.");
  const key = text(input.key, 80, "Key", false);
  if (key && !/^[A-Za-z0-9._:#-]+$/.test(key)) throw new Error("Key may use letters, digits and . _ : # - only.");
  return edit((db) => {
    const recent = db
      .prepare("SELECT COUNT(*) AS n FROM notices WHERE terminal=? AND spawn=? AND updated>? AND key NOT LIKE 'review:%'")
      .get(from.terminal, from.spawn, now - RATE_WINDOW_MS) as { n: number };
    if (counted && recent.n >= RATE_MAX)
      throw new Error(
        `Too many notices: at most ${RATE_MAX} per ${RATE_WINDOW_MS / 60_000} minutes. Send one when it changes what the user should do next.`,
      );
    const prior = key
      ? (db.prepare("SELECT id, ts FROM notices WHERE terminal=? AND spawn=? AND key=?").get(from.terminal, from.spawn, key) as
          { id: string; ts: number } | undefined)
      : undefined;
    const notice: Notice = {
      id: prior?.id ?? randomUUID(),
      ts: prior?.ts ?? now,
      updated: now,
      ...from,
      kind: input.kind as NoticeKind,
      title,
      body,
      url,
      key,
      state: "unread",
    };
    db.prepare(
      `INSERT INTO notices (id, ts, updated, terminal, spawn, character, agent, project, worktree, kind, title, body, url, key, state)
      VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
      ON CONFLICT(id) DO UPDATE SET updated=excluded.updated, kind=excluded.kind, title=excluded.title, body=excluded.body, url=excluded.url, state='unread'`,
    ).run(
      notice.id,
      notice.ts,
      notice.updated,
      notice.terminal,
      notice.spawn,
      notice.character,
      notice.agent,
      notice.project,
      notice.worktree,
      notice.kind,
      notice.title,
      notice.body,
      notice.url,
      notice.key,
      notice.state,
    );
    db.prepare("DELETE FROM notices WHERE state='dismissed' AND updated<?").run(now - KEEP_DISMISSED_MS);
    // A review notice goes when its submission is decided, never to make room.
    db.prepare(
      "DELETE FROM notices WHERE key NOT LIKE 'review:%' AND id NOT IN (SELECT id FROM notices ORDER BY updated DESC LIMIT ?)",
    ).run(KEEP_ROWS);
    return notice;
  });
}

/** The live local companion session this process runs in: the sender of its notices, never an argument. */
export function sessionSender(h = new Herdr()): Sender {
  const terminal = process.env.HC_TERMINAL_ID || "";
  if (!terminal || terminal.includes("/")) throw new Error("Send notices from a local companion terminal.");
  const t = h.terminal(terminal),
    rec = readSpawn(terminal);
  if (!rec || t.state !== "live" || t.labels[LABEL.spawn] !== rec.spawn) throw new Error("No matching live companion session.");
  const worktree = rec.worktree || rec.cwd || "";
  return { terminal, spawn: rec.spawn, character: rec.character, agent: rec.agent, project: t.labels[LABEL.project] || worktree, worktree };
}

/** `waifu notify`: from a live local companion terminal. */
export function notifyFromSession(input: NoticeInput, h = new Herdr()): Notice {
  // Review notices are this tool's own, about a submission it stored: a companion cannot name one.
  if ((input.key ?? "").trim().toLowerCase().startsWith("review:")) throw new Error("Keys beginning with review: are reserved.");
  return postNotice(sessionSender(h), input);
}

/** Dismisses the notices with this key, whoever sent them (a review that was decided); returns how many. */
export function dismissNoticeKey(key: string): number {
  if (!existsSync(file())) return 0;
  return edit((db) => Number(db.prepare("UPDATE notices SET state='dismissed' WHERE key=? AND state!='dismissed'").run(key).changes));
}

/** Notices not dismissed (all of them with `all`), newest first. */
export function listNotices(all = false): Notice[] {
  if (!existsSync(file())) return [];
  const db = new DatabaseSync(file(), { readOnly: true });
  try {
    db.exec("PRAGMA busy_timeout=5000");
    return db.prepare(`SELECT * FROM notices ${all ? "" : "WHERE state!='dismissed'"} ORDER BY updated DESC`).all() as unknown as Notice[];
  } catch (e: any) {
    if (String(e.message).includes("no such table")) return [];
    throw e;
  } finally {
    db.close();
  }
}

/** Marks one notice (or `all` not yet dismissed) read or dismissed; returns how many changed. */
export function setNoticeState(id: string, state: Exclude<NoticeState, "unread">): number {
  if (!existsSync(file())) return 0;
  return edit((db) => {
    // A review is dismissed by deciding it (dismissNoticeKey), not from here: its submission would wait unseen.
    const keep = state === "dismissed" ? " AND key NOT LIKE 'review:%'" : "";
    const r =
      id === "all"
        ? db.prepare(`UPDATE notices SET state=? WHERE state!='dismissed' AND state!=?${keep}`).run(state, state)
        : db.prepare(`UPDATE notices SET state=? WHERE id=? AND state!='dismissed' AND state!=?${keep}`).run(state, id, state);
    return Number(r.changes);
  });
}

export const NOTIFY_HELP = `usage: waifu notify <${NOTICE_KINDS.join("|")}> "One-line title" [--body TEXT | --body-file FILE] [--url URL] [--key KEY]
  pr         you opened a pull request (--url it; --key pr-<number> so updates replace it)
  needs-you  you are blocked on something only the user can give; say exactly what
  done       work without a pull request is finished (research, an investigation)
  subtasks   the companions you started have all reported back
  info       anything else worth the user's attention
Send one only when it changes what the user should do next.`;
