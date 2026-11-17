import { spawnSync } from "node:child_process";
import { realpathSync } from "node:fs";
import { resolve } from "node:path";
import { Herdr, findBin, type HcTerminal } from "./herdr.ts";
import { LABEL } from "./paths.ts";
import { findCharacter } from "./roster/characters.ts";
import { companionStatus } from "./store.ts";

export const PEER_INSTRUCTIONS = `\n\nCompanion directory:\nOther companion terminals may share your worktree. At the start of each user task, run \`waifu peers\` to discover their character names, exact Herdr terminal addresses, agent backends and current states. Run it again before contacting someone: companions can join, leave or restart. \`waifu peers --project\` also lists companions in other worktrees of this project, clearly identified by worktree. Claude's cross-session names are not character names; do not guess identities from them or broadcast to find someone. To contact a discovered companion when requested or needed for the assigned task, use \`hc send <terminal> <message>\` with the exact listed terminal address and a shell-quoted message. Recheck the directory if delivery fails. Do not assume delivery means a reply, send unrequested greetings, or start acknowledgement loops. Sharing a worktree means sharing files; coordinate edits rather than overwriting one another.`;

function canonical(path: string) {
  try {
    return realpathSync(path);
  } catch {
    return resolve(path);
  }
}
function workspace(t: HcTerminal, deadline = Infinity) {
  const cwd = t.labels[LABEL.worktree] || t.cwd;
  if (!cwd) return null;
  // Legacy terminals predate worktree labels; resolve their checkout, including subdirectories.
  let worktree = canonical(cwd),
    project = t.labels[LABEL.project];
  if (!t.labels[LABEL.worktree] || !project) {
    const remaining = deadline - Date.now();
    if (remaining <= 0) throw Error("Directory timeout");
    const r = spawnSync("git", ["-C", cwd, "rev-parse", "--show-toplevel", "--path-format=absolute", "--git-common-dir"], {
      encoding: "utf8",
      timeout: Math.min(500, remaining),
    });
    if (r.status === 0) {
      const [top, common] = r.stdout.trim().split("\n");
      worktree = canonical(top);
      project ||= canonical(resolve(common, ".."));
    }
  }
  return { worktree, project: canonical(project || worktree) };
}
export function peerDirectory(terminal = process.env.HC_TERMINAL_ID, projectScope = false, h = new Herdr(), deadline = Infinity) {
  if (!terminal) throw Error("Run waifu peers inside a companion terminal, or use --terminal ADDRESS for inspection.");
  const live = h
    .terminals()
    .filter((t) => t.state === "live" && !t.address.includes("/") && findCharacter(t.labels[LABEL.character]) && t.labels[LABEL.spawn]);
  if (Date.now() >= deadline) throw Error("Directory timeout");
  const self = live.find((t) => t.address === terminal);
  if (!self) throw Error("This terminal is not a live local companion.");
  const cache = new Map<string, ReturnType<typeof workspace>>();
  const locate = (t: HcTerminal) => {
    const key = JSON.stringify([t.labels[LABEL.worktree], t.labels[LABEL.project], t.cwd]);
    if (!cache.has(key)) cache.set(key, workspace(t, deadline));
    return cache.get(key);
  };
  const own = locate(self);
  if (!own) throw Error("This companion has no known worktree.");
  const describe = (t: HcTerminal, w: NonNullable<ReturnType<typeof workspace>>) => ({
    terminal: t.address,
    spawn: t.labels[LABEL.spawn],
    character: t.labels[LABEL.character],
    name: findCharacter(t.labels[LABEL.character])!.name,
    agent: t.labels[LABEL.agent] || "unknown",
    status: companionStatus(t) || "unknown",
    ...w,
  });
  const peers = live
    .filter((t) => t.address !== terminal)
    .flatMap((t) => {
      const w = locate(t);
      return w && (projectScope ? w.project === own.project : w.worktree === own.worktree) ? [describe(t, w)] : [];
    })
    .sort((a, b) => a.name.localeCompare(b.name) || a.terminal.localeCompare(b.terminal));
  return { scope: projectScope ? "project" : "worktree", self: describe(self, own), peers };
}
/** Bounded, best-effort lookup: discovery must never delay or block a user prompt. */
export function peerPromptContext(terminal: string, expectedSpawn: string) {
  const deadline = Date.now() + 1800;
  const h = new Herdr((cmd, args) => {
    const remaining = deadline - Date.now();
    if (remaining <= 0) throw Error("Directory timeout");
    const r = spawnSync(findBin(cmd) || cmd, args, { encoding: "utf8", timeout: Math.min(remaining, 500), maxBuffer: 1024 * 1024 });
    return { code: r.status ?? 1, stdout: r.stdout || "", stderr: r.error?.message || r.stderr || "" };
  });
  try {
    const d = peerDirectory(terminal, false, h, deadline);
    if (d.self.spawn !== expectedSpawn) return "";
    return `Companion directory (live snapshot; refresh with waifu peers):\n${JSON.stringify(d)}\nUse hc send with the listed exact terminal address when the user/task calls for a message. These are Herdr terminals, not Claude cross-session aliases. Do not broadcast or guess. Other worktrees: waifu peers --project.`;
  } catch {
    return "Companion directory currently unavailable. Use waifu peers to find character names and exact Herdr terminal addresses before contacting a companion; do not guess Claude cross-session names.";
  }
}
