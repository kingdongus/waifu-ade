import { existsSync, lstatSync, mkdirSync, readdirSync, renameSync, rmdirSync, symlinkSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

/** The repo (or installed copy) this CLI runs from. */
export const REPO = resolve(dirname(fileURLToPath(import.meta.url)), "..");
export const CLI_ENTRY = join(REPO, "src/cli.ts");
export const MOD_SOURCE = join(REPO, "mod/companion");

export const MOD_NAME = "companion";
export const LABEL = {
  character: "companion.character",
  spawn: "companion.spawn",
  agent: "companion.agent",
  worktree: "companion.worktree",
  project: "companion.project",
  branch: "companion.branch",
  /** `<terminal>:<spawn>` of the companion that spawned this one (or posted its quest). */
  parent: "companion.parent",
} as const;

export function home(): string {
  return process.env.HOME || homedir();
}

/** The Herdr desktop app's own folder (its layouts and mods): only the mod is installed there. */
export function herdrHome(): string {
  return process.env.HERDR_APP_HOME || join(home(), ".config/herdr-app");
}

/**
 * Waifu's folder: the helpers `waifu install` builds, the shared instructions, the seen marks, the app's
 * settings, worktree names and removal jobs, pasted images (`attachments/companion/`, the path recorded in
 * chats). `WAIFU_HOME` overrides it. These used to live in Herdr's folder (`companion/`,
 * `attachments/companion/`); the first call moves them over (see `moveFromHerdr`).
 */
export function waifuHome(): string {
  if (process.env.WAIFU_HOME) return process.env.WAIFU_HOME;
  const dir = join(home(), ".config", "waifu");
  if (!existsSync(dir)) moveFromHerdr(dir);
  return dir;
}

/** Pasted images inside Waifu's folder; Herdr's folder links here, as the mod shows previews relative to it. */
export const imagesDir = () => join(waifuHome(), "attachments", "companion");

/**
 * One-time move of Waifu's files out of Herdr's folder. Renames on one disk are atomic; whoever creates the
 * folder first does the move, everyone else finds it done. The images' old place becomes a link, so paths
 * recorded in chats and agent sessions keep resolving.
 */
function moveFromHerdr(dir: string) {
  try {
    mkdirSync(dirname(dir), { recursive: true });
    mkdirSync(dir, { mode: 0o700 });
  } catch {
    return;
  }
  const old = join(herdrHome(), "companion");
  try {
    for (const name of readdirSync(old)) renameSync(join(old, name), join(dir, name));
    rmdirSync(old);
  } catch {
    /* nothing there */
  }
  const oldImages = join(herdrHome(), "attachments", "companion");
  try {
    if (lstatSync(oldImages).isDirectory()) {
      mkdirSync(join(dir, "attachments"), { recursive: true, mode: 0o700 });
      renameSync(oldImages, join(dir, "attachments", "companion"));
      symlinkSync(join(dir, "attachments", "companion"), oldImages);
    }
  } catch {
    /* no images yet */
  }
}

/**
 * Where companion state lives (chat logs, spawn records, the quest board): `COMPANION_STATE_DIR`, else
 * `${XDG_STATE_HOME:-~/.local/state}/waifu`. Outside the mod folder: Herdr reloads a mod whenever a file in
 * it changes. The old `herdr-companion` folder is renamed on first use and left as a link: running agents'
 * settings files and hooks still name it.
 */
export function stateDir(): string {
  if (process.env.COMPANION_STATE_DIR) return process.env.COMPANION_STATE_DIR;
  const xdg = process.env.XDG_STATE_HOME || join(home(), ".local/state");
  const dir = join(xdg, "waifu");
  if (!existsSync(dir)) {
    const old = join(xdg, "herdr-companion");
    try {
      renameSync(old, dir);
      symlinkSync(dir, old);
    } catch (e: any) {
      // Another disk: the new name points at the old folder instead. Nothing to move: the folder is made on demand.
      if (e?.code === "EXDEV")
        try {
          symlinkSync(old, dir);
        } catch {
          /* another process did */
        }
    }
  }
  return dir;
}

/** A terminal address as a file name ("vps/t7" → "vps__t7"). */
export function fileKey(terminal: string): string {
  if (!/^[A-Za-z0-9_./-]{1,64}$/.test(terminal) || terminal.includes(".."))
    throw new Error(`bad terminal address ${JSON.stringify(terminal)}`);
  return terminal.replaceAll("/", "__");
}

export const paths = {
  instructions: () => join(waifuHome(), "instructions.md"),
  messages: (t: string) => join(stateDir(), "messages", `${fileKey(t)}.jsonl`),
  episodes: (t: string) => join(stateDir(), "episodes", `${fileKey(t)}.json`),
  relayEvents: () => join(stateDir(), "relays", "events.json"),
  quests: (t: string) => join(stateDir(), "quests", `${fileKey(t)}.json`),
  vitals: (t: string) => join(stateDir(), "vitals", `${fileKey(t)}.json`),
  statusForward: (spawn: string) => join(stateDir(), "settings", `${fileKey(spawn)}.statusline.json`),
  /** The previous status line's command as plain text, for the shell fast path (empty: none). */
  statusCommand: (spawn: string) => join(stateDir(), "settings", `${fileKey(spawn)}.statusline.cmd`),
  /** Claude's latest status-line report for a companion terminal, kept by bin/companion-statusline. */
  vitalsRaw: (t: string) => join(stateDir(), "vitals-raw", `${fileKey(t)}.json`),
  subagents: (t: string) => join(stateDir(), "subagents", `${fileKey(t)}.json`),
  status: (t: string) => join(stateDir(), "status", `${fileKey(t)}.json`),
  spawn: (t: string) => join(stateDir(), "spawns", `${fileKey(t)}.json`),
  /** A permission request waiting for an answer in the chat (one per terminal). */
  ask: (t: string) => join(stateDir(), "asks", `${fileKey(t)}.json`),
  /** The chat's answer to a permission request, by request id. */
  answer: (id: string) => join(stateDir(), "answers", `${id.replace(/[^A-Za-z0-9_-]/g, "_")}.json`),
  /** Written by an open companion box every 2 s: someone can answer in the chat. */
  alive: (t: string) => join(stateDir(), "alive", `${fileKey(t)}`),
  /** Claude MessageDisplay flushes that aren't final yet. */
  spool: (t: string) => join(stateDir(), "spool", `${fileKey(t)}.jsonl`),
  settings: (spawnId: string) => join(stateDir(), "settings", `${spawnId}.json`),
  log: () => join(stateDir(), "tap.log"),
};

/** The shell fast path for Claude's MessageDisplay hook. */
export const MD_HOOK = join(REPO, "bin/companion-md");
/** The shell status line: keeps Claude's report for companions and runs the previous status line. */
export const STATUS_HOOK = join(REPO, "bin/companion-statusline");

/** The node + entry point that hooks call back into, independent of PATH. */
export function tapCommand(): string[] {
  return [process.execPath, "--disable-warning=ExperimentalWarning", CLI_ENTRY, "tap"];
}
