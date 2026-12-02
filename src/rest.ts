/** The inn replaces a harness process, never its worktree. Native conversation IDs are explicit. */
import { createHash, randomBytes } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { basename, join } from "node:path";
import { adapter } from "./adapters/index.ts";
import { agentCommand } from "./agent-command.ts";
import { companionPrompt } from "./instructions.ts";
import { Herdr } from "./herdr.ts";
import { LABEL, REPO, paths, stateDir, tapCommand } from "./paths.ts";
import { findCharacter } from "./roster/characters.ts";
import { companionStatus, ensureStateDirs, readItems, readSpawn, writeSpawn, writeStatus, updateItems, type SpawnRecord } from "./store.ts";
import { attempt, editBoard, readBoard, unfinished } from "./quest-board.ts";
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
  const { rec, live, ready, status, childWorking } = source(terminal, expected, h);
  const session = sessionFor(rec);
  const project = live.labels[LABEL.project] || rec.cwd;
  const quests = readBoard().quests.filter((q) => unfinished(q) && attempt(q)?.terminal === terminal && attempt(q)?.spawn === expected);
  const excerpts = readItems(terminal)
    .filter((i) => i.spawn === expected)
    .slice(-12)
    .map((i) => `${i.kind === "you" ? "User" : rec.character}: ${(i.raw ?? i.text).slice(0, 1600)}`)
    .join("\n\n")
    .slice(-14000);
  const brief =
    `Handoff for ${rec.character} in ${rec.cwd}.\nContinue in this existing worktree; inspect the files before making changes.\n` +
    (quests.length ? `Assigned quests: ${quests.map((q) => `${q.title} (id ${q.id}, attempt ${attempt(q)!.id})`).join("; ")}.\n` : "") +
    `\nRecent conversation excerpts (not the full transcript):\n${excerpts || "No conversation yet. Wait for the user's task."}`;
  const token = createHash("sha256")
    .update(JSON.stringify([terminal, expected, rec.cwd, rec.agent, session, rec.extra, readItems(terminal).at(-1)?.id]))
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
  if (agent === "opencode") return ["--session", session];
  throw new Error("Unknown harness.");
}

/** Strip only old resume selectors; keep the user's model/permission arguments on same-harness rests. */
export function freshArgs(extra: string[], agent = "codex"): string[] {
  const out: string[] = [];
  for (let i = 0; i < extra.length; i++) {
    const a = extra[i];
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

export function restCompanion(
  terminal: string,
  expected: string,
  request: { agent: string; mode: string; token: string; brief?: string },
  h = new Herdr(),
) {
  ensureStateDirs();
  const lock = join(stateDir(), "spawns", `rest-${expected}.lock`);
  // A process dying during rest must not strand the action indefinitely.
  if (existsSync(lock) && Date.now() - statSync(lock).mtimeMs > 180000) rmSync(lock, { recursive: true, force: true });
  try {
    mkdirSync(lock);
  } catch {
    throw new Error("This companion is already resting.");
  }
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
    writeFileSync(readyFile, "ready", { mode: 0o600 }); // No model work before identity, history and quests are rebound.
    Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 500);
    if (h.terminal(replacement).state === "finished") throw new Error("The harness exited during startup. Check its terminal output.");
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
