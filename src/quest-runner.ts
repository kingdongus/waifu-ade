import { admitSession } from "./memory.ts";
import { castOf, chooseCharacter, type CastMember } from "./cast.ts";
import { spawn as spawnProcess, spawnSync } from "node:child_process";
import { existsSync, readFileSync, realpathSync } from "node:fs";
import { dirname } from "node:path";
import {
  attempt,
  parseEstimate,
  dismissQuest,
  editQuest,
  failQuest,
  postQuest,
  preference,
  questById,
  readBoard,
  reserveQuest,
  launchParent,
  settleAttempt,
  supervisorsOf,
  takeQuest,
  unfinished,
  updateAttempt,
  type Attempt,
  type Quest,
  boardFullness,
} from "./quest-board.ts";
import { spawn } from "./commands.ts";
import { Herdr, findBin, type HcTerminal } from "./herdr.ts";
import { dismissNoticeKey, postNotice, sessionSender } from "./inbox.ts";
import { CLI_ENTRY, LABEL } from "./paths.ts";
import { readSpawn, companionStatus } from "./store.ts";
import { prepareWorkspace } from "./worktrees.ts";

export const QUEST_HELP = `Quest board — shared tasks for later, separate from your current task.
  waifu quest post --title "Short title" --summary "Actionable summary" --effort <1-5|unknown> --impact <1-5|unknown> [--details-file FILE]
  waifu quest list
  waifu quest edit QUEST REVISION [--title "…"] [--summary "…"] [--details-file FILE | --details "…"]
  waifu quest delete QUEST REVISION
  waifu quest take QUEST REVISION
  waifu quest accept QUEST REVISION [CHARACTER|random]
  waifu quest complete QUEST ATTEMPT ["Completion note" | --note-file FILE] [--url PULL_REQUEST_URL]
  waifu quest fail QUEST ATTEMPT ["Why the task cannot continue" | --note-file FILE]
Both estimates are required. Effort: 1 trivial, 5 major. Impact: 1 small benefit, 5 major benefit.
Edit amends an open or failed quest's text (the revision is in \`waifu quest list\`); a running or
completed quest keeps its text. Only the fields given change; an empty --details clears them.
From a companion terminal, edit and delete reach only that companion's project.
Delete takes a quest off the board (the board's Dismiss); a companion already working on it keeps working.
The board holds 500 quests. When it is full, posting fails; from 450 on, list says so in its cleanup
field. Then make room in your project: delete completed quests first, then open or failed ones that
duplicate another or no longer apply; never one that is starting or active.
Take puts an open or failed quest on yourself, in this session and worktree: it turns active at once and
prints the attempt to report with complete or fail. Accept starts another companion on it instead, in a new
worktree at the main project HEAD (the board's Accept; Random by default). From a companion terminal,
take and accept reach only that companion's project. Accept makes the new companion your child.
A launch from the board is independent. Posting a quest alone gives no supervision rights.
Use unknown explicitly when you cannot estimate.
Post from a local companion terminal. Findings should be actionable, relevant to the project,
and outside the current task. Check the board for duplicates. Subagents report to their parent.
Accept/Restart in the board launches the selected companion (Random by default) in a new worktree at the project's base branch (the remote's default branch unless Settings say otherwise).
Complete and fail run from the assigned session, or from a supervisor above it in its lineage (the
companion that spawned it, or one above that). A supervisor can also complete an attempt that
failed because its companion was dismissed after the work landed (say, its pull request merged).
Completion is explicit: finishing a reply does not complete a quest. The completion note is what the user
reads to decide whether to look closer, and it is sent to them as a notice: say what changed, how you
verified it, and what is left open or risky; give the pull request with --url. Use --note-file for more
than a line or two (markdown, up to 4000 characters). Dismiss removes only the
board entry; an already running companion keeps working. Failed worktrees are retained.
`;

const prefix = () => [process.execPath, "--disable-warning=ExperimentalWarning", CLI_ENTRY, "quest"];
function sameAttempt(id: string, token: string) {
  const q = questById(id);
  if (!unfinished(q) || attempt(q)?.id !== token) throw new Error("Quest attempt is no longer active.");
  return q;
}
export function postFromSession(title: string, summary: string, details: string, effort: unknown, impact: unknown, h = new Herdr()) {
  const estimates = { effort: parseEstimate(effort, "Effort"), impact: parseEstimate(impact, "Impact") };
  const terminal = process.env.HC_TERMINAL_ID || "";
  if (!terminal || terminal.includes("/")) throw new Error("Post quests from a local companion terminal.");
  const t = h.terminal(terminal),
    rec = readSpawn(terminal);
  if (!rec || t.state !== "live" || t.labels[LABEL.spawn] !== rec.spawn) throw new Error("No matching live companion session.");
  const workspace = prepareWorkspace(rec.worktree || rec.cwd || "", "", "", false);
  if (!workspace.project || !workspace.worktree) throw new Error("Quest worktrees require a Git project.");
  return postQuest({
    title,
    summary,
    details,
    ...estimates,
    project: workspace.project,
    agent: rec.agent,
    author: rec.character,
    parent: { terminal, spawn: rec.spawn },
  });
}
/** `waifu quest take`: the calling companion takes the quest in its own live session and worktree. */
export function takeFromSession(id: string, revision: number, h = new Herdr()) {
  const terminal = process.env.HC_TERMINAL_ID || "";
  if (!terminal || terminal.includes("/"))
    throw new Error("Take quests from a local companion terminal; to start someone on it, use waifu quest accept.");
  const t = h.terminal(terminal),
    rec = readSpawn(terminal);
  if (!rec || t.state !== "live" || t.labels[LABEL.spawn] !== rec.spawn) throw new Error("No matching live companion session.");
  guardProject(id);
  const worktree = rec.worktree || rec.cwd || "";
  if (!worktree || !existsSync(worktree)) throw new Error("This session has no folder to work in.");
  const q = takeQuest(id, revision, { terminal, spawn: rec.spawn, character: rec.character, worktree }),
    a = attempt(q)!;
  return {
    quest: q.id,
    attempt: a.id,
    state: q.state,
    title: q.title,
    complete: `waifu quest complete ${q.id} ${a.id} --note-file FILE [--url PULL_REQUEST_URL]`,
    note: "Write the completion note to FILE first: what changed, how you verified it, what is left open or risky. The user gets it as a notice.",
    fail: `waifu quest fail ${q.id} ${a.id} "Why the task cannot continue"`,
  };
}
/** "random" means semi-random: a character free everywhere, else free in the quest's project (see cast.ts). */
export function questCharacter(id: string, requested = "random", h = new Herdr()): string {
  if (requested !== "random") return requested;
  let cast: CastMember[] = [];
  try {
    cast = castOf(h.terminals());
  } catch {
    /* no listing: anyone free everywhere is still a fair pick */
  }
  return chooseCharacter(cast, { project: questById(id).project }).id;
}
/** Capture the caller before detaching the launcher. App helpers clear HC_TERMINAL_ID. */
export function reserveFromSession(id: string, revision: number, character: string, h: Herdr) {
  const caller = guardProject(id);
  if (caller) {
    const live = h.terminal(caller.terminal);
    if (live.state !== "live" || live.labels[LABEL.spawn] !== caller.spawn) throw new Error("No matching live companion session.");
  }
  return reserveQuest(id, revision, questCharacter(id, character, h), caller);
}

export function acceptQuest(id: string, revision: number, character = "random", h = new Herdr()) {
  const q = reserveFromSession(id, revision, character, h),
    a = attempt(q)!;
  try {
    const child = spawnProcess(prefix()[0], [...prefix().slice(1), "perform", id, a.id], { detached: true, stdio: "ignore" });
    child.on("error", (e) => failQuest(id, a.id, `Could not start quest launcher: ${e.message}`));
    child.unref();
  } catch (e) {
    failQuest(id, a.id, String(e));
    throw e;
  }
  return q;
}
export function questTask(q: Quest): string {
  const a = attempt(q)!;
  return `Quest assignment: ${q.title}\n\n${q.summary}\n\n${q.details}\n\nWork in this isolated worktree. Complete the task, verify it, and commit significant work. When it is done, push your branch and open a pull request (if the repository has a remote), unless the quest says otherwise. Do not merge it, do not force-push, and do not push to the main branch. If you need clarification, ask the user and wait; do not mark the quest complete.\nAfter the work is actually complete, write a completion note for the user (what changed, how you verified it, what is left open or risky; markdown, a few short paragraphs at most) to a file and run:\nwaifu quest complete ${q.id} ${a.id} --note-file FILE [--url PULL_REQUEST_URL]\nThe note is stored with the quest and sent to the user as a notice. If you cannot continue, run:\nwaifu quest fail ${q.id} ${a.id} "Reason"\nThese commands must run from your assigned companion session.`;
}
export function performQuest(id: string, token: string, h = new Herdr()) {
  let ownsLaunch = false;
  try {
    const q = sameAttempt(id, token),
      a = attempt(q)!;
    if (
      !updateAttempt(id, token, (_q, a) => {
        if (a.pid) throw new Error("This attempt already has a launcher; it will not be launched twice.");
        a.pid = process.pid;
      })
    )
      return;
    ownsLaunch = true;
    admitSession();
    spawn(
      {
        // The harness is chosen as for any waifu started at random: her own choice in Settings if it is enabled
        // and installed, else one of the enabled, installed harnesses at random. The harness of the session that
        // posted the quest (`q.agent`) is a record of who wrote it, not a choice: it may be one the user turned off.
        agent: "random",
        cwd: q.project,
        character: a.character,
        plannedSpawn: a.spawn,
        worktreeName: a.name,
        parent: launchParent(q, a) ?? null,
        initialTask: questTask(q),
        gate: {
          argv: [...prefix(), "gate", id, token, "--"],
          beforeLaunch: () => {
            sameAttempt(id, token);
          },
          receipt: () => {
            // A lost IPC response can still leave a gate waiting. Never create a second terminal.
            const deadline = Date.now() + 2000;
            do {
              const receipt = attempt(sameAttempt(id, token))?.terminal;
              if (receipt) return receipt;
              Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 50);
            } while (Date.now() < deadline);
            return undefined;
          },
          ready: (terminal) => {
            const ok = updateAttempt(id, token, (_q, current) => {
              if (current.terminal && current.terminal !== terminal) throw new Error("Quest gate terminal does not match launch result.");
              current.terminal = terminal;
              current.ready = true;
            });
            if (!ok) throw new Error("Quest was dismissed or restarted during launch.");
          },
        },
      },
      h,
    );
  } catch (e) {
    if (ownsLaunch) failQuest(id, token, `${(e as Error).message}. Any created worktree was retained.`);
  }
}
/** Runs inside Herdr, before the agent. Keeps stdin/stdout attached to its terminal. */
export function questGate(id: string, token: string, argv: string[]): number {
  const terminal = process.env.HC_TERMINAL_ID || "";
  if (!terminal || !argv.length) throw new Error("Quest gate requires a terminal and agent argv.");
  if (
    !updateAttempt(id, token, (_q, a) => {
      if (a.terminal && a.terminal !== terminal) throw new Error("Another terminal already owns this attempt.");
      a.terminal = terminal;
      a.gatePid = process.pid;
    })
  )
    return 1;
  const deadline = Date.now() + 120000;
  while (Date.now() < deadline) {
    let q: Quest;
    try {
      q = sameAttempt(id, token);
    } catch {
      return 1;
    }
    const a = attempt(q)!;
    if (a.ready) {
      if (readSpawn(terminal)?.spawn !== a.spawn) {
        failQuest(id, token, "Quest session binding was lost before startup.");
        return 1;
      }
      const claimed = updateAttempt(id, token, (q, a) => {
        if (a.claimed || a.terminal !== terminal) throw new Error("Quest task was already delivered.");
        a.claimed = true;
        q.state = "active";
      });
      if (!claimed) return 1;
      // Terminal signals also reach the child. Keep its supervisor alive to record exit.
      const ignore = () => {};
      process.on("SIGINT", ignore);
      process.on("SIGTERM", ignore);
      const result = spawnSync(findBin(argv[0]) || argv[0], argv.slice(1), { stdio: "inherit" });
      process.off("SIGINT", ignore);
      process.off("SIGTERM", ignore);
      const current = attempt(questById(id));
      if (current?.terminal === terminal && current.spawn === a.spawn)
        failQuest(
          id,
          token,
          result.error
            ? `Agent launch failed: ${result.error.message}`
            : `Agent exited (${result.status ?? result.signal}) before reporting quest completion.`,
          { terminal, spawn: a.spawn },
        );
      return result.status ?? 1;
    }
    Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 100);
  }
  failQuest(id, token, "Quest startup timed out before session initialization. Worktree retained; Restart creates a fresh attempt.");
  return 1;
}
const NOT_YOURS = "Only the assigned quest session, or a supervisor above it in its lineage, can report this attempt.";
/** The longest completion note (or reason for a failure): what a notice's body holds. */
export const NOTE_MAX = 4000;
const noteError = `Include a note of 1–${NOTE_MAX} characters.`;
/** A note the inbox would refuse (terminal colour codes, mostly) is refused here, before the quest changes. */
function checkNote(note: string): void {
  if (!note.trim() || note.length > NOTE_MAX) throw new Error(noteError);
  if (/[\x00-\x08\x0b\x0c\x0e-\x1f]/.test(note))
    throw new Error("The note must be plain text or markdown: remove control characters such as colour codes.");
}

/**
 * Tells the user that a quest was reported complete or failed: a notice from the session that reported
 * it, carrying the note. One notice for each quest, replaced by a later report. Never the reason a
 * report fails: the quest's state is already written.
 */
function announce(q: Quest, completed: boolean, url: string | undefined, h: Herdr): void {
  try {
    const title = `Quest ${completed ? "completed" : "failed"}: ${q.title}`.replace(/[\x00-\x1f\s]+/g, " ").slice(0, 120);
    // An earlier report's notice, whoever sent it, no longer says where the quest stands.
    dismissNoticeKey(`quest:${q.id}`);
    postNotice(
      sessionSender(h),
      { kind: completed ? "done" : "needs-you", title, body: (q.reason ?? "").slice(0, 4000), url, key: `quest:${q.id}` },
      Date.now(),
      false,
    );
  } catch {
    /* no live session to speak for, or a note the inbox refuses: the quest still says it */
  }
}

/** A report from the assigned session or a supervisor: the quest's state, its note, and a notice to the user. */
export function reportQuest(id: string, token: string, result: string, completed: boolean, h = new Herdr(), url?: string) {
  if (url && !/^https?:\/\/\S+$/.test(url)) throw new Error("--url takes a single http(s) link.");
  const before = questById(id).state;
  const settled = settle(id, token, result, completed, h);
  // A repeated report of a quest already settled says nothing new.
  if (settled.state !== before) announce(settled, completed, url, h);
  return settled;
}

function settle(id: string, token: string, result: string, completed: boolean, h: Herdr) {
  const q = questById(id),
    a = attempt(q),
    terminal = process.env.HC_TERMINAL_ID;
  if (!a || a.id !== token || !terminal) throw new Error(NOT_YOURS);
  if (a.terminal !== terminal || readSpawn(terminal)?.spawn !== a.spawn) return superviseQuest(q, a, terminal, result, completed, h);
  if (completed && q.state === "completed") return q; // Lost response retry.
  if (q.state !== "active" || !a.claimed) throw new Error("Quest is not active.");
  checkNote(result);
  const live = h.terminal(terminal);
  if (live.state !== "live" || live.labels[LABEL.spawn] !== a.spawn || !existsSync(a.worktree))
    throw new Error("Quest session or worktree is no longer live.");
  if (
    !updateAttempt(id, token, (q) => {
      q.state = completed ? "completed" : "failed";
      q.reason = result.trim();
    })
  )
    throw new Error("Quest changed while reporting.");
  return questById(id);
}
/**
 * A report from a session above the performer in its lineage (the delegator, or one above it): it
 * may complete the attempt, also once it failed because its performer was dismissed, or fail it. The
 * leaderboard still credits the performer. Like the project guard, this trusts the terminal id.
 */
function superviseQuest(q: Quest, a: Attempt, terminal: string, result: string, completed: boolean, h: Herdr) {
  const rec = terminal.includes("/") ? null : readSpawn(terminal);
  if (!rec || !supervisorsOf(a).some((s) => s.terminal === terminal && s.spawn === rec.spawn)) throw new Error(NOT_YOURS);
  checkNote(result);
  const live = h.terminal(terminal);
  if (live.state !== "live" || live.labels[LABEL.spawn] !== rec.spawn) throw new Error("No matching live companion session.");
  return settleAttempt(q.id, a.id, completed, `${result.trim()} (reported by ${rec.character})`);
}
/** `listed`: a terminal listing to reuse; null when listing failed (quests keep their states), undefined to list here. */
export function boardSnapshot(h = new Herdr(), listed?: HcTerminal[] | null) {
  let live: ReturnType<Herdr["terminals"]> | undefined,
    warning = "";
  const before = readBoard();
  if (before.quests.some((q) => !q.dismissed && attempt(q))) {
    if (listed === null) warning = "Herdr unavailable; keeping last quest states.";
    else
      try {
        live = listed ?? h.terminals();
      } catch {
        warning = "Herdr unavailable; keeping last quest states.";
      }
  }
  for (const q of before.quests) {
    const a = attempt(q);
    if (!unfinished(q) || !a || (a.restUntil ?? 0) > Date.now()) continue;
    if (q.state === "active") {
      let gateGone = false;
      if (a.gatePid) {
        try {
          process.kill(a.gatePid, 0);
        } catch (e: any) {
          gateGone = e.code === "ESRCH";
        }
      }
      if (gateGone)
        failQuest(q.id, a.id, "Quest worker supervisor exited before completion.", { terminal: a.terminal ?? "", spawn: a.spawn });
      else if (!existsSync(a.worktree))
        failQuest(q.id, a.id, "Worktree was deleted before completion.", { terminal: a.terminal ?? "", spawn: a.spawn });
      else if (
        live &&
        (!live.some((t) => t.address === a.terminal && t.state === "live") ||
          live.some((t) => t.address === a.terminal && LABEL.spawn in t.labels && t.labels[LABEL.spawn] !== a.spawn))
      )
        failQuest(q.id, a.id, "Assigned companion stopped or was replaced before completion.", {
          terminal: a.terminal ?? "",
          spawn: a.spawn,
        });
    } else if (Date.now() - a.ts > 180000) {
      // Invalidating the attempt also prevents a delayed gate from ever starting its agent.
      failQuest(q.id, a.id, "Quest startup did not finish. Any created worktree was retained; Restart uses a new attempt.");
    }
  }
  const b = readBoard();
  // Every completion, dismissed from the board or not, summed per finisher and project for the leaderboard:
  // a count, and the sum and number of the effort and impact estimates that were given.
  const completed: Record<string, Completion> = {};
  for (const q of b.quests) {
    const character = q.state === "completed" ? attempt(q)?.character : undefined;
    if (!character) continue;
    const g = (completed[`${character}\n${q.project}`] ??= { character, project: q.project, count: 0, effort: [0, 0], impact: [0, 0] });
    g.count++;
    for (const k of ["effort", "impact"] as const) {
      const v = q[k];
      if (typeof v === "number") {
        g[k][0] += v;
        g[k][1]++;
      }
    }
  }
  return {
    preferences: b.preferences,
    warning,
    // For a waifu reading the list: room to make before the board refuses posts.
    cleanup: boardFullness(b.quests.filter((q) => !q.dismissed).length),
    completed: Object.values(completed),
    quests: b.quests
      .filter((q) => !q.dismissed)
      .map((q) => {
        const a = attempt(q),
          session = a && live?.find((t) => t.address === a.terminal && t.state === "live" && t.labels[LABEL.spawn] === a.spawn);
        return {
          ...q,
          effort: q.effort ?? "unknown",
          impact: q.impact ?? "unknown",
          attempts: undefined,
          attempt: a,
          canJump: Boolean(session),
          needsYou: !!session && companionStatus(session) === "blocked",
        };
      }),
  };
}
/** Completed quests of one companion in one project: how many, and the sum and number of their estimates. */
export interface Completion {
  character: string;
  project: string;
  count: number;
  effort: [number, number];
  impact: [number, number];
}
/** `--flag value` pairs, only the allowed flags; anything else shows the help. */
function parseFlags(args: string[], allowed: string[]): Record<string, string> {
  const fields: Record<string, string> = {};
  for (let i = 0; i < args.length; i += 2) {
    if (!allowed.includes(args[i]) || args[i + 1] === undefined) throw new Error(QUEST_HELP);
    fields[args[i]] = args[i + 1];
  }
  return fields;
}

/**
 * Run inside a companion's terminal, edit and delete reach only that companion's project: an agent
 * sharpens its own project's quests, never another's. A remote companion is refused, as for posting.
 * The user (a shell, the board, the app) is not gated. This is a guard for cooperating agents, not a
 * security boundary: the terminal id comes from the environment the agent runs in.
 */
function guardProject(id: string) {
  const terminal = process.env.HC_TERMINAL_ID || "";
  if (terminal.includes("/")) throw new Error("Change quests from a local companion terminal.");
  const rec = terminal ? readSpawn(terminal) : null;
  if (!rec) return;
  const real = (p: string) => {
    try {
      return realpathSync(p);
    } catch {
      return p;
    }
  };
  // The project is the main checkout: the parent of the repository's common Git directory (one git call).
  const common = spawnSync("git", ["-C", rec.worktree || rec.cwd || ".", "rev-parse", "--path-format=absolute", "--git-common-dir"], {
    encoding: "utf8",
  });
  // As prepareWorkspace derives a quest's project: the resolved common directory's parent.
  const project = common.status === 0 ? dirname(real(common.stdout.trim())) : "";
  if (!project || real(questById(id).project) !== project) throw new Error("A companion can change only its own project's quests.");
  return { terminal, spawn: rec.spawn };
}

export function questCLI(args: string[]): unknown {
  const [cmd, id, arg, ...rest] = args;
  if (!cmd || cmd === "help" || cmd === "--help") return { help: QUEST_HELP };
  if (cmd === "list") return boardSnapshot();
  if (cmd === "accept" || cmd === "take") {
    if (!id || !/^\d+$/.test(arg ?? "")) throw new Error(QUEST_HELP);
    if (cmd === "take") return takeFromSession(id, Number(arg));
    return acceptQuest(id, Number(arg), rest[0] || "random");
  }
  if (cmd === "dismiss" || cmd === "delete") {
    if (!id || !/^\d+$/.test(arg ?? "")) throw new Error(QUEST_HELP);
    guardProject(id);
    return dismissQuest(id, Number(arg));
  }
  if (cmd === "edit") {
    if (!id || !/^\d+$/.test(arg ?? "")) throw new Error(QUEST_HELP);
    const fields = parseFlags(rest, ["--title", "--summary", "--details", "--details-file"]);
    guardProject(id);
    if ("--details" in fields && "--details-file" in fields) throw new Error("Give --details or --details-file, not both.");
    const details = "--details-file" in fields ? readFileSync(fields["--details-file"], "utf8") : fields["--details"];
    return editQuest(id, Number(arg), { title: fields["--title"], summary: fields["--summary"], details });
  }
  if (cmd === "preference") return preference(id, arg === "true");
  if (cmd === "perform") {
    performQuest(id, arg);
    return { done: true };
  }
  if (cmd === "gate") {
    process.exitCode = questGate(id, arg, rest[0] === "--" ? rest.slice(1) : rest);
    return undefined;
  }
  if (cmd === "complete" || cmd === "fail") {
    // The note in words, or from a file; a pull request's link beside it.
    const words: string[] = [],
      flags: Record<string, string> = {};
    for (let i = 0; i < rest.length; i++) {
      if (rest[i] === "--note-file" || rest[i] === "--url") {
        if (!rest[i + 1]) throw new Error(`${rest[i]} needs a value.`);
        flags[rest[i]] = rest[++i];
      } else if (/^--[a-z]/.test(rest[i]) && words.length === 0) throw new Error(`Unknown option ${rest[i]}. ${QUEST_HELP}`);
      else words.push(rest[i]);
    }
    if ("--note-file" in flags && words.length) throw new Error("Give the note in words or with --note-file, not both.");
    if ("--url" in flags && cmd === "fail") throw new Error("--url goes with complete.");
    const note = "--note-file" in flags ? readFileSync(flags["--note-file"], "utf8") : words.join(" ");
    return reportQuest(id, arg, note, cmd === "complete", undefined, flags["--url"]);
  }
  if (cmd === "post") {
    const fields = parseFlags(args.slice(1), ["--title", "--summary", "--details-file", "--effort", "--impact"]);
    const details = fields["--details-file"] ? readFileSync(fields["--details-file"], "utf8") : "";
    return postFromSession(fields["--title"] || "", fields["--summary"] || "", details, fields["--effort"], fields["--impact"]);
  }
  throw new Error(QUEST_HELP);
}
