import { characterLaunch } from "./harness-settings.ts";
import { ensureHub } from "./views.ts";
import { failSessionQuests } from "./quest-board.ts";
import { worktreeName, workspaceFor } from "./workspace-admin.ts";
import { prepareWorkspace, samePath } from "./worktrees.ts";
import { ObserverCache } from "./observer-cache.ts";
import { workspaceDisplay } from "./workspace-observer.ts";
import { agentCommand } from "./agent-command.ts";
import { spawnSync } from "node:child_process";
import { randomBytes, randomInt } from "node:crypto";
import {
  chmodSync,
  copyFileSync,
  existsSync,
  lstatSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  renameSync,
  readlinkSync,
  realpathSync,
  rmSync,
  statSync,
  symlinkSync,
  unlinkSync,
  writeFileSync,
} from "node:fs";
import { dirname, join, resolve } from "node:path";
import { hookSettings, installStatusDispatcher, preserveStatusLine, shellQuote } from "./adapters/claude.ts";
import { adapter, randomAdapter } from "./adapters/index.ts";
import { Herdr, HerdrError, closePane, findBin, noWindow, standalone, type HcTerminal } from "./herdr.ts";
import { castOf, chooseCharacter, companions, type CastMember, type Stage } from "./cast.ts";
import { plainText } from "./normalize.ts";
import { LABEL, MOD_NAME, MOD_SOURCE, REPO, herdrHome, home, imagesDir, paths, fileKey, stateDir, tapCommand, waifuHome } from "./paths.ts";
import { ROSTER, findCharacter, type Character } from "./roster/characters.ts";
import {
  appendMessage,
  clearMessages,
  companionStatus,
  ensureStateDirs,
  forgetTerminal,
  gc,
  listSpawns,
  loggedTerminals,
  promptContent,
  readSpawn,
  rewriteLog,
  writeSpawn,
  writeStatus,
} from "./store.ts";
import { blocksToParts as flatten, plainText as flatText } from "./normalize.ts";
import { toBlocks } from "./rich.ts";

export const DEFAULT_BOX_PX = 480; // with --terminal open: room for two or three boxes and the input field
/** A collapsed terminal pane: just its header bar (the agent keeps running on one row). */
export const TERMINAL_HEADER_PX = 34;

/** The character asked for by id, or a semi-random one that avoids doubles (see cast.ts). `--character` is the only deterministic path. */
export function pickCharacter(cast: CastMember[], requested?: string, stage: Stage = {}): Character {
  if (requested) {
    const c = findCharacter(requested);
    if (!c) throw new Error(`no character ${JSON.stringify(requested)}; the roster has ${ROSTER.map((r) => r.id).join(", ")}`);
    return c;
  }
  return chooseCharacter(cast, stage);
}

/** Resolve the worktree from a live local companion; draw a new harness independently. */
export function addToWorktree(terminal: string, h = new Herdr(), random: (n: number) => number = randomInt): SpawnResult {
  const live = companions(h.terminals());
  const source = live.find((t) => t.address === terminal && t.state === "live");
  if (!source || terminal.includes("/")) throw new Error("Choose a live local companion to add to this worktree.");
  const sourceAgent = source.labels[LABEL.agent];
  if (!["claude", "codex", "opencode"].includes(sourceAgent)) throw new Error("Cannot determine this companion’s agent backend.");
  const folder = source.labels[LABEL.worktree] || source.cwd;
  if (!folder) throw new Error("Cannot determine this companion’s worktree.");
  const workspace = prepareWorkspace(folder, "", "", false);
  const cwd = workspace.worktree ?? workspace.cwd;
  return spawn({ agent: "random", random, cwd, worktree: false, stage: { project: workspace.project ?? cwd, worktree: cwd } }, h);
}

/** Project-level + draws a harness and starts at the project's base (see `resolveBase`), never a sibling's unfinished branch. */
export function addProjectWorktree(
  terminal: string,
  expectedSpawn: string,
  h = new Herdr(),
  random: (n: number) => number = randomInt,
): SpawnResult {
  const workspace = workspaceFor(terminal, expectedSpawn, h);
  if (!workspace.project || !workspace.worktree)
    throw new Error("This companion's folder is not a Git repository, so no worktree can branch from it.");
  const source = h.terminals().find((t) => t.address === terminal && t.state === "live" && t.labels[LABEL.spawn] === expectedSpawn);
  const sourceAgent = source?.labels[LABEL.agent];
  if (!sourceAgent || !["claude", "codex", "opencode"].includes(sourceAgent)) throw new Error("Choose a local companion in this project.");
  return spawn({ agent: "random", random, cwd: workspace.project, worktree: true, stage: { project: workspace.project } }, h); // a new worktree: a character free in this project
}

/** Resolve legacy sessions too; Git's common directory joins linked worktrees. */
export function workspaceRows(h = new Herdr(), listed?: HcTerminal[]) {
  const cache = new ObserverCache("workspaces"),
    names = new Map<string, string>();
  const rows = companions(listed ?? h.terminals())
    .filter((t) => !t.address.includes("/"))
    .flatMap((t) => {
      const cwd = t.labels[LABEL.worktree] || t.cwd;
      if (!cwd) return [];
      try {
        const w = workspaceDisplay(cwd, cache),
          path = w.worktree ?? w.cwd;
        if (!names.has(path)) names.set(path, worktreeName(path));
        return [
          {
            terminal: t.address,
            spawn: t.labels[LABEL.spawn],
            project: w.project ?? w.cwd,
            worktree: path,
            branch: w.branch ?? "",
            name: names.get(path)!,
          },
        ];
      } catch {
        return [];
      }
    });
  cache.flush();
  return rows;
}

export { companions };
/** The companions the Hub shows: live terminals only, as partyMembers() filters. */
export const liveCompanions = (terminals: HcTerminal[]) => companions(terminals).filter((t) => t.state === "live");

export interface SpawnOptions {
  agent: string;
  /** Injectable draw for automatic harness selection. */
  random?: (n: number) => number;
  cwd?: string;
  character?: string;
  height?: number;
  /** "collapsed" (default): the agent's terminal folds to its header and the chat takes the tab. "open": a split. */
  terminal?: "collapsed" | "open";
  extra?: string[];
  newSpace?: boolean;
  worktree?: boolean;
  worktreeName?: string;
  /** What a new worktree starts from, instead of the project's setting: `default`, `head` or a branch. */
  base?: string;
  plannedSpawn?: string;
  /** Durable dispatch marks the boundary immediately before the first terminal side effect. */
  beforeStart?: () => void;
  initialTask?: string;
  /** Who spawned it; by default the companion whose terminal runs this command. `null`: nobody, whatever the terminal. */
  parent?: { terminal: string; spawn: string } | null;
  /** Where the companion will stand, when the caller already knows: spares a second look at the folder. */
  stage?: Stage;
  gate?: { argv: string[]; beforeLaunch: () => void; ready: (terminal: string) => void; receipt: () => string | undefined };
}

export interface SpawnResult {
  agent: string;
  terminal: string;
  character: Character;
  tab?: string;
  space?: string;
  modPane?: string;
  warnings: string[];
  cwd: string;
  worktree?: string;
  branch?: string;
  /** What a worktree made by this launch started from. */ base?: string;
}

/** The companion running in `terminal`, when a local companion's own terminal runs the command: its record must still match the live label. */
export function spawnedBy(terminal: string | undefined, terminals: HcTerminal[]): { terminal: string; spawn: string } | undefined {
  if (!terminal || terminal.includes("/")) return;
  const rec = readSpawn(terminal),
    live = terminals.find((t) => t.address === terminal);
  return rec && live?.state === "live" && live.labels[LABEL.spawn] === rec.spawn ? { terminal, spawn: rec.spawn } : undefined;
}

export function spawn(opts: SpawnOptions, h = new Herdr()): SpawnResult {
  let cwd = resolve(opts.cwd ?? process.cwd());
  if (!existsSync(cwd) || !statSync(cwd).isDirectory()) throw new Error(`no folder ${cwd}`);
  ensureStateDirs();

  const terminals = h.terminals();
  gc(new Set(terminals.filter((t) => t.state !== "finished").map((t) => t.address)));
  // Where the companion will stand decides who is free to play it: its folder's project, and its worktree when it joins one that exists.
  const stage =
    opts.stage ??
    (() => {
      try {
        const w = prepareWorkspace(cwd, "", "", false);
        return { project: w.project ?? cwd, worktree: opts.worktree === false ? (w.worktree ?? w.cwd) : undefined };
      } catch {
        return { project: cwd, worktree: cwd };
      }
    })();
  const character = pickCharacter(castOf(terminals), opts.character, stage);
  const selection = characterLaunch(
    character.id,
    (blocked) => (blocked || opts.agent === "random" ? randomAdapter(opts.random).id : opts.agent),
    opts.extra ?? [],
  );
  const agent = adapter(selection.agent);
  opts = { ...opts, extra: selection.extra };
  const command = agentCommand(agent.program);
  const spawnId = opts.plannedSpawn ?? randomBytes(4).toString("hex");
  const parent = opts.parent === undefined ? spawnedBy(process.env.HC_TERMINAL_ID, terminals) : (opts.parent ?? undefined);

  // A space already working in this folder gets the new tab; otherwise a new space. Only a terminal tab
  // needs the window, and it is asked before any worktree exists; a background companion starts through hc alone.
  const background = opts.terminal !== "open" && !opts.newSpace;
  const world = background || opts.newSpace ? null : h.world();
  const workspace = prepareWorkspace(cwd, character.id, spawnId, opts.worktree !== false, opts.worktreeName, opts.base);
  cwd = workspace.cwd;
  const context = {
    cwd,
    project: workspace.project ?? cwd,
    character,
    spawn: spawnId,
    extra: opts.extra ?? [],
    tap: tapCommand(),
    initialTask: opts.initialTask,
  };
  workspace.warnings.push(...(agent.prepare?.(context) ?? []));
  const launch = agent.launch(context);
  const agentArgv = [...(launch.prefix ?? []), ...command, ...launch.argv.slice(1)];
  const argv = opts.gate ? [...opts.gate.argv, ...agentArgv] : agentArgv;
  opts.gate?.beforeLaunch();
  const space = world?.spaces?.find((s) => !s.machine && samePath(s.folder, cwd));
  let made: { terminal: string; tab?: string; space?: string };
  opts.beforeStart?.();
  try {
    made = background
      ? h.start(argv, cwd)
      : space
        ? h.do("tab.new", { space: space.id, name: character.name, folder: cwd, argv })
        : h.do("space.new", { folder: cwd, tab: character.name, argv, machine: "" });
  } catch (e) {
    const receipt = opts.gate?.receipt();
    if (receipt) made = { terminal: receipt };
    else throw new Error(`${(e as Error).message}${workspace.worktree ? `; workspace retained at ${workspace.worktree}` : ""}`);
  }
  const terminal: string = made.terminal;
  if (!terminal) throw new HerdrError(`Herdr made no terminal: ${JSON.stringify(made)}`);

  const warnings = workspace.warnings;
  h.label(terminal, {
    [LABEL.character]: character.id,
    [LABEL.spawn]: spawnId,
    [LABEL.agent]: agent.id,
    [LABEL.project]: workspace.project ?? cwd,
    [LABEL.worktree]: workspace.worktree ?? cwd,
    [LABEL.branch]: workspace.branch ?? "",
    [LABEL.parent]: parent ? `${parent.terminal}:${parent.spawn}` : "",
  });
  clearMessages(terminal);
  writeStatus(terminal, { status: "idle", ts: Date.now(), spawn: spawnId });

  // Release quest startup before optional UI work: hooks now have durable identity.
  if (opts.gate) {
    writeSpawn({
      terminal,
      character: character.id,
      agent: agent.id,
      spawn: spawnId,
      space: made.space,
      tab: made.tab,
      cwd,
      worktree: workspace.worktree,
      branch: workspace.branch,
      ts: Date.now(),
      settingsFile: launch.settingsFile,
      extra: opts.extra ?? [],
      parent,
    });
    opts.gate.ready(terminal);
  }

  let modPane: string | undefined;
  try {
    if (background) {
      ensureHub(h);
    } else {
      const where = h.paneOf(terminal);
      const collapsed = (opts.terminal ?? "collapsed") === "collapsed";
      const props = {
        terminal,
        character: character.id,
        spawn: spawnId,
        tab: where?.tab.id ?? made.tab,
        terminalLayout: collapsed ? "collapsed" : "open",
      };
      const split = h.do("pane.split", { direction: "down", pane: where?.pane, mod: MOD_NAME, props });
      modPane = split.pane;
      if (modPane && collapsed && where?.pane) {
        h.do("layout.resize", { id: where.pane, px: TERMINAL_HEADER_PX });
        h.do("layout.resize", { id: modPane, weight: 1 });
        h.do("pane.focus", { pane: modPane });
      } else {
        if (modPane) h.do("layout.resize", { id: modPane, px: opts.height ?? DEFAULT_BOX_PX });
        h.do("pane.focus", { terminal });
      }
    }
  } catch (e) {
    // Without a Herdr window there is no hub or box to open: the standalone client shows the companion.
    if (!noWindow(e)) warnings.push(`the dialogue box didn't open: ${(e as Error).message}. Run \`waifu install\` and try again.`);
  }

  if (!opts.gate || readSpawn(terminal)?.spawn === spawnId)
    writeSpawn({
      terminal,
      character: character.id,
      agent: agent.id,
      spawn: spawnId,
      space: made.space,
      tab: made.tab,
      modPane,
      cwd,
      worktree: workspace.worktree,
      branch: workspace.branch,
      ts: Date.now(),
      settingsFile: launch.settingsFile,
      extra: opts.extra ?? [],
      parent,
    });
  if (!opts.gate && h.terminal(terminal).state === "finished") {
    throw new HerdrError(
      `${character.name}'s ${agent.id} process exited during startup. Run \`hc read ${terminal}\` for the error. Workspace retained at ${cwd}.`,
    );
  }
  return {
    agent: agent.id,
    terminal,
    character,
    tab: made.tab,
    space: made.space,
    modPane,
    warnings,
    cwd,
    worktree: workspace.worktree,
    branch: workspace.branch,
    base: workspace.base,
  };
}

/** Dismiss one exact session; leave its checkout and every other terminal alone. */
export function dismiss(terminal: string, expectedSpawn: string, h = new Herdr()) {
  if (terminal.includes("/") || !expectedSpawn) throw new Error("Choose a local companion session to dismiss.");
  const target = h.terminal(terminal);
  const rec = readSpawn(terminal);
  if (!target || !target.labels[LABEL.character] || target.labels[LABEL.spawn] !== expectedSpawn || (rec && rec.spawn !== expectedSpawn))
    throw new Error("This companion session has changed. Refresh the party and try again.");
  const archive = join(stateDir(), "archives", `${fileKey(terminal)}-${fileKey(expectedSpawn)}.jsonl`);
  let pane: string | undefined,
    windowOpen = true;
  try {
    pane = h.paneOf(terminal)?.pane;
  } catch (e) {
    if (!noWindow(e)) throw e;
    windowOpen = false;
  }
  if (target.state === "live") h.stop(terminal);
  const stopped = h.terminal(terminal);
  if (!stopped || stopped.state !== "finished" || stopped.labels[LABEL.spawn] !== expectedSpawn)
    throw new Error("The companion has not stopped or its session changed. No state was removed.");
  failSessionQuests(terminal, expectedSpawn, "Companion was dismissed before completion.");
  // Preserve chat before clearing generated session state. Archives are outside GC.
  let history: string | null = null;
  if (existsSync(paths.messages(terminal))) {
    mkdirSync(join(stateDir(), "archives"), { recursive: true, mode: 0o700 });
    copyFileSync(paths.messages(terminal), archive);
    chmodSync(archive, 0o600);
    history = archive;
  }
  h.label(terminal, {
    [LABEL.character]: "",
    [LABEL.spawn]: "",
    [LABEL.agent]: "",
    [LABEL.project]: "",
    [LABEL.worktree]: "",
    [LABEL.branch]: "",
  });
  forgetTerminal(terminal);
  const warnings: string[] = [];
  // The standalone client never asks the window; a companion the Herdr app spawned may leave its box there.
  if (!windowOpen && standalone() && rec?.modPane)
    warnings.push("If the Herdr app is open, its box for this companion stays until you close it.");
  if (windowOpen)
    for (const id of new Set([pane, rec?.modPane].filter((p): p is string => Boolean(p)))) {
      try {
        closePane(h, id);
      } catch (e) {
        if (!noWindow(e)) warnings.push(`Companion stopped, but pane ${id} could not be closed: ${(e as Error).message}`);
      }
    }
  return { terminal, history, warnings };
}

export function release(terminal: string, h = new Herdr()): string[] {
  const notes: string[] = [];
  const rec = readSpawn(terminal);
  try {
    h.label(terminal, {
      [LABEL.character]: "",
      [LABEL.spawn]: "",
      [LABEL.agent]: "",
      [LABEL.project]: "",
      [LABEL.worktree]: "",
      [LABEL.branch]: "",
    });
  } catch (e) {
    notes.push(`labels not cleared: ${(e as Error).message}`);
  }
  if (rec?.modPane) {
    try {
      closePane(h, rec.modPane);
    } catch (e) {
      notes.push(`could not close the dialogue box: ${(e as Error).message}`);
    }
  }
  if (rec) failSessionQuests(terminal, rec.spawn, "Companion detached before completion; its agent may still be running.");
  forgetTerminal(terminal);
  notes.push("The agent keeps its persona voice until it restarts; its character is free for the next spawn.");
  return notes;
}

export interface BroadcastResult {
  terminal: string;
  character: string;
  ok: boolean;
  started: boolean | null;
  error?: string;
}
/** Companions nobody on the field spawned: a parent is expected to relay to its own. */
export function topLevel(terminals: HcTerminal[]): HcTerminal[] {
  const live = liveCompanions(terminals),
    key = (t: HcTerminal) => `${t.address}:${t.labels[LABEL.spawn] ?? ""}`,
    keys = new Set(live.map(key));
  // The label names the parent as its own machine does; a remote companion's parent lives on the same host (as party.js keys it).
  const parentOf = (t: HcTerminal) => {
    const p = t.labels[LABEL.parent];
    return p ? (t.address.includes("/") ? `${t.address.split("/")[0]}/` : "") + p : "";
  };
  return live.filter((t) => {
    const p = parentOf(t);
    return !p || p === key(t) || !keys.has(p);
  });
}
/** The same message to the live companions (top-level ones unless `everyone`), one `hc send` each; a failure on one terminal does not stop the others. */
export function broadcast(text: string, h = new Herdr(), { everyone = false } = {}): BroadcastResult[] {
  const message = text.trim();
  if (!message) throw new Error("Nothing to send.");
  const terminals = h.terminals();
  return (everyone ? liveCompanions(terminals) : topLevel(terminals)).map((t) => {
    const base = { terminal: t.address, character: t.labels[LABEL.character] };
    try {
      const r = h.send(t.address, message);
      return { ...base, ok: true, started: r.started };
    } catch (e) {
      return { ...base, ok: false, started: null, error: (e as Error).message };
    }
  });
}

export function say(terminal: string, text: string, characterId?: string): void {
  const rec = readSpawn(terminal);
  const id = characterId ?? rec?.character ?? ROSTER[0].id;
  const c = findCharacter(id);
  const blocks = toBlocks(text, c?.stageDirections ?? []);
  const parts = flatten(blocks);
  ensureStateDirs();
  appendMessage({
    v: 1,
    ts: Date.now(),
    terminal,
    character: id,
    agent: rec?.agent ?? "say",
    spawn: rec?.spawn ?? "",
    parts,
    blocks,
    raw: text,
    text: plainText(parts),
  });
  writeStatus(terminal, { status: "done", ts: Date.now(), spawn: rec?.spawn ?? "" });
}

export function listRows(h = new Herdr()): string[][] {
  const live = h.terminals();
  gc(new Set(live.filter((t) => t.state !== "finished").map((t) => t.address)));
  return companions(live).map((t) => [
    t.address,
    findCharacter(t.labels[LABEL.character])?.name ?? t.labels[LABEL.character],
    t.labels[LABEL.agent] ?? "?",
    companionStatus(t) ?? "-",
    t.cwd?.replace(home(), "~") ?? "",
  ]);
}

// ---- install / doctor

/** Every script the mod loads. A test checks the folder against it: a missing one breaks the mod's reload in Herdr. */
export const MOD_CODE = [
  "main.js",
  "mod.json",
  "sprites.js",
  "box.js",
  "rich.js",
  "vitals.js",
  "file-refs.js",
  "quest-board.js",
  "slash-commands.js",
  "battlefield.js",
  "party.js",
  "walk-bounds.js",
  "islands.js",
  "biome-assets.js",
  "ground.js",
  "live-data.js",
  "camera.js",
  "interstice.js",
  "news.js",
  "leaderboard.js",
  "mail.js",
  "waifu-home.js",
];

/** Every file the installed mod needs, relative to mod/companion: its code, portraits and fonts. */
export function modFiles(): string[] {
  const under = (dir: string, ok: (name: string) => boolean) => {
    const root = join(MOD_SOURCE, dir);
    return existsSync(root)
      ? readdirSync(root, { recursive: true, withFileTypes: true })
          .filter((e) => e.isFile() && ok(e.name))
          .map((e) => join(e.parentPath, e.name).slice(MOD_SOURCE.length + 1))
      : [];
  };
  const art = under("portraits", (n) => n.endsWith(".png"));
  const fonts = under("fonts", (n) => /\.(ttf|otf|txt|md)$/i.test(n));
  return [
    ...MOD_CODE,
    ...art.sort(),
    ...under("biomes", (n) => n.endsWith(".png")).sort(),
    ...under("walks", (n) => n.endsWith(".png")).sort(),
    ...fonts.sort(),
    ...under("icons", (n) => /\.(svg|png)$/.test(n)).sort(),
  ];
}

/**
 * Settings from before per-character fonts had "font" and "text_size" set to
 * the old defaults, which would now override every character. Those two keys
 * are dropped when they still hold the old defaults; a changed value is kept
 * as the explicit override.
 */
export function migrateSettings(text: string): string | null {
  let s: Record<string, unknown>;
  try {
    s = JSON.parse(text);
  } catch {
    return null;
  }
  if (s === null || typeof s !== "object" || Array.isArray(s)) return null;
  if (!("font" in s) && !("text_size" in s) && "font_override" in s) return null;
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(s)) {
    if (k === "font") {
      if (v !== "PxPlus IBM VGA 8x16" && v) out.font_override = v;
      continue;
    }
    if (k === "text_size") {
      if (v !== 16 && v) out.text_size_override = v;
      continue;
    }
    if (k === "portrait_scale") continue;
    out[k] = v;
  }
  out.font_override ??= null;
  out.text_size_override ??= null;
  return JSON.stringify(out, null, 2) + "\n";
}

export function installedModDir(): string {
  return join(herdrHome(), "mods", MOD_NAME);
}

export function install(opts: { bin?: boolean } = {}): string[] {
  const notes: string[] = [];
  ensureStateDirs();
  mkdirSync(dirname(paths.instructions()), { recursive: true });
  const dest = installedModDir();
  mkdirSync(dest, { recursive: true });
  const files = modFiles();
  for (const f of files) {
    mkdirSync(dirname(join(dest, f)), { recursive: true });
    const target = join(dest, f),
      content = readFileSync(join(MOD_SOURCE, f));
    if (existsSync(target) && readFileSync(target).equals(content)) continue;
    // Herdr watches this directory: never expose a truncated script or asset.
    const pending = `${target}.install-${process.pid}`;
    writeFileSync(pending, content);
    renameSync(pending, target);
  }
  // Portraits of characters no longer in the build go too.
  const keep = new Set(files);
  const installedArt = join(dest, "portraits");
  if (existsSync(installedArt))
    for (const e of readdirSync(installedArt, { recursive: true, withFileTypes: true }))
      if (e.isFile() && !keep.has(join(e.parentPath, e.name).slice(dest.length + 1))) rmSync(join(e.parentPath, e.name));
  if (process.platform === "darwin") {
    const helperDir = join(waifuHome(), "helpers");
    mkdirSync(helperDir, { recursive: true });
    const helper = join(helperDir, "companion-clipboard");
    const build = spawnSync("/usr/bin/swiftc", [join(REPO, "native/clipboard-image.swift"), "-o", helper], { encoding: "utf8" });
    if (build.status !== 0)
      throw new Error(`Could not build image-paste helper: ${build.stderr || build.error || "Swift compiler unavailable"}`);
    chmodSync(helper, 0o700);
    notes.push("installed macOS image-paste helper");
  }
  const observerDir = join(waifuHome(), "helpers");
  mkdirSync(observerDir, { recursive: true });
  // Child agent shells may inherit the core's stale PATH. The waifu shim can
  // use this same known-working runtime without restarting any live session.
  writeFileSync(join(observerDir, "companion-runtime"), process.execPath + "\n", { mode: 0o600 });
  const examineHelper = join(observerDir, "companion-examine");
  writeFileSync(examineHelper, "#!/bin/sh\nexec " + [...tapCommand().slice(0, -1), "examine"].map(shellQuote).join(" ") + ' "$@"\n', {
    mode: 0o700,
  });
  chmodSync(examineHelper, 0o700);
  const adminHelper = join(observerDir, "companion-worktree-admin");
  writeFileSync(adminHelper, "#!/bin/sh\nexec " + [...tapCommand().slice(0, -1), "worktree-admin"].map(shellQuote).join(" ") + ' "$@"\n', {
    mode: 0o700,
  });
  chmodSync(adminHelper, 0o700);
  const viewsHelper = join(observerDir, "companion-views");
  writeFileSync(viewsHelper, "#!/bin/sh\nexec " + [...tapCommand().slice(0, -1), "views"].map(shellQuote).join(" ") + ' "$@"\n', {
    mode: 0o700,
  });
  chmodSync(viewsHelper, 0o700);
  const questHelper = join(observerDir, "companion-quest");
  writeFileSync(questHelper, "#!/bin/sh\nexec " + [...tapCommand().slice(0, -1), "quest"].map(shellQuote).join(" ") + ' "$@"\n', {
    mode: 0o700,
  });
  chmodSync(questHelper, 0o700);
  const dismissHelper = join(observerDir, "companion-dismiss");
  writeFileSync(dismissHelper, "#!/bin/sh\nexec " + [...tapCommand().slice(0, -1), "dismiss"].map(shellQuote).join(" ") + ' "$@"\n', {
    mode: 0o700,
  });
  chmodSync(dismissHelper, 0o700);
  const projectHelper = join(observerDir, "companion-project-add");
  writeFileSync(projectHelper, "#!/bin/sh\nexec " + [...tapCommand().slice(0, -1), "project-add"].map(shellQuote).join(" ") + ' "$@"\n', {
    mode: 0o700,
  });
  chmodSync(projectHelper, 0o700);
  const addHelper = join(observerDir, "companion-add");
  writeFileSync(addHelper, "#!/bin/sh\nexec " + [...tapCommand().slice(0, -1), "add"].map(shellQuote).join(" ") + ' "$@"\n', {
    mode: 0o700,
  });
  chmodSync(addHelper, 0o700);
  const spawnHelper = join(observerDir, "companion-spawn"); // the first companion of a folder (the standalone client's "Add project")
  writeFileSync(spawnHelper, "#!/bin/sh\nexec " + [...tapCommand().slice(0, -1), "spawn"].map(shellQuote).join(" ") + ' "$@"\n', {
    mode: 0o700,
  });
  chmodSync(spawnHelper, 0o700);
  const dispatchHelper = join(observerDir, "companion-waifudex-dispatch");
  writeFileSync(
    dispatchHelper,
    "#!/bin/sh\nexec " + [...tapCommand().slice(0, -1), "waifudex-dispatch"].map(shellQuote).join(" ") + ' "$@"\n',
    { mode: 0o700 },
  );
  chmodSync(dispatchHelper, 0o700);
  for (const retired of ["companion-workspaces", "companion-subagents"]) rmSync(join(observerDir, retired), { force: true }); // the mod polls companion-observe
  // The helpers used to be in Herdr's folder: the copies there are stale now (the mod installed above calls Waifu's).
  const oldHelpers = join(herdrHome(), "helpers");
  if (existsSync(oldHelpers))
    for (const name of readdirSync(oldHelpers)) if (name.startsWith("companion-")) rmSync(join(oldHelpers, name), { force: true });
  // The mod shows pasted-image previews relative to Herdr's folder: link that place to Waifu's images.
  const images = imagesDir(),
    link = join(herdrHome(), "attachments", "companion");
  mkdirSync(images, { recursive: true, mode: 0o700 });
  try {
    if (!lstatSync(link).isSymbolicLink()) notes.push(`left ${link} alone (a folder, not a link to ${images})`);
  } catch {
    mkdirSync(dirname(link), { recursive: true });
    symlinkSync(images, link);
  }
  notes.push(`helpers and settings live in ${waifuHome().replace(home(), "~")}`);
  const observeHelper = join(observerDir, "companion-observe");
  writeFileSync(observeHelper, "#!/bin/sh\nexec " + [...tapCommand().slice(0, -1), "observe"].map(shellQuote).join(" ") + "\n", {
    mode: 0o700,
  });
  chmodSync(observeHelper, 0o700);
  // Update only our own generated lifecycle hooks; keep all other settings.
  for (const spawn of listSpawns()) {
    if (spawn.agent !== "claude" || !spawn.settingsFile || !spawn.settingsFile.startsWith(join(stateDir(), "settings") + "/")) continue;
    const character = findCharacter(spawn.character);
    if (!character) continue;
    try {
      const saved = JSON.parse(readFileSync(spawn.settingsFile, "utf8"));
      const generated = hookSettings({ character, spawn: spawn.spawn, extra: [], tap: tapCommand() }) as any;
      preserveStatusLine(saved, generated, spawn.spawn, spawn.cwd);
      saved.hooks ??= {};
      for (const event of ["SubagentStart", "SubagentStop"]) saved.hooks[event] ??= generated.hooks[event];
      writeFileSync(spawn.settingsFile, JSON.stringify(saved, null, 2) + "\n", { mode: 0o600 });
    } catch {
      /* a closed session may have removed its file */
    }
  }
  installStatusDispatcher();
  const rerendered = rerenderLogs();
  if (rerendered) notes.push(`re-rendered ${rerendered} stored message(s) with the current formatting`);
  const settingsPath = join(dest, "settings.json");
  if (!existsSync(settingsPath)) copyFileSync(join(MOD_SOURCE, "settings.default.json"), settingsPath);
  else {
    const migrated = migrateSettings(readFileSync(settingsPath, "utf8"));
    if (migrated) {
      writeFileSync(settingsPath, migrated);
      notes.push("settings.json: per-character fonts now apply (font_override / text_size_override to force one)");
    }
  }
  notes.push(`mod installed to ${dest.replace(home(), "~")}`);
  notes.push("New or changed fonts load when Herdr restarts.");
  if (opts.bin !== false) {
    const binDir = join(home(), ".local/bin");
    mkdirSync(binDir, { recursive: true });
    const link = join(binDir, "waifu");
    const target = join(REPO, "bin/waifu");
    let current: string | null = null;
    let isLink = false;
    try {
      isLink = lstatSync(link).isSymbolicLink();
      current = isLink ? realpathSync(link) : "(a file)";
    } catch {
      if (isLink) unlinkSync(link); /* absent, or a dangling link (removed) */
    }
    if (current === realpathSync(target)) notes.push("waifu is already on ~/.local/bin");
    else if (current === null) {
      symlinkSync(target, link);
      notes.push(`linked ${link.replace(home(), "~")} → ${target}`);
    } else notes.push(`left ${link.replace(home(), "~")} alone (it is ${current}); remove it to let install link waifu there`);
    if (removeLegacyLink()) notes.push("removed the old ~/.local/bin/companion link (the command is waifu now)");
  }
  return notes;
}

/** Rebuilds blocks/parts/text of stored `say` items from their raw markdown (formatting changes reach history). */
export function rerenderLogs(): number {
  let n = 0;
  for (const t of loggedTerminals()) {
    n += rewriteLog(t, (m) => {
      if (typeof m.raw !== "string") return m;
      if (m.kind === "you") {
        const content = promptContent(m.raw, m.agent, m.sender, { at: m.ts });
        const next = { ...m, ...content };
        return JSON.stringify(next) === JSON.stringify(m) ? m : next;
      }
      if (m.kind !== "say") return m;
      const c = findCharacter(m.character);
      const blocks = toBlocks(m.raw, c?.stageDirections ?? []);
      const parts = flatten(blocks);
      if (JSON.stringify(blocks) === JSON.stringify(m.blocks)) return m;
      return { ...m, blocks, parts, text: flatText(parts) };
    });
  }
  return n;
}

export function modIsCurrent(): boolean {
  const dest = installedModDir();
  return modFiles().every((f) => {
    try {
      return readFileSync(join(dest, f)).equals(readFileSync(join(MOD_SOURCE, f)));
    } catch {
      return false;
    }
  });
}

/** Removes ~/.local/bin/companion when it is our link from before the rename (it now points at a missing file). */
function removeLegacyLink(): boolean {
  const link = join(home(), ".local/bin/companion");
  try {
    if (!lstatSync(link).isSymbolicLink() || resolve(dirname(link), readlinkSync(link)) !== join(REPO, "bin/companion")) return false;
    unlinkSync(link);
    return true;
  } catch {
    return false; /* absent */
  }
}

export function uninstall(): string[] {
  const notes: string[] = [];
  const dest = installedModDir();
  if (existsSync(dest)) {
    rmSync(dest, { recursive: true, force: true });
    notes.push(`removed ${dest.replace(home(), "~")}`);
  }
  const link = join(home(), ".local/bin/waifu");
  try {
    if (lstatSync(link).isSymbolicLink() && realpathSync(link) === realpathSync(join(REPO, "bin/waifu"))) {
      unlinkSync(link);
      notes.push("removed ~/.local/bin/waifu");
    }
  } catch {
    /* absent */
  }
  if (removeLegacyLink()) notes.push("removed the old ~/.local/bin/companion link");
  notes.push(`state kept in ${stateDir().replace(home(), "~")} (delete it by hand if you like)`);
  return notes;
}

export interface Check {
  ok: boolean | "warn";
  what: string;
  detail: string;
}

function version(cmd: string, args = ["--version"]): string | null {
  const bin = findBin(cmd);
  if (!bin) return null;
  const out = spawnSync(bin, args, { encoding: "utf8", timeout: 10_000 });
  return (out.stdout || out.stderr || "").trim().split("\n")[0] || "?";
}

/** a.b.c >= min */
export function atLeast(v: string, min: string): boolean {
  const n = (s: string) => (s.match(/\d+(\.\d+)*/)?.[0] ?? "0").split(".").map(Number);
  const [a, b] = [n(v), n(min)];
  for (let i = 0; i < Math.max(a.length, b.length); i++) {
    if ((a[i] ?? 0) !== (b[i] ?? 0)) return (a[i] ?? 0) > (b[i] ?? 0);
  }
  return true;
}

export function doctor(h = new Herdr()): Check[] {
  const checks: Check[] = [];
  const node = process.versions.node;
  checks.push({ ok: atLeast(node, "24.0.0"), what: "node", detail: `v${node} (needs 24+)` });
  const hcV = version("hc");
  checks.push({
    ok: hcV !== null,
    what: "herdr-core (hc)",
    detail: hcV ?? "not found: curl -fsSL https://releases.herdr.dev/core/install.sh | sh",
  });
  const appV = version("herdr-app");
  checks.push({
    ok: appV !== null,
    what: "Herdr app",
    detail: appV ?? "not found: curl -fsSL https://releases.herdr.dev/app/install.sh | sh",
  });
  if (hcV) {
    try {
      h.terminals();
      checks.push({ ok: true, what: "core reachable", detail: "hc ls works" });
    } catch (e) {
      checks.push({ ok: false, what: "core reachable", detail: (e as Error).message });
    }
  }
  if (appV) {
    try {
      h.world();
      checks.push({ ok: true, what: "Herdr window", detail: "open" });
    } catch {
      checks.push({ ok: "warn", what: "Herdr window", detail: "not open; start Herdr before spawning" });
    }
  }
  checks.push({
    ok: modIsCurrent() ? true : existsSync(installedModDir()) ? "warn" : false,
    what: "mod",
    detail: modIsCurrent()
      ? `installed, current (${installedModDir().replace(home(), "~")})`
      : existsSync(installedModDir())
        ? "installed but stale: waifu install"
        : "not installed: waifu install",
  });
  const claudeV = version("claude");
  checks.push({
    ok: claudeV === null ? "warn" : atLeast(claudeV, "2.1.295") ? true : "warn",
    what: "Claude Code",
    detail: claudeV === null ? "not found" : `${claudeV}${atLeast(claudeV, "2.1.295") ? "" : " (2.1.295+ reports status to Herdr)"}`,
  });
  const codexV = version("codex");
  checks.push({ ok: codexV === null ? "warn" : true, what: "Codex CLI", detail: codexV ?? "not found" });
  const opencodeV = version("opencode");
  checks.push({ ok: opencodeV === null ? "warn" : true, what: "OpenCode", detail: opencodeV ?? "not found" });
  const dir = stateDir();
  let mode = "";
  try {
    mode = (statSync(dir).mode & 0o777).toString(8);
  } catch {
    mode = "missing";
  }
  checks.push({
    ok: mode === "700" ? true : mode === "missing" ? "warn" : false,
    what: "state dir",
    detail: `${dir.replace(home(), "~")} (${mode === "missing" ? "created on first spawn" : `mode ${mode}`})`,
  });
  return checks;
}

export function listModFiles(): string[] {
  return readdirSync(MOD_SOURCE);
}
