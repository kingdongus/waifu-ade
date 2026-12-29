/** Durable cross-session quests. No Git/IPC work while holding the state lock. */
import { randomBytes, randomUUID } from "node:crypto";
import { existsSync, mkdirSync } from "node:fs";
import { DatabaseSync } from "node:sqlite";
import { basename, dirname, join } from "node:path";
import { findCharacter } from "./roster/characters.ts";
import { stateDir } from "./paths.ts";
import { readSpawn } from "./store.ts";

export type QuestEstimate = 1 | 2 | 3 | 4 | 5 | "unknown";
export type QuestState = "open" | "starting" | "active" | "completed" | "failed";
export interface SessionRef {
  terminal: string;
  spawn: string;
}
export interface Attempt {
  /** A deliberate inn restart: retain the attempt while its terminal is replaced. */
  restUntil?: number;
  id: string;
  spawn: string;
  character: string;
  worktree: string;
  name: string;
  ts: number;
  terminal?: string;
  gatePid?: number;
  ready?: boolean;
  claimed?: boolean;
  pid?: number;
  /** The sessions above the performer in its lineage when the attempt began, nearest first: they may report it too. */
  supervisors?: SessionRef[];
}
export interface Quest {
  id: string;
  revision: number;
  title: string;
  summary: string;
  details: string;
  project: string;
  agent: string;
  author: string;
  state: QuestState;
  ts: number;
  effort: QuestEstimate;
  impact: QuestEstimate;
  updated: number;
  attempts: Attempt[];
  reason?: string;
  dismissed?: boolean;
  /** Posting session for attribution. Each launch has its own delegator. */
  parent?: SessionRef;
}
interface Board {
  quests: Quest[];
  preferences: Record<string, boolean>;
}
const directory = () => join(stateDir(), "quest-board");
const file = () => join(directory(), "board.sqlite");
const empty = (): Board => ({ quests: [], preferences: {} });
export function readBoard(): Board {
  if (!existsSync(file())) return empty();
  const db = new DatabaseSync(file(), { readOnly: true });
  try {
    db.exec("PRAGMA busy_timeout=5000");
    const row = db.prepare("SELECT data FROM board WHERE id=1").get() as { data: string } | undefined;
    return row ? JSON.parse(row.data) : empty();
  } catch (e: any) {
    // Another process may have opened the new database but not initialized it yet.
    if (String(e.message).includes("no such table: board")) return empty();
    throw e;
  } finally {
    db.close();
  }
}
/** SQLite's process-safe transaction releases its lock even after a killed writer. */
export function editBoard<T>(fn: (board: Board) => T): T {
  mkdirSync(directory(), { recursive: true, mode: 0o700 });
  const db = new DatabaseSync(file());
  try {
    db.exec("PRAGMA busy_timeout=5000; CREATE TABLE IF NOT EXISTS board (id INTEGER PRIMARY KEY, data TEXT NOT NULL); BEGIN IMMEDIATE");
    const row = db.prepare("SELECT data FROM board WHERE id=1").get() as { data: string } | undefined;
    const board: Board = row ? JSON.parse(row.data) : empty(),
      result = fn(board);
    db.prepare("INSERT INTO board(id,data) VALUES(1,?) ON CONFLICT(id) DO UPDATE SET data=excluded.data").run(JSON.stringify(board));
    db.exec("COMMIT");
    return result;
  } finally {
    db.close();
  }
}
/** How many quests the board holds, dismissed ones aside. From `BOARD_NEARLY_FULL` on, `waifu quest list` asks for room. */
export const BOARD_LIMIT = 500;
export const BOARD_NEARLY_FULL = 450;
/** What a waifu does about a full board. Completed quests go first: they are history, and the leaderboard keeps counting them. */
export const BOARD_CLEANUP =
  "Make room: delete completed quests first (`waifu quest list` gives each one's revision, then `waifu quest delete QUEST REVISION`), then open or failed ones that duplicate another or no longer apply. Never delete a quest that is starting or active.";
/** The note `waifu quest list` carries when the board is nearly full, else nothing. */
export function boardFullness(count: number): string {
  return count >= BOARD_NEARLY_FULL ? `The quest board holds ${count} of ${BOARD_LIMIT} quests. ${BOARD_CLEANUP}` : "";
}
export const attempt = (q: Quest) => q.attempts.at(-1);
export const unfinished = (q: Quest) => !q.dismissed && (q.state === "starting" || q.state === "active");
function changed(q: Quest) {
  q.revision++;
  q.updated = Date.now();
}
export function questById(id: string): Quest {
  const q = readBoard().quests.find((q) => q.id === id && !q.dismissed);
  if (!q) throw new Error("Quest no longer on the board.");
  return q;
}
/** A title is one line: runs of whitespace, newlines included, become one space (cards, slugs and windows show one line). */
const titleField = (value: string) => field(value.replace(/\s+/g, " "), 100, "Title");
function field(value: string, max: number, name: string): string {
  value = value.trim();
  if (!value || value.length > max || /[\x00-\x08\x0b\x0c\x0e-\x1f]/.test(value))
    throw new Error(`${name} must contain 1–${max} characters of plain text.`);
  return value;
}
export function parseEstimate(value: unknown, label: string): QuestEstimate {
  if (value === "unknown") return "unknown";
  if (
    (typeof value === "number" && Number.isInteger(value) && value >= 1 && value <= 5) ||
    (typeof value === "string" && /^[1-5]$/.test(value))
  )
    return Number(value) as QuestEstimate;
  throw new Error(`${label} is required: use 1–5 or "unknown" (--${label.toLowerCase()}).`);
}
export function postQuest(
  input: Pick<Quest, "title" | "summary" | "details" | "project" | "agent" | "author" | "effort" | "impact" | "parent">,
): Quest {
  const effort = parseEstimate(input.effort, "Effort"),
    impact = parseEstimate(input.impact, "Impact");
  const title = titleField(input.title),
    summary = field(input.summary, 400, "Summary");
  const details = input.details ? field(input.details, 16000, "Details") : "";
  return editBoard((b) => {
    if (b.quests.filter((q) => !q.dismissed).length >= BOARD_LIMIT)
      throw new Error(`The quest board is full (${BOARD_LIMIT} quests). ${BOARD_CLEANUP} Then post again.`);
    const q: Quest = {
      ...input,
      title,
      summary,
      details,
      effort,
      impact,
      id: randomUUID(),
      revision: 1,
      state: "open",
      ts: Date.now(),
      updated: Date.now(),
      attempts: [],
    };
    b.quests.push(q);
    return q;
  });
}
/** `character` is a roster id; "random" is resolved by the caller (quest-runner's questCharacter), so the policy lives in cast.ts alone. */
export function reserveQuest(id: string, revision: number, character: string, delegator?: SessionRef): Quest {
  return editBoard((b) => {
    const q = b.quests.find((q) => q.id === id && !q.dismissed);
    if (!q || q.revision !== revision || !["open", "failed"].includes(q.state))
      throw new Error("Quest changed or already accepted. Refresh the board.");
    const selected = findCharacter(character);
    if (!selected) throw new Error(`Unknown quest character: ${character}`);
    const spawn = randomBytes(4).toString("hex");
    const slug =
      q.title
        .normalize("NFKD")
        .replace(/\p{M}/gu, "")
        .toLowerCase()
        .replace(/[^a-z0-9]+/g, "-")
        .slice(0, 48)
        .replace(/^-+|-+$/g, "") || "task";
    const name = `quest-${slug}-${spawn}`;
    // The first supervisor is the launching parent. An empty list means a manual launch.
    q.attempts.push({
      id: randomUUID(),
      spawn,
      character: selected.id,
      name,
      ts: Date.now(),
      worktree: join(dirname(q.project), `.${basename(q.project)}-companions`, name),
      supervisors: lineage(delegator, b),
    });
    q.state = "starting";
    q.reason = undefined;
    changed(q);
    return q;
  });
}
/**
 * A companion takes a quest itself, in the session and worktree it already has: an attempt bound to that
 * session from the start (no launch, no gate), so `waifu quest complete|fail` work from it at once.
 */
export function takeQuest(
  id: string,
  revision: number,
  session: { terminal: string; spawn: string; character: string; worktree: string },
): Quest {
  return editBoard((b) => {
    const q = b.quests.find((q) => q.id === id && !q.dismissed);
    if (!q || q.revision !== revision || !["open", "failed"].includes(q.state))
      throw new Error("Quest changed or already accepted. Refresh the board.");
    q.attempts.push({
      id: randomUUID(),
      spawn: session.spawn,
      character: session.character,
      name: basename(session.worktree),
      ts: Date.now(),
      worktree: session.worktree,
      terminal: session.terminal,
      ready: true,
      claimed: true,
      supervisors: lineage(parentOf(session, b), b),
    });
    q.state = "active";
    q.reason = undefined;
    changed(q);
    return q;
  });
}
/** All callbacks are fenced against replacement and dismissal. */
export function updateAttempt(id: string, token: string, fn: (q: Quest, a: Attempt) => void): boolean {
  return editBoard((b) => {
    const q = b.quests.find((q) => q.id === id),
      a = q && attempt(q);
    if (!q || !a || a.id !== token || !unfinished(q)) return false;
    fn(q, a);
    changed(q);
    return true;
  });
}
export function failQuest(id: string, token: string, reason: string, expected?: SessionRef): boolean {
  return updateAttempt(id, token, (q, a) => {
    if ((a.restUntil ?? 0) > Date.now() || (expected && (a.terminal !== expected.terminal || a.spawn !== expected.spawn))) return;
    q.state = "failed";
    q.reason = reason.slice(0, 4100);
  });
}
const same = (a: SessionRef, b: SessionRef) => a.terminal === b.terminal && a.spawn === b.spawn;
/** Only launched attempts establish parentage. Older records lacked a supervisor list. */
export function launchParent(q: Quest, a: Attempt): SessionRef | undefined {
  return a.supervisors === undefined ? q.parent : a.supervisors[0];
}

/** Recover a dismissed worker's parent from its own launch, even after a retry. */
export function parentOf(s: SessionRef, board: Board = readBoard()): SessionRef | undefined {
  const rec = readSpawn(s.terminal);
  if (rec?.spawn === s.spawn && rec.parent) return rec.parent;
  for (const q of board.quests) {
    const launched = q.attempts.find((a) => a.pid !== undefined && a.terminal === s.terminal && a.spawn === s.spawn);
    if (launched) return launchParent(q, launched);
  }
}
/** `from` and the sessions above it, nearest first. */
export function lineage(from: SessionRef | undefined, board: Board = readBoard()): SessionRef[] {
  const out: SessionRef[] = [];
  for (let at = from; at && out.length < 32 && !out.some((s) => same(s, at!)); at = parentOf(at, board))
    out.push({ terminal: at.terminal, spawn: at.spawn });
  return out;
}
/** Who may report an attempt besides its performer: as recorded when it began, else (an older attempt) resolved now. */
export function supervisorsOf(a: Attempt, board: Board = readBoard()): SessionRef[] {
  if (a.supervisors) return a.supervisors;
  return a.terminal ? lineage(parentOf({ terminal: a.terminal, spawn: a.spawn }, board), board) : [];
}
/**
 * A supervisor's report on the current attempt: it completes one still running, or one that failed when
 * its performer stopped although the work got done (a PR merged after the companion was dismissed); it
 * fails one still running. A repeated report returns the quest unchanged.
 */
export function settleAttempt(id: string, token: string, completed: boolean, reason: string): Quest {
  return editBoard((b) => {
    const q = b.quests.find((q) => q.id === id && !q.dismissed);
    if (!q || attempt(q)?.id !== token) throw new Error("Quest attempt is no longer current.");
    const to: QuestState = completed ? "completed" : "failed";
    if (q.state === to) return q;
    if (!(completed ? ["active", "failed"] : ["starting", "active"]).includes(q.state)) throw new Error(`Quest is ${q.state}.`);
    q.state = to;
    q.reason = reason.slice(0, 4100);
    changed(q);
    return q;
  });
}
/**
 * Amends a quest's text while nobody works on it (open, or failed and waiting for a restart): a running
 * attempt already has its brief, and a completed quest is history. Like accept and dismiss, the edit names
 * the revision it was made against, so a concurrent change is refused rather than overwritten.
 */
export function editQuest(id: string, revision: number, changes: { title?: string; summary?: string; details?: string }) {
  if (changes.title === undefined && changes.summary === undefined && changes.details === undefined)
    throw new Error("Nothing to change: give --title, --summary or --details.");
  const title = changes.title !== undefined ? titleField(changes.title) : undefined;
  const summary = changes.summary !== undefined ? field(changes.summary, 400, "Summary") : undefined;
  const details = changes.details !== undefined ? (changes.details.trim() ? field(changes.details, 16000, "Details") : "") : undefined;
  return editBoard((b) => {
    const q = b.quests.find((q) => q.id === id && !q.dismissed);
    if (!q) throw new Error("Quest no longer on the board.");
    if (q.revision !== revision) throw new Error("Quest changed. Refresh the board.");
    if (!["open", "failed"].includes(q.state))
      throw new Error(`A ${q.state === "completed" ? "completed" : "running"} quest cannot be edited.`);
    if (title !== undefined) q.title = title;
    if (summary !== undefined) q.summary = summary;
    if (details !== undefined) q.details = details;
    changed(q);
    return q;
  });
}
export function dismissQuest(id: string, revision: number) {
  return editBoard((b) => {
    const q = b.quests.find((q) => q.id === id && !q.dismissed);
    if (!q || q.revision !== revision) throw new Error("Quest changed. Refresh the board.");
    q.dismissed = true;
    q.details = "";
    changed(q);
    // Tombstone retains provenance, preventing delayed launch jobs/callbacks reviving it.
    return { dismissed: true };
  });
}
export function failSessionQuests(terminal: string, spawn: string, reason: string) {
  if (!existsSync(file())) return;
  editBoard((b) => {
    for (const q of b.quests) {
      const a = attempt(q);
      if (unfinished(q) && a?.terminal === terminal && a.spawn === spawn) {
        q.state = "failed";
        q.reason = reason;
        changed(q);
      }
    }
  });
}
export function failWorktreeQuests(worktree: string) {
  if (!existsSync(file())) return;
  editBoard((b) => {
    for (const q of b.quests)
      if (unfinished(q) && attempt(q)?.worktree === worktree) {
        q.state = "failed";
        q.reason = "Worktree was deleted before completion.";
        changed(q);
      }
  });
}
export function preference(key: string, collapsed: boolean) {
  if (!/^(board|completed|help|state-(?:open|starting|active|failed|completed)|[a-f0-9-]{36})$/.test(key))
    throw new Error("Invalid quest preference.");
  return editBoard((b) => {
    b.preferences[key] = collapsed;
    return b.preferences;
  });
}
