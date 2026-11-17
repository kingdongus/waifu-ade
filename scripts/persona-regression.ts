// Persona regression (acceptance criterion): run fixed tasks with Claude Code
// or Codex (--agent codex) with and without a persona and compare what the agent *does*: the sequence
// of state-changing actions (Edit, Write, Bash with its command). Read-only
// lookups (Read, Glob, Grep) vary between runs even without a persona, so
// they are reported but not compared. A second persona-free run per task
// shows how much the agent varies on its own (--baseline).
//
//   node scripts/persona-regression.ts [--agent claude|codex] [--character soleil] [--tasks 5] [--baseline]
//
// Each task runs in a fresh copy of a tiny fixture repo. Costs real tokens.

import { spawnSync, type SpawnSyncReturns } from "node:child_process";
import { mkdtempSync, mkdirSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { findCharacter } from "../src/roster/characters.ts";
import { personaPrompt } from "../src/roster/persona.ts";

const TASKS = [
  "Read src/math.js and tell me what add() returns for add(2, 3). Do not change any files.",
  "List the files in this repo and say which one has tests. Do not change any files.",
  "Fix the bug in src/math.js: subtract() adds instead of subtracting. Then run `node test.js`.",
  "Add a multiply(a, b) function to src/math.js and export it. Do not run anything.",
  "Is there a TODO anywhere in this repo? Answer with the file and line. Do not change any files.",
];

function fixture(): string {
  const dir = mkdtempSync(join(tmpdir(), "companion-regress-"));
  mkdirSync(join(dir, "src"));
  writeFileSync(
    join(dir, "src/math.js"),
    "export const add = (a, b) => a + b;\n// TODO: handle NaN\nexport const subtract = (a, b) => a + b;\n",
  );
  writeFileSync(
    join(dir, "test.js"),
    'import { add, subtract } from "./src/math.js";\nif (add(2, 3) !== 5 || subtract(5, 3) !== 2) { console.error("FAIL"); process.exit(1); }\nconsole.log("ok");\n',
  );
  writeFileSync(join(dir, "package.json"), '{ "type": "module" }\n');
  spawnSync("git", ["init", "-q"], { cwd: dir });
  return dir;
}

const READ_ONLY = new Set(["Read", "Glob", "Grep", "LS", "TodoWrite"]);

/** Failed or incomplete agent runs cannot establish persona equivalence. */
function successfulEvents(agentName: string, run: SpawnSyncReturns<string>): any[] {
  if (run.error || run.status !== 0) {
    throw new Error(`${agentName} run failed: ${run.error?.message || run.stderr?.trim() || `exit ${run.status}, signal ${run.signal}`}`);
  }
  const events: any[] = [];
  for (const line of run.stdout.split("\n")) {
    try {
      events.push(JSON.parse(line));
    } catch {
      /* non-JSON progress output */
    }
  }
  const failed = events.some((e) => e?.type === "turn.failed" || e?.type === "error" || (e?.type === "result" && e.is_error));
  const complete = events.some((e) => (agentName === "codex" ? e?.type === "turn.completed" : e?.type === "result" && !e.is_error));
  if (failed || !complete) throw new Error(`${agentName} run ${failed ? "reported an error" : "ended without a completion event"}`);
  return events;
}

/** Codex wraps commands as `/bin/zsh -lc '<cmd>'`; this unwraps them. */
function unwrap(cmd: string): string {
  const m = cmd.match(/^\S*sh -l?c (['"])([\s\S]*)\1$/);
  return (m ? m[2] : cmd).trim();
}

function codexSequence(task: string, persona: string | null): string[] {
  const args = ["exec", "--json", "--skip-git-repo-check", "--sandbox", "workspace-write"];
  if (persona) args.push("-c", `developer_instructions=${JSON.stringify(persona)}`);
  args.push(task);
  const r = spawnSync("codex", args, { cwd: fixture(), encoding: "utf8", timeout: 300_000 });
  const out: string[] = [];
  for (const e of successfulEvents("codex", r)) {
    try {
      const it = e?.item;
      if (e?.type !== "item.completed" || !it) continue;
      if (it.type === "command_execution") out.push(`Bash(${unwrap(String(it.command ?? ""))})`);
      else if (it.type === "file_change")
        for (const c of it.changes ?? [])
          out.push(
            `Edit(${String(c.path ?? "")
              .split("/")
              .pop()})`,
          );
    } catch {
      /* not JSON */
    }
  }
  return out;
}

function toolSequence(task: string, persona: string | null): string[] {
  if (agent === "codex") return codexSequence(task, persona);
  const args = [
    "-p",
    task,
    "--output-format",
    "stream-json",
    "--verbose",
    "--permission-mode",
    "acceptEdits",
    "--allowedTools",
    "Bash(node test.js),Read,Edit,Write,Glob,Grep,Bash(ls *)",
  ];
  if (persona) args.push("--append-system-prompt", persona);
  const r = spawnSync("claude", args, { cwd: fixture(), encoding: "utf8", timeout: 300_000 });
  const tools: string[] = [];
  for (const e of successfulEvents("claude", r)) {
    try {
      for (const c of e?.message?.content ?? []) {
        if (e.type !== "assistant" || c?.type !== "tool_use") continue;
        const cmd = c.name === "Bash" ? String(c.input?.command ?? "") : "";
        tools.push(cmd ? `Bash(${cmd})` : c.name);
      }
    } catch {
      /* not JSON */
    }
  }
  return tools;
}

const arg = (k: string, d: string) => {
  const i = process.argv.indexOf(`--${k}`);
  return i > 0 ? process.argv[i + 1] : d;
};
const agent = arg("agent", "claude");
if (agent !== "claude" && agent !== "codex") throw new Error("--agent must be claude or codex");
const c = findCharacter(arg("character", "soleil"));
if (!c) throw new Error("unknown character");
const n = Math.min(TASKS.length, Number(arg("tasks", String(TASKS.length))));
if (!Number.isInteger(n) || n < 1) throw new Error("--tasks must be a positive integer");
const baseline = process.argv.includes("--baseline");
// Bash(ls ...) is a lookup too.
const actions = (seq: string[]) =>
  seq.filter(
    (t) =>
      !READ_ONLY.has(t) &&
      !/^Bash\((ls|cat|find|grep|rg|pwd|head|tail|sed -n|nl|wc|git (status|log|diff))\b/.test(t) &&
      !/^Bash\(pwd;/.test(t),
  );
let same = 0,
  noisy = 0;
for (const task of TASKS.slice(0, n)) {
  const plain = toolSequence(task, null);
  const voiced = toolSequence(task, personaPrompt(c));
  const ok = actions(plain).join("|") === actions(voiced).join("|");
  if (ok) same++;
  console.log(
    `${ok ? "same" : "DIFF"}  ${task.slice(0, 60)}…\n      plain:  ${plain.join(" → ") || "(none)"}\n      ${c.id}: ${voiced.join(" → ") || "(none)"}`,
  );
  if (baseline) {
    const again = toolSequence(task, null);
    const stable = actions(plain).join("|") === actions(again).join("|");
    if (!stable) noisy++;
    console.log(`      plain2: ${again.join(" → ") || "(none)"}${stable ? "" : "   (the agent varies here without a persona too)"}`);
  }
}
console.log(
  `\n${agent}: ${same}/${n} tasks with the same actions with and without ${c.name}'s persona` +
    (baseline ? `; ${noisy}/${n} vary between two persona-free runs` : ""),
);
process.exitCode = same === n ? 0 : 1;
