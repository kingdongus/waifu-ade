#!/usr/bin/env node
import { clearings, describeClearings, removeClearing } from "./clearings.ts";
import { routineCLI } from "./routines.ts";
import { waifudexDispatchCLI } from "./waifudex-dispatch.ts";
import { setupAntigravity } from "./antigravity-plugin.ts";
import { harnessCatalog } from "./harness-settings.ts";
import { memoryCLI } from "./memories.ts";
import { inventoryCLI, type Submitter } from "./key-items.ts";
import { restPreview, restCompanion, settleTakenOver } from "./rest.ts";
import { Herdr } from "./herdr.ts";
import { peerDirectory } from "./peers.ts";
import { questCLI } from "./quest-runner.ts";
import { NOTIFY_HELP, dismissNoticeKey, listNotices, notifyFromSession, postNotice, sessionSender, setNoticeState } from "./inbox.ts";
import { readFileSync as readText } from "node:fs";
// waifu: give coding agents in Herdr a companion character.

import { renameWorktree, nukePreview, startNuke, readNukeJob, performNuke } from "./workspace-admin.ts";
import { examine } from "./examine.ts";
import {
  workspaceRows,
  addProjectWorktree,
  addToWorktree,
  dismiss,
  doctor,
  install,
  listRows,
  release,
  say,
  spawn,
  uninstall,
  broadcast,
} from "./commands.ts";
import { setLocked } from "./lock.ts";
import { ROSTER, findCharacter } from "./roster/characters.ts";
import { personaPrompt } from "./roster/persona.ts";
import { tapMain } from "./tap.ts";
import { subagentSnapshot } from "./subagents.ts";
import { observe } from "./observe.ts";
import { artStatus, importArt } from "./art.ts";
import { packCLI } from "./pack-command.ts";
import { shellQuote } from "./adapters/claude.ts";
import {
  WAIFU_BIN,
  GATE_NOTE,
  RULE,
  admitSession,
  describe,
  gateCommand,
  gateWatch,
  gated,
  isHeavy,
  rememberGated,
  runCommand,
  snapshot,
} from "./memory.ts";

const HELP = `waifu — the command line of Waifu ADE: start, list and stop the waifus the app shows

  waifu spawn <claude|codex|opencode|antigravity|random> [--cwd DIR] [--character ID] [--no-worktree | --worktree-name NAME] [--base default|head|BRANCH] [-- AGENT ARGS...]
      start a waifu in herdr-core; the app shows it
  waifu antigravity setup          install or refresh the local agy plugin for Waifu ADE
  waifu memory help                retrieve character memories and propose learnings
  waifu inventory help             manage the Key Items library (list, create, edit, move, delete)
  waifu quest help                 shared quest board: post, list, edit, delete, complete, fail
  waifu notify <kind> "title" [--body TEXT | --body-file FILE] [--url URL] [--key KEY]
                                   a notice for the user: pr, needs-you, done, subtasks, info
  waifu inbox [--all] [--json]     the notices; waifu inbox read|dismiss <id|all>
  waifu project-add <terminal> <spawn>  new worktree with a random companion in this project
  waifu add <terminal>             add a random companion to this companion’s worktree
  waifu rest preview|apply <terminal> <spawn>  restart in place with resume or reviewed handoff
  waifu rest settle <terminal> <spawn>         hand a stopped session taken over elsewhere to its holder
  waifu dismiss <terminal> <spawn>  stop one companion; preserve worktree and archive chat
  waifu release <terminal>         free a character without stopping its agent
  waifu lock|unlock [<terminal> [<spawn>]]  a locked waifu cannot be dismissed or released
                                   (from a waifu's terminal: only its own lock)
  waifu peers [--project] [--terminal ADDRESS]  live companions sharing your worktree (JSON)
  waifu ls                         live companions
  waifu broadcast <text> [--all] [--json]  one message to every top-level companion (--all: everyone), as from you
  waifu roster                     the characters
  waifu persona <id>               print a character's persona prompt
  waifu say <terminal> <text>      put a line in a waifu's chat (testing)
  waifu art import <dir> [--dry-run]
                                   bring in portrait art: <dir>/<character>/<state>.png
                                   (idle working blocked done error; optional talk blink)
  waifu art status                 where each character's portraits come from
  waifu pack help                  your own waifus in packs outside the repository: list, new, build
  waifu run -- <command...>        run a heavy command (type-check, tests, build) once the memory and processor allocations have room for it
  waifu allocation [--json]        the memory and processor allocations, what is in use, and the commands running or waiting
  waifu clearings [project] [--json] the project's waifu worktrees: pull request, CI, and which may be cleaned up
  waifu routine help               create routines; list schedules, history and report outcomes
  waifu install                    write the helpers the app calls and link waifu into ~/.local/bin
  waifu uninstall                  remove the link (state is kept)
  waifu doctor                     check the setup
  waifu tap ...                    hook entry point (used by agents, not people)
`;

/**
 * Refuses what only the user may do when called from a waifu's terminal (`HC_TERMINAL_ID`): an agent there
 * could otherwise start sessions with looser permissions, replace a peer's session or delete a worktree.
 * The app runs its helpers without that variable, and a terminal of your own has none.
 */
export function userOnly(what: string): void {
  if (process.env.HC_TERMINAL_ID)
    throw new Error(`${what} is for you, not for a waifu: run it from the app or from a terminal of your own.`);
}

function flags(args: string[]): { pos: string[]; opt: Record<string, string | true>; extra: string[] } {
  const pos: string[] = [],
    opt: Record<string, string | true> = {};
  const dd = args.indexOf("--");
  const extra = dd >= 0 ? args.slice(dd + 1) : [];
  const main = dd >= 0 ? args.slice(0, dd) : args;
  for (let i = 0; i < main.length; i++) {
    const a = main[i];
    if (a.startsWith("--")) {
      const [k, v] = a.slice(2).split("=", 2);
      if (v !== undefined) opt[k] = v;
      else if (["no-worktree", "no-bin", "json", "help", "dry-run", "project", "all"].includes(k)) opt[k] = true;
      else opt[k] = main[++i] ?? "";
    } else pos.push(a);
  }
  return { pos, opt, extra };
}

function table(rows: string[][], head: string[]): string {
  const all = [head, ...rows];
  const w = head.map((_, i) => Math.max(...all.map((r) => (r[i] ?? "").length)));
  return all
    .map((r) =>
      r
        .map((c, i) => (c ?? "").padEnd(w[i]))
        .join("  ")
        .trimEnd(),
    )
    .join("\n");
}

export function main(argv: string[]): number {
  const [cmd, ...rest] = argv;
  if (cmd === "routine") {
    console.log(JSON.stringify(routineCLI(rest)));
    return 0;
  }
  if (cmd === "harnesses") {
    console.log(JSON.stringify(harnessCatalog()));
    return 0;
  }
  if (cmd === "memory") {
    // An unverified proposal is announced from the session that made it; one that cannot be placed is still listed in Memories.
    const review = (key: string, title: string, body: string) => {
      postNotice(sessionSender(), { kind: "needs-you", title, body, key }, Date.now(), false);
    };
    console.log(
      JSON.stringify(
        memoryCLI(rest, !rest.length || rest[0] === "help" || rest[0] === "policy" ? undefined : peerDirectory().self, review),
      ),
    );
    return 0;
  }
  if (cmd === "inventory") {
    const explicit = rest.includes("--project"),
      help = !rest.length || rest[0] === "help";
    let project: string | undefined;
    if (!explicit && !help) {
      try {
        project = peerDirectory().self.project;
      } catch {
        /* Library is also available outside companion terminals. */
      }
    }
    // Inside a companion's terminal the caller is that companion, whose changes wait for the user's review.
    // Looked up only when a change is asked for; the notice comes from the same session.
    const from = (): Submitter | undefined => {
      const terminal = process.env.HC_TERMINAL_ID || "";
      if (!terminal) return undefined;
      let sender: ReturnType<typeof sessionSender> | undefined;
      try {
        sender = sessionSender();
      } catch {
        /* Not a live local session: still a companion's terminal, with nobody to announce it. */
      }
      return {
        by: { terminal, spawn: sender?.spawn ?? "", character: sender?.character ?? "", project: project ?? (sender?.project || null) },
        notify: (key, title, body) => {
          postNotice(sender ?? sessionSender(), { kind: "needs-you", title, body, key }, Date.now(), false);
        },
      };
    };
    console.log(JSON.stringify(inventoryCLI(rest, project, from, dismissNoticeKey)));
    return 0;
  }
  if (cmd === "quest") {
    const result = questCLI(rest);
    if (result !== undefined) console.log(JSON.stringify(result));
    return process.exitCode ? Number(process.exitCode) : 0;
  }
  if (cmd === "clearings") {
    // `waifu clearings <project> [--json]`: the review; `waifu clearings remove <project> <path> <commit>`: one removal.
    if (rest[0] === "remove") {
      userOnly("Removing a worktree");
      if (rest.length !== 4) throw new Error("usage: waifu clearings remove <project> <worktree> <commit>");
      console.log(JSON.stringify(removeClearing(rest[1], rest[2], rest[3])));
      return 0;
    }
    const project = rest.find((a) => !a.startsWith("--")) ?? process.cwd();
    const report = clearings(project);
    console.log(rest.includes("--json") ? JSON.stringify(report) : describeClearings(report));
    return 0;
  }
  if (cmd === "worktree-admin") {
    const [action, ...args] = rest;
    if (["delete", "perform"].includes(action ?? "")) userOnly("Deleting a worktree");
    let result: unknown;
    if (action === "rename" && args.length === 3) result = renameWorktree(args[0], args[1], args[2]);
    else if (action === "inspect" && args.length === 2) result = nukePreview(args[0], args[1]);
    else if (action === "delete" && args.length === 4) result = startNuke(args[0], args[1], args[2], args[3]);
    else if (action === "status" && args.length === 1) result = readNukeJob(args[0]);
    else if (action === "perform" && args.length === 1) {
      performNuke(args[0]);
      return 0;
    } else throw new Error("Invalid worktree-admin action or arguments.");
    console.log(JSON.stringify(result));
    return 0;
  }
  if (cmd === "examine") {
    if (rest.length !== 4) throw new Error("usage: waifu examine <terminal> <spawn> <reference> <open|reveal>");
    console.log(JSON.stringify(examine(rest[0], rest[1], rest[2], rest[3])));
    return 0;
  }
  if (cmd === "tap") return tapMain(rest);
  if (cmd === "run") {
    // Waits for room in the memory and processor allocations, then runs: the exit code comes when the command ends.
    runCommand(rest).then(
      (code) => (process.exitCode = code),
      (e) => {
        console.error(`waifu run: ${(e as Error).message}`);
        process.exitCode = 1;
      },
    );
    return 0;
  }
  if (cmd === "gate" || cmd === "gate-watch") {
    // `waifu gate [id] && <command>`: waits for room, then a watcher keeps the shell's command to the allocation.
    (cmd === "gate" ? gateCommand(rest) : gateWatch(rest)).then(
      (code) => (process.exitCode = code),
      (e) => {
        console.error(`waifu ${cmd}: ${(e as Error).message}`);
        process.exitCode = 0; // never stand in the way of the command
      },
    );
    return 0;
  }
  if (cmd === "gate-hook") {
    // Claude Code's PreToolUse hook for Bash: a heavy command gets the gate in front of it.
    const input = JSON.parse(readText(0, "utf8") || "{}");
    const command = input.tool_input?.command;
    if (input.tool_name !== "Bash" || typeof command !== "string" || !isHeavy(command)) return 0;
    const next = gated(command, shellQuote(WAIFU_BIN), rememberGated(command, typeof input.cwd === "string" ? input.cwd : process.cwd()));
    if (!next) return 0;
    console.log(
      JSON.stringify({
        hookSpecificOutput: {
          hookEventName: "PreToolUse",
          updatedInput: { ...input.tool_input, command: next },
          additionalContext: GATE_NOTE,
        },
      }),
    );
    return 0;
  }
  if (cmd === "allocation") {
    const s = snapshot();
    console.log(rest.includes("--json") ? JSON.stringify({ ...s, rule: RULE }) : describe(s));
    return 0;
  }
  const { pos, opt, extra } = flags(rest);
  switch (cmd) {
    case "waifudex-dispatch":
      console.log(JSON.stringify(waifudexDispatchCLI(pos)));
      return 0;
    case "spawn": {
      const agent = pos[0];
      if (!agent) {
        console.error("usage: waifu spawn <claude|codex|opencode|antigravity|random> [--cwd DIR] [--character ID]");
        return 2;
      }
      if (extra.length) userOnly("Passing launch options to the harness (after --)");
      // A flag this command does not know would take the next word as its value: refuse it.
      const unknown = Object.keys(opt).filter((k) => !["cwd", "character", "no-worktree", "worktree-name", "base", "json"].includes(k));
      if (unknown.length || pos.length > 1) {
        console.error(`waifu spawn: unknown ${unknown.length ? `option --${unknown[0]}` : `argument ${pos[1]}`}. See waifu help.`);
        return 2;
      }
      admitSession();
      const r = spawn({
        agent,
        cwd: typeof opt.cwd === "string" ? opt.cwd : undefined,
        character: typeof opt.character === "string" ? opt.character : undefined,
        worktree: opt["no-worktree"] !== true,
        worktreeName: typeof opt["worktree-name"] === "string" ? opt["worktree-name"] : undefined,
        base: typeof opt.base === "string" ? opt.base : undefined,
        extra,
      });
      if (opt.json)
        console.log(
          JSON.stringify({
            agent: r.agent,
            terminal: r.terminal,
            character: r.character.id,
            warnings: r.warnings,
            cwd: r.cwd,
            worktree: r.worktree,
            branch: r.branch,
            base: r.base,
          }),
        );
      else {
        console.log(`${r.character.name} is on ${r.agent} in ${r.terminal}.`);
        console.log(`${r.cwd}${r.branch ? ` (${r.branch})` : ""}`);
        for (const w of r.warnings) console.error(`warning: ${w}`);
      }
      return 0;
    }
    case "project-add": {
      if (pos.length !== 2) throw new Error("usage: waifu project-add <terminal> <spawn>");
      admitSession();
      const result = addProjectWorktree(pos[0], pos[1]);
      console.log(
        JSON.stringify({
          terminal: result.terminal,
          character: result.character.id,
          worktree: result.worktree,
          branch: result.branch,
          base: result.base,
          warnings: result.warnings,
        }),
      );
      return 0;
    }
    case "add": {
      if (pos.length !== 1) throw new Error("usage: waifu add <terminal>");
      admitSession();
      const result = addToWorktree(pos[0]);
      console.log(JSON.stringify({ terminal: result.terminal, character: result.character.id, warnings: result.warnings }));
      return 0;
    }
    case "rest": {
      if (pos.length !== 3 || !["preview", "apply", "settle"].includes(pos[0]))
        throw new Error(
          "Usage: waifu rest preview|apply|settle <terminal> <spawn> [--agent claude|codex|opencode|antigravity --mode resume|handoff --token TOKEN --brief-file FILE]",
        );
      if (pos[0] === "settle") {
        userOnly("Settling a waifu's stopped session (rest settle)");
        console.log(JSON.stringify(settleTakenOver(pos[1], pos[2])));
        return 0;
      }
      if (pos[0] === "apply") {
        userOnly("Restarting a waifu (rest apply)");
        // Resting a finished session (after a restart) starts a harness and stops none: it waits for room.
        if (new Herdr().terminal(pos[1]).state === "finished") admitSession();
      }
      const result =
        pos[0] === "preview"
          ? restPreview(pos[1], pos[2])
          : restCompanion(pos[1], pos[2], {
              agent: String(opt.agent ?? ""),
              mode: String(opt.mode ?? ""),
              token: String(opt.token ?? ""),
              brief: typeof opt["brief-file"] === "string" ? readText(opt["brief-file"], "utf8") : undefined,
            });
      console.log(JSON.stringify(result));
      return 0;
    }
    case "dismiss": {
      if (pos.length !== 2) throw new Error("usage: waifu dismiss <terminal> <spawn>");
      console.log(JSON.stringify(dismiss(pos[0], pos[1])));
      return 0;
    }
    case "lock":
    case "unlock": {
      const terminal = pos[0] ?? process.env.HC_TERMINAL_ID;
      if (!terminal || pos.length > 2) throw new Error(`usage: waifu ${cmd} [<terminal> [<spawn>]]`);
      console.log(JSON.stringify(setLocked(terminal, cmd === "lock", pos[1])));
      return 0;
    }
    case "release": {
      if (!pos[0]) {
        console.error("usage: waifu release <terminal>");
        return 2;
      }
      for (const n of release(pos[0])) console.log(n);
      return 0;
    }
    case "peers": {
      if (pos.length) throw new Error("Usage: waifu peers [--project] [--terminal ADDRESS]");
      console.log(JSON.stringify(peerDirectory(typeof opt.terminal === "string" ? opt.terminal : undefined, Boolean(opt.project))));
      return 0;
    }
    case "ls": {
      const rows = listRows();
      if (opt.json) console.log(JSON.stringify(rows));
      else
        console.log(
          rows.length
            ? table(rows, ["TERMINAL", "CHARACTER", "AGENT", "STATUS", "FOLDER"])
            : "No companions running. Start one: waifu spawn claude",
        );
      return 0;
    }
    case "observe":
      console.log(JSON.stringify(observe()));
      return 0;
    case "workspaces":
      console.log(JSON.stringify(workspaceRows()));
      return 0;
    case "subagents":
      console.log(JSON.stringify(subagentSnapshot()));
      return 0;
    case "roster":
      console.log(
        table(
          ROSTER.map((c) => [c.id, c.name, c.tagline]),
          ["ID", "NAME", ""],
        ),
      );
      return 0;
    case "persona": {
      const c = findCharacter(pos[0] ?? "");
      if (!c) {
        console.error(`usage: waifu persona <${ROSTER.map((r) => r.id).join("|")}>`);
        return 2;
      }
      console.log(personaPrompt(c));
      return 0;
    }
    case "broadcast": {
      if (!pos.length) {
        console.error("usage: waifu broadcast <text> [--all] [--json]");
        return 2;
      }
      const results = broadcast(pos.join(" "), undefined, { everyone: Boolean(opt.all) });
      if (opt.json) console.log(JSON.stringify(results));
      else if (!results.length) console.log("No companions running.");
      else
        console.log(
          table(
            results.map((r) => [r.terminal, r.character, r.ok ? (r.started === false ? "queued" : "sent") : `failed: ${r.error}`]),
            ["TERMINAL", "CHARACTER", "RESULT"],
          ),
        );
      return results.every((r) => r.ok) ? 0 : 1;
    }
    case "notify": {
      if (!pos.length || opt.help) {
        console.error(NOTIFY_HELP);
        return pos.length ? 0 : 2;
      }
      if (typeof opt.body === "string" && typeof opt["body-file"] === "string") {
        console.error("Give --body or --body-file, not both.");
        return 2;
      }
      const body =
        typeof opt["body-file"] === "string" ? readText(opt["body-file"], "utf8") : typeof opt.body === "string" ? opt.body : undefined;
      const notice = notifyFromSession({
        kind: pos[0],
        title: pos.slice(1).join(" "),
        body,
        url: typeof opt.url === "string" ? opt.url : undefined,
        key: typeof opt.key === "string" ? opt.key : undefined,
      });
      console.log(JSON.stringify({ id: notice.id, kind: notice.kind, state: notice.state }));
      return 0;
    }
    case "inbox": {
      if (pos[0] === "read" || pos[0] === "dismiss") {
        if (!pos[1]) {
          console.error("usage: waifu inbox read|dismiss <id|all>");
          return 2;
        }
        console.log(JSON.stringify({ changed: setNoticeState(pos[1], pos[0] === "read" ? "read" : "dismissed") }));
        return 0;
      }
      const notices = listNotices(Boolean(opt.all));
      if (opt.json) console.log(JSON.stringify(notices));
      else if (!notices.length) console.log("No notices.");
      else
        console.log(
          table(
            notices.map((n) => [n.id, n.state, n.kind, `${n.character} (${n.terminal})`, n.title]),
            ["ID", "STATE", "KIND", "FROM", "TITLE"],
          ),
        );
      return 0;
    }
    case "say": {
      if (pos.length < 2) {
        console.error("usage: waifu say <terminal> <text> [--character ID]");
        return 2;
      }
      say(pos[0], pos.slice(1).join(" "), typeof opt.character === "string" ? opt.character : undefined);
      return 0;
    }
    case "art": {
      if (pos[0] === "status") {
        for (const l of artStatus()) console.log(l);
        return 0;
      }
      if (pos[0] !== "import" || !pos[1]) {
        console.error("usage: waifu art import <dir> [--dry-run] | waifu art status");
        return 2;
      }
      const { checks, written } = importArt(pos[1], { dryRun: opt["dry-run"] === true });
      for (const c of checks) {
        console.log(`${c.id}: ${c.files.length} file(s), ${c.size} ${c.kind ? `(${c.kind})` : ""}`);
        for (const p of c.problems) console.log(`  problem: ${p}`);
        for (const w of c.warnings) console.log(`  note: ${w}`);
      }
      if (checks.some((c) => c.problems.length)) {
        console.error("Nothing imported: fix the problems above.");
        return 1;
      }
      if (opt["dry-run"] === true) {
        console.log("Dry run: nothing written.");
        return 0;
      }
      console.log(`Imported. ${written.length} portrait file(s) rebuilt. Restart the app to see them.`);
      return 0;
    }
    case "pack":
      return packCLI(pos);
    case "antigravity":
      if (rest.length !== 1 || rest[0] !== "setup") throw Error("Usage: waifu antigravity setup");
      userOnly("Installing the Antigravity plugin");
      console.log(setupAntigravity());
      return 0;
    case "install":
      for (const n of install({ bin: opt["no-bin"] !== true })) console.log(n);
      return 0;
    case "uninstall":
      for (const n of uninstall()) console.log(n);
      return 0;
    case "doctor": {
      const checks = doctor();
      for (const c of checks)
        console.log(`${c.ok === true ? "ok  " : c.ok === "warn" ? "warn" : "FAIL"}  ${c.what.padEnd(16)} ${c.detail}`);
      return checks.some((c) => c.ok === false) ? 1 : 0;
    }
    case undefined:
    case "help":
    case "--help":
    case "-h":
      console.log(HELP);
      return 0;
    default:
      console.error(`unknown command ${JSON.stringify(cmd)}\n\n${HELP}`);
      return 2;
  }
}
