// Companion state on disk. One JSONL file of messages per terminal, one status
// file per terminal, one spawn record per terminal. Every write is a whole-file
// atomic replace (temp file + rename), so the app never reads half a line.

import { chmodSync, existsSync, mkdirSync, readdirSync, readFileSync, renameSync, rmSync, statSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { Herdr, type HcTerminal } from "./herdr.ts";
import { LABEL, paths, stateDir } from "./paths.ts";
import { reduceEpisode } from "./episodes.ts";
import type { Part } from "./normalize.ts";
import { cleanUserText, relayMessage, splitImagePrompt, type ImageAttachment, type Block } from "./rich.ts";

export const KEEP_ITEMS = 80; // the chat log a box can scroll back through
/** Herdr's readTextFile stops at 1 MiB; the oldest items go first to stay well under. */
export const MAX_LOG_BYTES = 700 * 1024;

export type Face = "idle" | "working" | "blocked" | "done" | "error";

/**
 * One entry in a companion's chat log. `you`: a prompt the user sent.
 * `say`: one message the agent wrote; a turn can have several (A, B, C).
 * `face`: the expression the box shows for it once a newer one arrives.
 */
export interface Item {
  v: 2;
  kind: "you" | "say";
  /** Stable id (Claude message_id / prompt_id, Codex message id / turn id). */
  id: string;
  turn?: string;
  /** Snapshot of a companion that sent this prompt through hc send. */
  sender?: { terminal: string; character?: string; spawn?: string; source?: string; name?: string };
  attachments?: ImageAttachment[];
  activity?: import("./activity.ts").ToolActivity[];
  ts: number;
  terminal: string;
  character: string;
  agent: string;
  spawn: string;
  parts: Part[];
  /** Plain text, stage directions in *asterisks*. */
  text: string;
  /** The message as the agent wrote it (markdown), to re-render later without loss. */
  raw?: string;
  /** Rich text for the box (paragraphs, headings, lists, tables; code/bold/link spans). */
  blocks?: Block[];
  face?: Face;
  /** On a `you` item: the turn it starts has ended (its newest message shows "done"). */
  ended?: boolean;
  /** On a `you` item: sent while a turn ran and taken up inside it; it does not start a turn. */
  queued?: true;
}

/** @deprecated v1 name kept for callers that only read text. */
export type MessageRecord = Item;

export type AgentStatus = "idle" | "working" | "blocked" | "done" | "error";
export interface StatusRecord {
  status: AgentStatus;
  ts: number;
  spawn: string;
  /** With status `error`: what the harness said went wrong. */
  failure?: import("./adapters/types.ts").Failure;
}

/** Independent of the presentation status: only explicit outcomes feed combat. */
export function recordEpisode(
  terminal: string,
  spawn: string,
  signal: import("./episodes.ts").EpisodeSignal,
  now: number,
  started?: number,
): void {
  const path = paths.episodes(terminal);
  withLock(path, () => {
    if (readSpawn(terminal)?.spawn !== spawn) return;
    const at = Number.isFinite(signal.at) ? signal.at! : now;
    const previous = readJson<import("./episodes.ts").EpisodeFeed>(path);
    // Upgrade an already-running session at its first explicit outcome. This
    // is the same prompt ID the Rust client's conservative fallback displays.
    const prompt =
      !signal.id && !(previous?.spawn === spawn && previous.episodes.length)
        ? readItems(terminal).findLast((i) => i.spawn === spawn && i.kind === "you" && !i.queued)
        : undefined;
    const next = reduceEpisode(previous, spawn, { ...signal, ...(prompt ? { id: prompt.id } : {}) }, at, started ?? prompt?.ts ?? at);
    writeAtomic(path, JSON.stringify(next) + "\n");
  });
}

export interface SpawnRecord {
  terminal: string;
  character: string;
  agent: string;
  spawn: string;
  cwd: string;
  worktree?: string;
  branch?: string;
  ts: number;
  settingsFile?: string;
  /** Exact native conversation, captured by the harness bridge (never guessed by folder). */
  sessionId?: string;
  extra?: string[];
  /** The companion session that spawned this one, including through quest delegation. */
  parent?: { terminal: string; spawn: string };
}

export function ensureStateDirs(): void {
  for (const sub of [
    "",
    "messages",
    "status",
    "spawns",
    "settings",
    "spool",
    "asks",
    "answers",
    "alive",
    "subagents",
    "vitals",
    "vitals-raw",
    "quests",
    "relays",
  ]) {
    const d = join(stateDir(), sub);
    mkdirSync(d, { recursive: true, mode: 0o700 });
    chmodSync(d, 0o700);
  }
}

function writeAtomic(path: string, text: string): void {
  mkdirSync(dirname(path), { recursive: true, mode: 0o700 });
  const tmp = `${path}.${process.pid}.${Date.now()}.tmp`;
  writeFileSync(tmp, text, { mode: 0o600 });
  renameSync(tmp, path);
}

function readJson<T>(path: string): T | null {
  try {
    return JSON.parse(readFileSync(path, "utf8")) as T;
  } catch {
    return null;
  }
}

/** Parses JSONL, skipping blank or broken lines. v1 lines (one message per turn) read as `say` items. */
export function parseItems(text: string): Item[] {
  const out: Item[] = [];
  for (const line of text.split("\n")) {
    if (!line.trim()) continue;
    try {
      const r = JSON.parse(line);
      if (r?.v === 2 && typeof r.text === "string") out.push(r);
      else if (r?.v === 1 && typeof r.text === "string") out.push({ ...r, v: 2, kind: "say", id: `v1-${r.ts}`, face: "done" });
    } catch {
      /* a broken line is skipped, never fatal */
    }
  }
  return out;
}
export const parseMessages = parseItems;

export function readItems(terminal: string): Item[] {
  try {
    return parseItems(readFileSync(paths.messages(terminal), "utf8"));
  } catch {
    return [];
  }
}
export const readMessages = readItems;

/**
 * Serialises read-modify-write of one terminal's log across hook processes
 * (a message's final flush and Stop can run at once). A lock older than 5 s
 * is taken over: its holder died.
 */
function withLock<T>(path: string, fn: () => T): T {
  const lock = `${path}.lock`;
  mkdirSync(dirname(path), { recursive: true, mode: 0o700 });
  const deadline = Date.now() + 3000;
  for (;;) {
    try {
      mkdirSync(lock);
      break;
    } catch (e) {
      if ((e as NodeJS.ErrnoException).code !== "EEXIST") throw e;
      try {
        if (Date.now() - statSync(lock).mtimeMs > 5000) {
          rmSync(lock, { recursive: true, force: true });
          continue;
        }
      } catch {
        continue;
      }
      if (Date.now() > deadline) throw new Error(`Timed out waiting for chat log lock: ${lock}`);
      Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 15);
    }
  }
  try {
    return fn();
  } finally {
    rmSync(lock, { recursive: true, force: true });
  }
}

/** Applies `change` to the terminal's log (current spawn only) and writes it back atomically. */
export function updateItems(terminal: string, spawn: string, change: (items: Item[]) => Item[]): Item[] {
  const path = paths.messages(terminal);
  return withLock(path, () => {
    const current = readItems(terminal).filter((m) => m.spawn === spawn);
    const next = change(current).slice(-KEEP_ITEMS);
    const lines = next.map((m) => JSON.stringify(m));
    let bytes = lines.reduce((n, l) => n + Buffer.byteLength(l) + 1, 0);
    while (lines.length > 1 && bytes > MAX_LOG_BYTES) {
      bytes -= Buffer.byteLength(lines[0]) + 1;
      lines.shift();
      next.shift();
    }
    writeAtomic(path, lines.join("\n") + (lines.length ? "\n" : ""));
    return next;
  });
}

/** Rewrites every item of a terminal's log, whatever its spawn (migrations). */
export function rewriteLog(terminal: string, change: (item: Item) => Item): number {
  const path = paths.messages(terminal);
  if (!existsSync(path)) return 0;
  return withLock(path, () => {
    let n = 0;
    const items = readItems(terminal).map((m) => {
      const c = change(m);
      if (c !== m) n++;
      return c;
    });
    if (n) writeAtomic(path, items.map((m) => JSON.stringify(m)).join("\n") + (items.length ? "\n" : ""));
    return n;
  });
}

/** Terminals that have a chat log. */
export function loggedTerminals(): string[] {
  const dir = join(stateDir(), "messages");
  if (!existsSync(dir)) return [];
  return readdirSync(dir)
    .filter((f) => f.endsWith(".jsonl"))
    .map((f) => f.slice(0, -6).replaceAll("__", "/"));
}

/** Appends items whose id isn't in the log yet. */
export function appendItems(terminal: string, spawn: string, items: Item[]): Item[] {
  return updateItems(terminal, spawn, (cur) => {
    const ids = new Set(cur.map((m) => m.id));
    return [...cur, ...items.filter((m) => !ids.has(m.id))];
  });
}

/** v1-style single append (tests and `waifu say`). */
export function appendMessage(rec: Omit<Item, "v" | "kind" | "id"> & Partial<Pick<Item, "kind" | "id" | "face">> & { v?: number }): void {
  appendItems(rec.terminal, rec.spawn, [
    {
      ...rec,
      v: 2,
      kind: rec.kind ?? "say",
      id: rec.id ?? `m-${rec.ts}-${Math.random().toString(36).slice(2, 8)}`,
      face: rec.face ?? "done",
    } as Item,
  ]);
}

export function clearMessages(terminal: string): void {
  rmSync(paths.messages(terminal), { force: true });
}

export function writeStatus(terminal: string, rec: StatusRecord): void {
  writeAtomic(paths.status(terminal), JSON.stringify(rec) + "\n");
}
export function readStatus(terminal: string): StatusRecord | null {
  return readJson<StatusRecord>(paths.status(terminal));
}

/** Plugin harnesses report state directly, outside the core's status protocol. */
export function companionStatus(terminal: HcTerminal): string | undefined {
  if (["opencode", "antigravity"].includes(terminal.labels[LABEL.agent]) && !terminal.address.includes("/")) {
    const local = readStatus(terminal.address);
    if (local && local.spawn === terminal.labels[LABEL.spawn]) return local.status;
  }
  return typeof terminal.status === "string" ? terminal.status : terminal.status?.state;
}

export function writeSpawn(rec: SpawnRecord): void {
  writeAtomic(paths.spawn(rec.terminal), JSON.stringify(rec, null, 2) + "\n");
}
export function readSpawn(terminal: string): SpawnRecord | null {
  return readJson<SpawnRecord>(paths.spawn(terminal));
}
export function listSpawns(): SpawnRecord[] {
  const dir = join(stateDir(), "spawns");
  if (!existsSync(dir)) return [];
  return readdirSync(dir)
    .filter((f) => f.endsWith(".json"))
    .map((f) => readJson<SpawnRecord>(join(dir, f)))
    .filter((r): r is SpawnRecord => r !== null);
}

/** Removes everything a terminal left behind. */
export function forgetTerminal(terminal: string): void {
  const s = readSpawn(terminal);
  if (s?.settingsFile) rmSync(s.settingsFile, { force: true });
  if (s?.spawn) for (const p of [paths.statusForward(s.spawn), paths.statusCommand(s.spawn)]) rmSync(p, { force: true });
  for (const p of [
    paths.episodes(terminal),
    paths.quests(terminal),
    paths.vitals(terminal),
    paths.vitalsRaw(terminal),
    paths.subagents(terminal),
    paths.messages(terminal),
    paths.status(terminal),
    paths.spawn(terminal),
    paths.spool(terminal),
  ])
    rmSync(p, { force: true });
}

/**
 * Drops state for terminals that are no longer live. Files younger than
 * `graceMs` are kept: a spawn writes its record before core lists the terminal.
 */
export function gc(live: Set<string>, graceMs = 60_000, now = Date.now()): string[] {
  const removed: string[] = [];
  for (const s of listSpawns()) {
    if (live.has(s.terminal) || now - s.ts < graceMs) continue;
    forgetTerminal(s.terminal);
    removed.push(s.terminal);
  }
  for (const sub of ["episodes", "messages", "status", "spool", "asks", "alive", "subagents", "vitals", "quests"]) {
    const dir = join(stateDir(), sub);
    if (!existsSync(dir)) continue;
    for (const f of readdirSync(dir)) {
      const terminal = f.replace(/\.(jsonl|json)$/, "").replaceAll("__", "/");
      const p = join(dir, f);
      const stat = statSync(p);
      // A writer's lock is a directory, not a terminal's state file. Its
      // owner (or the next writer recovering a stale lock) removes it.
      if (stat.isFile() && !live.has(terminal) && now - stat.mtimeMs >= graceMs) rmSync(p, { force: true });
    }
  }
  const answers = join(stateDir(), "answers");
  if (existsSync(answers))
    for (const f of readdirSync(answers)) {
      const p = join(answers, f);
      if (now - statSync(p).mtimeMs > 10 * 60_000) rmSync(p, { force: true });
    }
  const settingsDir = join(stateDir(), "settings");
  if (existsSync(settingsDir)) {
    const used = new Set([
      paths.statusForward("global"),
      paths.statusCommand("global"),
      ...listSpawns().flatMap((s) => [s.settingsFile, paths.statusForward(s.spawn), paths.statusCommand(s.spawn)]),
    ]);
    for (const f of readdirSync(settingsDir)) {
      const p = join(settingsDir, f);
      if (!used.has(p) && now - statSync(p).mtimeMs >= graceMs) rmSync(p, { force: true });
    }
  }
  return removed;
}

/** Claude's local cross-session endpoint embeds the foreground PID. Match it to
 * Herdr's live record and spawn labels, never infer a character from a display name.
 */
export function resolveCrossSession(source: string, at = Date.now(), herdr = new Herdr()): Item["sender"] | undefined {
  const match = source.match(/^uds:\/(?:private\/)?tmp\/cc-socks\/([1-9][0-9]*)\.sock$/);
  if (!match) return;
  try {
    const candidates = herdr
      .terminals()
      .filter((t) => !t.address.includes("/") && t.state === "live" && t.foreground?.pid === Number(match[1]));
    if (candidates.length !== 1) return;
    const terminal = candidates[0];
    const spawn = readSpawn(terminal.address);
    // A recycled PID / terminal must not adopt an older message.
    if (
      !spawn ||
      spawn.ts > at ||
      terminal.labels["companion.spawn"] !== spawn.spawn ||
      terminal.labels["companion.character"] !== spawn.character
    )
      return;
    return { terminal: terminal.address, character: spawn.character, spawn: spawn.spawn, source };
  } catch {
    /* a foreign/ended session stays explicitly unattributed */
  }
}

/** Resolve once at receipt, so old messages keep their sender after a terminal closes. */
export function promptContent(
  raw: string,
  agent: string,
  sender?: Item["sender"],
  options: { at?: number; resolve?: typeof resolveCrossSession } = {},
) {
  const input = agent === "claude" ? cleanUserText(raw) : raw.replace(/\r\n?/g, "\n");
  const relay = relayMessage(input);
  const source = relay.terminal ? readSpawn(relay.terminal) : null;
  const endpoint = relay.source ?? sender?.source;
  const identity = sender?.character
    ? sender
    : endpoint
      ? ((options.resolve ?? resolveCrossSession)(endpoint, options.at) ??
        sender ?? { terminal: endpoint, source: endpoint, name: relay.sourceName ?? "Another session" })
      : (sender ??
        (relay.terminal
          ? { terminal: relay.terminal, ...(source ? { character: source.character, spawn: source.spawn } : {}) }
          : undefined));
  const text = agent === "claude" ? cleanUserText(relay.text) : relay.text;
  const display = splitImagePrompt(text);
  return { raw: text, ...display, parts: [{ t: "say" as const, s: display.text }], ...(identity ? { sender: identity } : {}) };
}

export interface RelayEvent {
  id: string;
  ts: number;
  from: { terminal: string; spawn: string; character: string };
  to: { terminal: string; spawn: string; character: string };
}

/** A small, content-free delivery feed for the Hub. Never re-scan chat logs to animate mail. */
export function recordRelayEvent(item: Item): void {
  const sender = item.sender;
  if (item.kind !== "you" || !sender?.spawn || !sender.character || sender.terminal === item.terminal) return;
  const source = readSpawn(sender.terminal),
    target = readSpawn(item.terminal);
  if (
    source?.spawn !== sender.spawn ||
    source.character !== sender.character ||
    source.ts > item.ts ||
    target?.spawn !== item.spawn ||
    target.character !== item.character ||
    target.ts > item.ts
  )
    return;
  const event: RelayEvent = {
    id: JSON.stringify([item.terminal, item.spawn, item.id]),
    ts: item.ts,
    from: { terminal: sender.terminal, spawn: sender.spawn, character: sender.character },
    to: { terminal: item.terminal, spawn: item.spawn, character: item.character },
  };
  const path = paths.relayEvents();
  withLock(path, () => {
    const saved = readJson<RelayEvent[]>(path);
    const recent = Array.isArray(saved) ? saved.filter((e) => e && Number.isFinite(e.ts) && e.ts >= item.ts - 60000) : [];
    if (recent.some((e) => e.id === event.id)) return;
    writeAtomic(path, JSON.stringify([...recent, event].slice(-128)));
  });
}

export function recordSubagent(terminal: string, spawn: string, id: string, name: string, running: boolean) {
  if (readSpawn(terminal)?.spawn !== spawn || !id) return;
  const path = paths.subagents(terminal);
  withLock(path, () => {
    const old = readJson<{ spawn: string; children: import("./subagents.ts").ChildState[] }>(path);
    const children = old?.spawn === spawn ? old.children : [];
    const found = children.find((c) => c.id === id);
    // Internal Claude side tasks can stop without a corresponding start.
    if (!running && !found) return;
    const next = {
      id,
      ...(running ? { startedAt: Date.now() } : {}),
      name: name.slice(0, 60) || found?.name || "Subagent",
      state: running ? "running" : "done",
    };
    writeAtomic(path, JSON.stringify({ spawn, children: [...children.filter((c) => c.id !== id), next].slice(-20) }));
  });
}

export function writeVitals(terminal: string, spawn: string, vitals: import("./vitals.ts").Vitals) {
  if (readSpawn(terminal)?.spawn !== spawn) return;
  ensureStateDirs();
  writeAtomic(paths.vitals(terminal), JSON.stringify({ spawn, ...vitals }));
}

export function writeQuestSource(terminal: string, spawn: string, input: any) {
  if (readSpawn(terminal)?.spawn !== spawn || typeof input.transcript_path !== "string") return;
  ensureStateDirs();
  writeAtomic(paths.quests(terminal), JSON.stringify({ spawn, file: input.transcript_path }));
}

/** A persona-matched rollout can supply usage before notify confirms the session for resume. */
export function recordCodexUsageSource(terminal: string, spawn: string, id: unknown, children: string[]) {
  if (typeof id !== "string" || !/^[a-zA-Z0-9][a-zA-Z0-9_-]{7,159}$/.test(id)) return;
  const path = paths.vitalsRaw(terminal);
  const source = JSON.stringify({ spawn, codexSessionId: id, children });
  if (JSON.stringify(readJson(path)) !== source) writeAtomic(path, source);
}

export function recordSession(terminal: string, spawn: string, id: unknown) {
  if (typeof id !== "string" || !/^[a-zA-Z0-9][a-zA-Z0-9_-]{7,159}$/.test(id)) return;
  const rec = readSpawn(terminal);
  if (rec?.spawn === spawn && rec.sessionId !== id) writeSpawn({ ...rec, sessionId: id });
}
