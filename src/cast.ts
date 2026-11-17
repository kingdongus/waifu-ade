// Which character a new companion gets when nobody asked for one by name.
// Semi-random: a character nobody plays anywhere; failing that, one absent
// from the target project; failing that, one absent from the target
// worktree; failing that, anyone. Never "the next one in the list".

import { randomInt } from "node:crypto";
import { readFileSync, realpathSync } from "node:fs";
import { join, resolve } from "node:path";
import { home, waifuHome } from "./paths.ts";
import { LABEL } from "./paths.ts";
import type { HcTerminal } from "./herdr.ts";
import { ROSTER, type Character } from "./roster/characters.ts";

/** Unfinished companion terminals, local and remote. */
export function companions(terminals: HcTerminal[]): HcTerminal[] {
  return terminals.filter((t) => t.state !== "finished" && t.labels[LABEL.character]);
}

/** One companion that is on stage, and where. Remote paths belong to another machine: they never match a local folder. */
export interface CastMember {
  character: string;
  project?: string;
  worktree?: string;
  remote?: boolean;
}
export interface Stage {
  project?: string;
  worktree?: string;
}

export function castOf(terminals: HcTerminal[]): CastMember[] {
  return companions(terminals).map((t) => ({
    character: t.labels[LABEL.character],
    project: t.labels[LABEL.project] || undefined,
    worktree: t.labels[LABEL.worktree] || t.cwd || undefined,
    remote: t.address.includes("/") || undefined,
  }));
}

/** A folder as the file system knows it, once per path. */
const norm = (p: string) => {
  const x = p.startsWith("~") ? join(home(), p.slice(1)) : p;
  try {
    return realpathSync(x);
  } catch {
    return resolve(x);
  }
};
/** `a` is `b` or lies under it. */
const within = (a: string | undefined, b: string | undefined) => Boolean(a && b && (a === b || a.startsWith(`${b}/`)));

/** Missing entries (including newly installed characters) are enabled by default. */
export function randomRoster(): Character[] {
  let disabled: string[] = [];
  try {
    const settings = JSON.parse(readFileSync(join(waifuHome(), "app-settings.json"), "utf8"));
    disabled = settings.disabled_characters ?? [];
    if (!Array.isArray(disabled) || disabled.some((id) => typeof id !== "string")) throw Error("Invalid disabled characters");
  } catch (e: any) {
    if (e.code !== "ENOENT") throw Error(`Cannot read roster preferences: ${e.message}`);
  }
  const excluded = new Set(disabled);
  return ROSTER.filter((c) => !excluded.has(c.id));
}

export function chooseCharacter(cast: CastMember[], stage: Stage = {}, random: (n: number) => number = randomInt): Character {
  const roster = randomRoster();
  if (!roster.length) throw Error("No characters are enabled for random spawning. Enable a character in Settings → Companions → Roster.");
  const project = stage.project ? norm(stage.project) : undefined,
    worktree = stage.worktree ? norm(stage.worktree) : undefined;
  const placed = cast.map((m) => ({
    character: m.character,
    local: !m.remote,
    project: m.project && !m.remote ? norm(m.project) : undefined,
    worktree: m.worktree && !m.remote ? norm(m.worktree) : undefined,
  }));
  // Someone whose folder lies in the worktree is in it (a subfolder counts), and so in its project, whatever their labels say.
  const inWorktree = (m: (typeof placed)[number]) => m.local && within(m.worktree, worktree);
  const inProject = (m: (typeof placed)[number]) => m.local && (within(m.project, project) || within(m.worktree, project) || inWorktree(m));
  const busy = (where: (m: (typeof placed)[number]) => boolean) => new Set(placed.filter(where).map((m) => m.character));
  const tiers = [busy(() => true), ...(project ? [busy(inProject)] : []), ...(worktree ? [busy(inWorktree)] : [])];
  for (const taken of tiers) {
    const free = roster.filter((c) => !taken.has(c.id));
    if (free.length) return free[random(free.length)];
  }
  return roster[random(roster.length)];
}
