/** The inn replaces a harness process, never its worktree. Native conversation IDs are explicit. */
import { createHash, randomBytes } from "node:crypto";
import { handoffSnapshot } from "./handoff.ts";
import { rebindRoutineRuns, holdRoutineRuns, retargetRoutines } from "./routines.ts";
import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { basename, join } from "node:path";
import { adapter } from "./adapters/index.ts";
import { agentCommand } from "./agent-command.ts";
import { companionPrompt } from "./instructions.ts";
import { Herdr } from "./herdr.ts";
import { LABEL, REPO, paths, stateDir, tapCommand } from "./paths.ts";
import { findCharacter } from "./roster/characters.ts";
import {
  companionStatus,
  ensureStateDirs,
  listSpawns,
  readItems,
  readSpawn,
  writeSpawn,
  writeStatus,
  updateItems,
  type SpawnRecord,
} from "./store.ts";
import { attempt, editBoard, readBoard, unfinished, type SessionRef } from "./quest-board.ts";
import { claudeChildren, subagentSnapshot, codexSession, type ChildState } from "./subagents.ts";

const validSession = (s: unknown): s is string => typeof s === "string" && /^[a-zA-Z0-9][a-zA-Z0-9_-]{7,159}$/.test(s);
export function sessionFor(rec: SpawnRecord): string | undefined {
  if (validSession(rec.sessionId)) return rec.sessionId;
  if (rec.agent === "claude") {
    try {
      const source = JSON.parse(readFileSync(paths.quests(rec.terminal), "utf8"));
      const id = basename(source.file, ".jsonl");
      if (source.spawn === rec.spawn && existsSync(source.file) && /^[a-f0-9-]{36}$/i.test(id)) return id;
    } catch {}
  }
  // Turns of her own: what a handoff carried over from the session before does not count.
  if (rec.agent === "codex" && readItems(rec.terminal).some((i) => i.spawn === rec.spawn && i.turn && i.ts >= rec.ts - 2000)) {
    // The observer correlates completed turn IDs, not simply the newest session in a folder.
    const file = subagentSnapshot().find((s) => s.terminal === rec.terminal && s.spawn === rec.spawn)?.session;
    if (file) {
      const id = codexSession(readFileSync(file, "utf8"))?.id;
      if (validSession(id)) return id;
    }
  }
  if (rec.agent === "opencode") {
    const dir = join(stateDir(), "transcripts/opencode");
    try {
      for (const f of readdirSync(dir)) {
        const row = JSON.parse(readFileSync(join(dir, f), "utf8").split("\n", 1)[0]);
        if (row.companion?.terminal === rec.terminal && row.companion?.spawn === rec.spawn && validSession(row.id)) return row.id;
      }
    } catch {}
  }
}

function source(terminal: string, expected: string, h: Herdr) {
  if (terminal.includes("/")) throw new Error("Rest is available for local companions.");
  const live = h.terminal(terminal),
    rec = readSpawn(terminal);
  if (!rec || rec.spawn !== expected || live.labels[LABEL.spawn] !== expected)
    throw new Error("This companion changed. Reopen Rest at the inn.");
  if (!existsSync(rec.cwd) || !statSync(rec.cwd).isDirectory())
    throw new Error("The worktree is missing. Rest cannot restore deleted files.");
  const status = companionStatus(live);
  let childWorking = false;
  try {
    const c = JSON.parse(readFileSync(paths.subagents(terminal), "utf8"));
    if (c.spawn === expected) {
      const children: ChildState[] = rec.agent === "claude" ? claudeChildren(rec, c.children) : c.children;
      childWorking = children.some(
        (child) => child.state === "running" || ["blocked", "working"].includes(live.records?.[child.id]?.state ?? ""),
      );
    }
  } catch {}
  const ready = live.state === "finished" || (!childWorking && ["idle", "done", "error"].includes(status ?? ""));
  return { live, rec, ready, status, childWorking };
}

export function restPreview(terminal: string, expected: string, h = new Herdr()) {
  const { rec, live, ready: idle, status, childWorking } = source(terminal, expected, h);
  const session = sessionFor(rec);
  const holder = heldElsewhere(terminal, session, h);
  const ready = idle && !holder;
  const project = live.labels[LABEL.project] || rec.cwd;
  const quests = readBoard().quests.filter((q) => unfinished(q) && attempt(q)?.terminal === terminal && attempt(q)?.spawn === expected);
  const { brief, fingerprint } = handoffSnapshot(rec, project, quests);
  const token = createHash("sha256")
    .update(JSON.stringify([terminal, expected, rec.cwd, rec.agent, session, rec.extra, readItems(terminal).at(-1)?.id, fingerprint]))
    .digest("hex");
  return {
    terminal,
    spawn: expected,
    character: rec.character,
    agent: rec.agent,
    cwd: rec.cwd,
    project,
    session: session ?? null,
    ready,
    reason: ready
      ? ""
      : holder
        ? `This conversation is already open in ${holder.terminal}: that session took over from this one.`
        : childWorking
          ? "A subagent is still working. Let it finish before resting."
          : status === "blocked"
            ? "Answer the pending question or interrupt the companion before resting."
            : "Let the current turn finish, or interrupt it from chat before resting.",
    brief,
    token,
    quests: quests.length,
  };
}

export function resumeArgs(agent: string, session: string): string[] {
  if (!validSession(session)) throw new Error("Invalid conversation ID.");
  if (agent === "claude") return ["--resume", session];
  if (agent === "codex") return ["resume", session];
  if (agent === "antigravity") return ["--conversation", session];
  if (agent === "opencode") return ["--session", session];
  throw new Error("Unknown harness.");
}

/** Strip only old resume selectors; keep the user's model/permission arguments on same-harness rests. */
export function freshArgs(extra: string[], agent = "codex"): string[] {
  const out: string[] = [];
  for (let i = 0; i < extra.length; i++) {
    const a = extra[i];
    if (agent === "antigravity") {
      if (["--conversation", "--prompt-interactive", "-i"].includes(a)) {
        i++;
        continue;
      }
      if (/^(?:--conversation|--prompt-interactive|-i|-r)=/.test(a)) continue;
    }
    if (["--resume", "-r", "--session", "-s", "--session-id", "--prompt"].includes(a)) {
      i++;
      continue;
    }
    if (a === "resume") {
      if (extra[i + 1] && !extra[i + 1].startsWith("-")) i++;
      continue;
    }
    if (["--continue", "--last", "--fork", "--fork-session"].includes(a) || (a === "-c" && agent !== "codex")) continue;
    if (/^--(resume|session|session-id)=/.test(a)) continue;
    out.push(a);
  }
  return out;
}

/** A live waifu other than `terminal` already holding conversation `session`: resuming it again would run two harnesses on it. */
function heldElsewhere(terminal: string, session: string | undefined, h: Herdr): SessionRef | undefined {
  if (!session) return undefined;
  for (const other of listSpawns()) {
    if (other.terminal === terminal || other.sessionId !== session) continue;
    try {
      const t = h.terminal(other.terminal);
      if (t.state === "live" && t.labels[LABEL.spawn] === other.spawn) return { terminal: other.terminal, spawn: other.spawn };
    } catch {}
  }
  return undefined;
}

/** Transfer children and supervision to the replacement. Authorship stays historical. */
export function relinkChildren(from: SessionRef, to: SessionRef, h: Herdr): void {
  const same = (p?: SessionRef) => p?.terminal === from.terminal && p.spawn === from.spawn;
  for (const child of listSpawns()) {
    if (!same(child.parent) || (child.terminal === to.terminal && child.spawn === to.spawn)) continue;
    writeSpawn({ ...child, parent: to });
    try {
      const live = h.terminal(child.terminal);
      if (live.labels[LABEL.spawn] === child.spawn) h.label(child.terminal, { [LABEL.parent]: `${to.terminal}:${to.spawn}` });
    } catch {}
  }
  editBoard((b) => {
    for (const q of b.quests) {
      const a = attempt(q);
      if (!q.dismissed && q.state !== "completed" && a?.supervisors?.some(same)) {
        a.supervisors = a.supervisors.map((s) => (same(s) ? to : s));
        q.revision++;
      }
    }
  });
}

/** Taken while a session is rested or settled: one change at a time. The caller removes it. */
function restLock(spawn: string): string {
  ensureStateDirs();
  const lock = join(stateDir(), "spawns", `rest-${spawn}.lock`);
  // A process dying during rest must not strand the action indefinitely.
  if (existsSync(lock) && Date.now() - statSync(lock).mtimeMs > 180000) rmSync(lock, { recursive: true, force: true });
  try {
    mkdirSync(lock);
  } catch {
    throw new Error("This companion is already resting.");
  }
  return lock;
}

/**
 * A stopped session whose conversation a live waifu already holds was taken over without a Rest (by hand, or by
 * a Rest of an older build): settle it as a Rest would have. What names it moves to the holder (schedules and
 * active runs, quests it was doing, the waifus it spawned, its supervision duties) and its terminal is marked as
 * replaced, so a restart offer never lists it again. Returns the holder, as `rest apply` returns the replacement.
 */
export function settleTakenOver(terminal: string, expected: string, h = new Herdr()) {
  if (terminal.includes("/")) throw new Error("Rest is available for local companions.");
  const locks = [restLock(expected)];
  try {
    const live = h.terminal(terminal),
      rec = readSpawn(terminal);
    if (!rec || rec.spawn !== expected || live.labels[LABEL.spawn] !== expected)
      throw new Error("This companion changed. Reopen Rest at the inn.");
    if (live.state !== "finished") throw new Error("Only a stopped session can be settled.");
    const holder = heldElsewhere(terminal, sessionFor(rec), h);
    // The app dismisses a stopped session only on this answer (`stranded_dismiss`), so its words stay as they are.
    if (!holder) throw new Error("No live waifu holds this conversation.");
    // The holder is not rested or settled meanwhile, and is still the one holding it once locked.
    locks.push(restLock(holder.spawn));
    const still = heldElsewhere(terminal, sessionFor(rec), h);
    if (still?.terminal !== holder.terminal || still.spawn !== holder.spawn) throw new Error("The conversation moved. Try again.");
    const holderRec = readSpawn(holder.terminal)!;
    if ((holderRec.worktree ?? holderRec.cwd) !== (rec.worktree ?? rec.cwd))
      throw new Error(`Its conversation is open in ${holder.terminal}, in another folder: hand its work over there by hand.`);
    const warnings: string[] = [];
    // Every move below is a no-op when repeated, and she is marked only at the end: a settle stopped by any error
    // (a busy lock, a full disk) leaves her on the restart offer, and resuming her again finishes it. Only a routines
    // file that fails to parse or validate, which no retry gets past, is left behind, so it cannot hold her there.
    try {
      retargetRoutines(terminal, expected, holder.terminal, holder.spawn);
    } catch (e) {
      if (!(e instanceof SyntaxError) && !/^Invalid routine/.test((e as Error).message)) throw e;
      warnings.push(
        `Her routines still name the stopped session (${(e as Error).message}). Repair routines.json, then point them at ${holder.terminal} with Edit in Routines.`,
      );
    }
    rebindRoutineRuns(terminal, expected, holder.terminal, holder.spawn);
    editBoard((b) => {
      for (const q of b.quests) {
        const a = attempt(q);
        if (unfinished(q) && a?.terminal === terminal && a.spawn === expected) {
          // As a Rest hands an attempt over: the old session's supervisor and gate are gone.
          a.terminal = holder.terminal;
          a.spawn = holder.spawn;
          delete a.restUntil;
          delete a.gatePid;
          delete a.pid;
          a.ready = true;
          a.claimed = true;
          q.agent = holderRec.agent;
          q.revision++;
          q.updated = Date.now();
        }
      }
    });
    relinkChildren({ terminal, spawn: expected }, holder, h);
    // She keeps her own place in the family: whoever spawned the stopped session is the holder's parent too.
    const fresh = readSpawn(holder.terminal);
    const own = rec.parent?.terminal === holder.terminal && rec.parent.spawn === holder.spawn;
    if (rec.parent && !own && fresh?.spawn === holder.spawn && !fresh.parent) {
      writeSpawn({ ...fresh, parent: rec.parent });
      h.label(holder.terminal, { [LABEL.parent]: `${rec.parent.terminal}:${rec.parent.spawn}` });
    }
    h.label(terminal, { [LABEL.rested]: `${holder.terminal}:${holder.spawn}` });
    return {
      terminal: holder.terminal,
      spawn: holder.spawn,
      agent: holderRec.agent,
      character: holderRec.character,
      settled: true,
      warnings,
    };
  } finally {
    for (const lock of locks) rmSync(lock, { recursive: true, force: true });
  }
}

export function restCompanion(
  terminal: string,
  expected: string,
  request: { agent: string; mode: string; token: string; brief?: string },
  h = new Herdr(),
) {
  const lock = restLock(expected);
  let replacement: string | undefined,
    stopped = false,
    marked = false;
  const nextSpawn = randomBytes(4).toString("hex"),
    readyFile = join(stateDir(), "settings", `rest-${nextSpawn}.ready`);
  try {
    const preview = restPreview(terminal, expected, h),
      { rec, live } = source(terminal, expected, h);
    if (request.token !== preview.token) throw new Error("The conversation changed. Refresh the rest preview first.");
    if (!preview.ready) throw new Error(preview.reason);
    if (!["resume", "handoff"].includes(request.mode)) throw new Error("Choose Resume or Fresh start with handoff.");
    if (request.mode === "resume" && (!preview.session || request.agent !== rec.agent))
      throw new Error("This harness needs a reviewed handoff; it cannot resume another harness's conversation.");
    if (request.mode === "handoff" && (!request.brief?.trim() || request.brief.length > 20000))
      throw new Error("Review a handoff of 1–20,000 characters first.");
    const agent = adapter(request.agent),
      character = findCharacter(rec.character);
    if (!character)
      throw new Error(`${rec.character} is not in the cast any more: build the pack that has this character (waifu pack list).`);
    agent.check?.();
    const command = agentCommand(agent.program); // Fail before stopping anything if not installed.
    companionPrompt(character, preview.project); // Likewise corrupt/oversized memory.
    const extra = [
      ...(request.agent === rec.agent ? freshArgs(rec.extra ?? [], rec.agent) : []),
      ...(request.mode === "resume" ? resumeArgs(agent.id, preview.session!) : []),
    ];
    const context = {
      character,
      cwd: rec.cwd,
      project: preview.project,
      spawn: nextSpawn,
      tap: tapCommand(),
      extra,
      initialTask: request.mode === "handoff" ? `The user reviewed this handoff. Continue from it:\n\n${request.brief}` : undefined,
    };
    const warnings = agent.prepare?.(context) ?? [];
    const launch = agent.launch(context);
    const history = readItems(terminal).filter((i) => i.spawn === expected);
    const archive = join(stateDir(), "archives");
    mkdirSync(archive, { recursive: true, mode: 0o700 });
    writeFileSync(join(archive, `${terminal}-${expected}.jsonl`), history.map((i) => JSON.stringify(i)).join("\n") + "\n", { mode: 0o600 });
    editBoard((b) => {
      for (const q of b.quests) {
        const a = attempt(q);
        if (unfinished(q) && a?.terminal === terminal && a.spawn === expected) {
          a.restUntil = Date.now() + 180000;
          q.revision++;
        }
      }
    });
    marked = true;
    // A final status/identity check closes the preview-to-click race.
    const latest = source(terminal, expected, h);
    if (!latest.ready) throw new Error("The companion started working. Try again when idle.");
    if (restPreview(terminal, expected, h).token !== request.token)
      throw new Error("The handoff context changed. Refresh and review it again.");
    holdRoutineRuns(terminal, expected);
    if (live.state !== "finished") h.stop(terminal);
    stopped = true;
    const launched = h.start(
      ["/bin/sh", join(REPO, "bin/companion-rest-gate"), readyFile, ...(launch.prefix ?? []), ...command, ...launch.argv.slice(1)],
      rec.cwd,
    );
    replacement = launched.terminal;
    const labels = { ...live.labels, [LABEL.agent]: agent.id, [LABEL.spawn]: nextSpawn };
    h.label(replacement, labels);
    writeSpawn({
      ...rec,
      terminal: replacement,
      spawn: nextSpawn,
      agent: agent.id,
      ts: Date.now(),
      settingsFile: launch.settingsFile,
      extra,
      sessionId: request.mode === "resume" ? preview.session! : undefined,
    });
    writeStatus(replacement, { spawn: nextSpawn, ts: Date.now(), status: "idle" });
    updateItems(replacement, nextSpawn, () => history.map((i) => ({ ...i, terminal: replacement!, spawn: nextSpawn, agent: agent.id })));
    editBoard((b) => {
      for (const q of b.quests) {
        const a = attempt(q);
        if (unfinished(q) && a?.terminal === terminal && a.spawn === expected) {
          a.terminal = replacement;
          a.spawn = nextSpawn;
          delete a.restUntil;
          delete a.gatePid;
          delete a.pid;
          a.ready = true;
          a.claimed = true;
          q.agent = agent.id;
          q.revision++;
          q.updated = Date.now();
        }
      }
    });
    rebindRoutineRuns(terminal, expected, replacement, nextSpawn);
    writeFileSync(readyFile, "ready", { mode: 0o600 }); // No model work before identity, history and quests are rebound.
    Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 500);
    if (h.terminal(replacement).state === "finished") throw new Error("The harness exited during startup. Check its terminal output.");
    // Started: what names the old session moves with it (schedules, children, supervision). A failed
    // start above leaves them on the old session, which a retry rests again.
    try {
      retargetRoutines(terminal, expected, replacement, nextSpawn);
    } catch (e) {
      warnings.push(`Routines still name the old session: ${(e as Error).message}`);
    }
    try {
      relinkChildren({ terminal, spawn: expected }, { terminal: replacement, spawn: nextSpawn }, h);
    } catch (e) {
      warnings.push(`Waifus it spawned still name the old session: ${(e as Error).message}`);
    }
    // The old terminal says who took over, so it is never offered for resuming after a restart. It keeps
    // her other labels: the app moves her open chats to the new session instead of saying goodbye.
    try {
      h.label(terminal, { [LABEL.rested]: `${replacement}:${nextSpawn}` });
    } catch (e) {
      warnings.push(`The old terminal could not be marked as replaced: ${(e as Error).message}`);
    }
    return {
      terminal: replacement,
      spawn: nextSpawn,
      agent: agent.id,
      character: rec.character,
      project: preview.project,
      worktree: live.labels[LABEL.worktree] || rec.cwd,
      cwd: rec.cwd,
      warnings,
    };
  } catch (e) {
    if (replacement) {
      try {
        h.stop(replacement);
      } catch {}
    }
    if (marked)
      editBoard((b) => {
        for (const q of b.quests) {
          const a = attempt(q);
          if (
            unfinished(q) &&
            a &&
            ((a.terminal === terminal && a.spawn === expected) || (a.terminal === replacement && a.spawn === nextSpawn))
          ) {
            delete a.restUntil;
            if (stopped) {
              q.state = "failed";
              q.reason = "Inn restart failed. Worktree and conversation were retained.";
            }
            q.revision++;
          }
        }
      });
    throw new Error(`${(e as Error).message}${stopped ? " The original conversation and worktree are retained; you can retry Rest." : ""}`);
  } finally {
    rmSync(lock, { recursive: true, force: true });
  }
}
