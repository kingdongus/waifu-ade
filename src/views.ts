/** View tabs are independent of core sessions: closing one never owns a process. */
import { mkdirSync } from "node:fs";
import { basename, join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { Herdr, closePane, type HcTerminal } from "./herdr.ts";
import { stateDir, LABEL, MOD_NAME } from "./paths.ts";
import { listSpawns, writeSpawn } from "./store.ts";
import { ROSTER } from "./roster/characters.ts";
interface Tab {
  tab: string;
  space: string;
  pane: string;
}
interface Registry {
  hub?: Tab;
  chats: Record<string, Tab>;
}
function transaction<T>(fn: (r: Registry) => T): T {
  mkdirSync(stateDir(), { recursive: true });
  const db = new DatabaseSync(join(stateDir(), "views.sqlite"));
  try {
    db.exec("PRAGMA busy_timeout=15000; CREATE TABLE IF NOT EXISTS views (id INTEGER PRIMARY KEY, value TEXT NOT NULL); BEGIN IMMEDIATE");
    const row = db.prepare("SELECT value FROM views WHERE id=1").get() as { value: string } | undefined;
    const r: Registry = row ? JSON.parse(row.value) : { chats: {} };
    const result = fn(r);
    db.prepare("INSERT OR REPLACE INTO views VALUES (1,?)").run(JSON.stringify(r));
    db.exec("COMMIT");
    return result;
  } finally {
    db.close();
  }
}
function liveTab(h: Herdr, t?: Tab) {
  return t && h.world().spaces.some((s) => s.id === t.space && s.tabs.some((tab) => tab.id === t.tab && tab.terminals.length === 0));
}
function select(h: Herdr, t: Tab) {
  h.do("space.select", { id: t.space });
  h.do("tab.select", { id: t.tab });
}
function ensure(r: Registry, h: Herdr): Tab {
  if (liveTab(h, r.hub)) return r.hub!;
  const world = h.world(),
    space = world.spaces.find((s) => s.active && !s.machine) || world.spaces.find((s) => !s.machine);
  if (!space) throw new Error("Open a local Herdr space first to create the Hub.");
  const previous = space.tabs.find((t) => t.active);
  const made = h.do("tab.new", { space: space.id, name: "Hub", mod: MOD_NAME, props: { mode: "battlefield", hub: true } });
  if (!made?.tab || !made?.pane) throw new Error("Herdr did not return a hub tab.");
  r.hub = { space: made.space || space.id, tab: made.tab, pane: made.pane };
  h.do("tab.move", { id: made.tab, index: 0 });
  if (previous) h.do("tab.select", { id: previous.id });
  return r.hub;
}
export function ensureHub(h = new Herdr(), focus = false) {
  return transaction((r) => {
    const t = ensure(r, h);
    if (focus) select(h, t);
    return t;
  });
}
export function hubBadge(count: number, h = new Herdr()) {
  if (!Number.isInteger(count) || count < 0) throw new Error("Invalid attention count.");
  return transaction((r) => {
    if (liveTab(h, r.hub)) h.do("tab.rename", { id: r.hub!.tab, name: count ? `Hub · ! ${count}` : "Hub" });
    return { count };
  });
}
export function chatTitle(t: HcTerminal, all: HcTerminal[]) {
  const character = ROSTER.find((c) => c.id === t.labels[LABEL.character])?.name || t.labels[LABEL.character];
  const project = t.labels[LABEL.project] || t.cwd || "Project";
  const duplicates = all.filter(
    (x) =>
      x.state === "live" && x.labels[LABEL.character] === t.labels[LABEL.character] && x.labels[LABEL.project] === t.labels[LABEL.project],
  );
  return `${character} · ${basename(project)}${duplicates.length > 1 ? ` · ${basename(t.labels[LABEL.worktree] || t.cwd || "worktree")} · ${t.address}` : ""}`;
}
export function openChatTab(terminal: string, spawn: string, h = new Herdr()) {
  const t = h.terminal(terminal);
  if (t.state !== "live" || t.labels[LABEL.spawn] !== spawn || !ROSTER.some((c) => c.id === t.labels[LABEL.character]))
    throw new Error("This companion session has changed or ended.");
  return transaction((r) => {
    const hub = ensure(r, h),
      key = `${terminal}:${spawn}`,
      name = chatTitle(t, h.terminals());
    if (liveTab(h, r.chats[key])) {
      h.do("tab.rename", { id: r.chats[key].tab, name });
      select(h, r.chats[key]);
      return r.chats[key];
    }
    const made = h.do("tab.new", {
      space: hub.space,
      name,
      mod: MOD_NAME,
      props: {
        mode: "chat",
        dedicated: true,
        terminal,
        spawn,
        character: t.labels[LABEL.character],
        project: t.labels[LABEL.project],
        worktree: t.labels[LABEL.worktree],
      },
    });
    if (!made?.tab || !made?.pane) throw new Error("Herdr did not return a chat tab.");
    const tab = { space: made.space || hub.space, tab: made.tab, pane: made.pane };
    r.chats[key] = tab;
    return tab;
  });
}
interface Pane {
  pane: string;
  tab: string;
  mod?: string;
  terminal?: string | null;
}
export function migrateViews(panes: Pane[], h = new Herdr()) {
  const hub = ensureHub(h),
    migrated: string[] = [],
    warnings: string[] = [];
  for (const rec of listSpawns()) {
    if (!rec.modPane || rec.terminal.includes("/")) continue;
    const mod = panes.find((p) => p.pane === rec.modPane && p.mod === MOD_NAME);
    if (!mod || mod.tab === hub.tab) continue;
    try {
      const t = h.terminal(rec.terminal);
      if (t.state !== "live" || t.labels[LABEL.spawn] !== rec.spawn) continue;
      const original = h.paneOf(rec.terminal);
      if (original && original.tab.id !== mod.tab) continue;
      if (original) {
        h.do("terminal.park", { terminal: rec.terminal });
        const deadline = Date.now() + 5000;
        while (h.paneOf(rec.terminal) && Date.now() < deadline) Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 100);
        if (h.paneOf(rec.terminal)) throw new Error("Terminal detach is still pending; view kept.");
      }
      const tab = h
        .world()
        .spaces.flatMap((s) => s.tabs)
        .find((t) => t.id === mod.tab);
      // Only remove an entire legacy tab when the supplied inventory contains
      // exactly its companion view and terminal, and no live terminal remains.
      const owned = panes.filter((p) => p.tab === mod.tab).every((p) => p.pane === mod.pane || p.terminal === rec.terminal);
      if (tab && !tab.terminals.length && owned) h.do("tab.close", { id: mod.tab, confirmed: true });
      else closePane(h, mod.pane);
      writeSpawn({ ...rec, modPane: undefined, tab: undefined, space: undefined });
      migrated.push(rec.terminal);
    } catch (e) {
      warnings.push(`${rec.terminal}: ${String((e as Error).message)}`);
    }
  }
  ensureHub(h, true);
  return { hub, migrated, warnings };
}
