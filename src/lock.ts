// Locking a companion: while locked, nothing ends it (dismiss, release, a worktree removal) until it is
// unlocked. The lock is a label on its terminal, so it moves with a rest and ends with the session.
import { LABEL } from "./paths.ts";
import { Herdr } from "./herdr.ts";
import { findCharacter } from "./roster/characters.ts";

/** Whether a terminal's companion is locked against dismissal. */
export function isLocked(t: { labels: Record<string, string> } | null | undefined): boolean {
  return Boolean(t?.labels[LABEL.locked]);
}

/** The error for an action that would end a locked companion. */
export function lockedError(t: { labels: Record<string, string> }, what: string): Error {
  const name = findCharacter(t.labels[LABEL.character])?.name ?? t.labels[LABEL.character] ?? "This waifu";
  return new Error(`${name} is locked: unlock ${name} before ${what}.`);
}

/**
 * Locks or unlocks one local companion. Locked, it cannot be dismissed, released or stopped for a worktree
 * removal. From a companion's terminal only that companion's own lock can change: one waifu never locks or
 * unlocks another.
 */
export function setLocked(terminal: string, locked: boolean, expectedSpawn?: string, h = new Herdr()) {
  if (terminal.includes("/")) throw new Error("Only a local waifu can be locked.");
  const from = process.env.HC_TERMINAL_ID;
  if (from !== undefined && from !== terminal)
    throw new Error("A waifu cannot lock or unlock another waifu: only the user can, in the app or their own shell.");
  const target = h.terminal(terminal);
  if (
    !target ||
    target.state === "finished" ||
    !target.labels[LABEL.character] ||
    (expectedSpawn && target.labels[LABEL.spawn] !== expectedSpawn)
  )
    throw new Error("This companion session has changed. Refresh the party and try again.");
  h.label(terminal, { [LABEL.locked]: locked ? "1" : "" });
  return { terminal, spawn: target.labels[LABEL.spawn] ?? "", locked };
}
