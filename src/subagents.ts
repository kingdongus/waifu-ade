// Read-only snapshots for the HUD. Only lifecycle metadata leaves the transcript,
// plus Codex's open questions to the user, which observe.ts acts on.
import { readQuests, type Quest } from "./quests.ts";
import { claudeVitals, codexVitalReport, codexVitalsFromReport, type Vitals } from "./vitals.ts";
import { readdirSync, readFileSync, statSync } from "node:fs";
import { section } from "./jsonl.ts";
import { basename, join } from "node:path";
import { home, paths } from "./paths.ts";
import { listSpawns, readItems, type SpawnRecord } from "./store.ts";
import { fileStamp, ObserverCache } from "./observer-cache.ts";
import { questionState, type QuestionState } from "./codex-questions.ts";
export interface ChildState {
  id: string;
  name: string;
  state: "running" | "done" | "interrupted" | "unknown";
}
/** A killed Claude agent can leave a start hook without a stop hook. Its own transcript
 * ends with Claude's interruption record; a resumed agent has newer entries instead. */
export function claudeChildren(spawn: SpawnRecord, children: (ChildState & { startedAt?: number })[]): ChildState[] {
  if (!children.some((c) => c.state === "running")) return children;
  let file: string;
  try {
    const source = JSON.parse(readFileSync(paths.quests(spawn.terminal), "utf8"));
    if (source.spawn !== spawn.spawn || !spawn.sessionId || basename(source.file) !== spawn.sessionId + ".jsonl") return children;
    file = source.file;
  } catch {
    return children;
  }
  return children.map((child) => {
    if (child.state !== "running" || !/^[a-zA-Z0-9_-]+$/.test(child.id)) return child;
    try {
      const transcript = join(file.slice(0, -".jsonl".length), "subagents", `agent-${child.id}.jsonl`);
      const last = JSON.parse(section(transcript, true, 16384).trimEnd().split("\n").at(-1) ?? "");
      const content = last.message?.content;
      if (
        last.agentId === child.id &&
        last.sessionId === spawn.sessionId &&
        last.isSidechain === true &&
        Date.parse(last.timestamp) >= (child.startedAt ?? spawn.ts) &&
        last.type === "user" &&
        last.message?.role === "user" &&
        Array.isArray(content) &&
        content.length === 1 &&
        content[0]?.type === "text" &&
        content[0].text === "[Request interrupted by user]"
      ) {
        return { ...child, state: "interrupted" };
      }
    } catch {
      // A missing, partial or unreadable transcript cannot establish that the agent stopped.
    }
    return child;
  });
}

export function codexSession(text: string) {
  try {
    const e = JSON.parse(text.split("\n", 1)[0]);
    return e.type === "session_meta" ? e.payload : null;
  } catch {
    return null;
  }
}
export function codexChildState(text: string, since: number): ChildState["state"] {
  let state: ChildState["state"] = "unknown";
  for (const line of text.split("\n")) {
    let e: any;
    try {
      e = JSON.parse(line);
    } catch {
      continue;
    }
    if (e.type !== "event_msg" || Date.parse(e.timestamp) < since || !Number.isFinite(Date.parse(e.timestamp))) continue;
    if (e.payload?.type === "task_started") state = "running";
    if (e.payload?.type === "task_complete") state = "done";
    if (e.payload?.type === "turn_aborted") state = "interrupted";
  }
  return state;
}
function turnIds(text: string): string[] {
  const ids = new Set<string>();
  for (const line of text.split("\n")) {
    let e: any;
    try {
      e = JSON.parse(line);
    } catch {
      continue;
    }
    const p = e.payload;
    const id = p?.internal_chat_message_metadata_passthrough?.turn_id ?? p?.turn_id;
    if (typeof id === "string") ids.add(id);
  }
  return [...ids];
}
function sessionHeader(text: string) {
  const meta = codexSession(text);
  if (!meta) return null;
  return {
    id: meta.id,
    cwd: meta.cwd,
    since: Date.parse(meta.timestamp),
    child: Boolean(meta.thread_source === "subagent" || meta.source?.subagent),
    // Codex's own reviewer of a session's commands (its "guardian"): a thread of the session, but no helper of the waifu's.
    review: meta.thread_source === "guardian_review" || meta.source?.subagent?.other === "guardian",
    parent: meta.parent_thread_id ?? meta.source?.subagent?.thread_spawn?.parent_thread_id,
    name: String(meta.agent_path?.split("/").at(-1) || meta.agent_nickname || "Subagent").slice(0, 60),
    turns: turnIds(text),
  };
}
function filesSince(root: string, since: number): string[] {
  const out: string[] = [];
  const entries = (p: string) => {
    try {
      return readdirSync(p);
    } catch {
      return [];
    }
  };
  for (const y of entries(root).filter((n) => /^\d{4}$/.test(n)))
    for (const m of entries(join(root, y)).filter((n) => /^\d{2}$/.test(n)))
      for (const d of entries(join(root, y, m)).filter((n) => /^\d{2}$/.test(n))) {
        if (Date.parse(`${y}-${m}-${d}T23:59:59Z`) < since - 86400000) continue;
        const dir = join(root, y, m, d);
        for (const f of entries(dir)) if (f.startsWith("rollout-") && f.endsWith(".jsonl")) out.push(join(dir, f));
      }
  return out;
}
export function subagentSnapshot() {
  const cache = new ObserverCache("subagents", 6);
  const spawns = listSpawns();
  const codex = spawns.filter((s) => s.agent === "codex");
  const sessions: { meta: NonNullable<ReturnType<typeof sessionHeader>>; file: string; stamp: string }[] = [];
  if (codex.length)
    for (const file of filesSince(
      join(process.env.CODEX_HOME || join(home(), ".codex"), "sessions"),
      Math.min(...codex.map((s) => s.ts)),
    )) {
      try {
        const stamp = fileStamp(file),
          meta = cache.get(`head:${file}`, stamp, () => sessionHeader(section(file)));
        if (meta) sessions.push({ meta, file, stamp });
      } catch {}
    }
  const byId = new Map(sessions.map((s) => [s.meta.id, s]));
  const tail = (s: (typeof sessions)[number]) => {
    try {
      return cache.get(`tail:${s.file}`, s.stamp, () => {
        const text = section(s.file, true);
        return {
          turns: turnIds(text),
          state: codexChildState(text, s.meta.since),
          vitals: codexVitalReport(text),
          questions: questionState(text),
        };
      });
    } catch {
      return { turns: [] as string[], state: "unknown" as const, vitals: null, questions: null as QuestionState | null };
    }
  };
  const questsFor = (file: string, agent: "codex" | "claude") => {
    try {
      return cache.get(`quests:${agent}:${file}`, fileStamp(file), () => readQuests(file, agent));
    } catch {
      return null;
    }
  };
  const rows = spawns.map((spawn) => {
    let children: ChildState[] = [],
      available = false;
    let quests: Quest[] | null = null;
    let vitals: Vitals | null = null;
    let questions: QuestionState | null | undefined; // Codex only: what its session file says about questions to the user
    let usageChildren: string[] = [];
    let sessionId: string | undefined;
    let session: string | undefined; // Codex only: the companion's own session file, once it is known
    if (spawn.agent === "codex") {
      let turns: string[] = [];
      try {
        turns = cache.get(`turns:${spawn.terminal}:${spawn.spawn}`, fileStamp(paths.messages(spawn.terminal)), () =>
          readItems(spawn.terminal)
            // Her own turns only. After a handoff the log begins with the session before's messages, under
            // this spawn: their turn ids are another harness's and would match no Codex session, ever.
            .filter((i) => i.spawn === spawn.spawn && i.kind === "say" && i.turn && i.ts >= spawn.ts - 2000)
            .map((i) => i.turn!),
        );
      } catch {}
      const candidates = sessions.filter(
        (s) => !s.meta.child && !s.meta.review && s.meta.cwd === spawn.cwd && s.meta.since >= spawn.ts - 2000,
      );
      const confirmed = spawn.sessionId ? byId.get(spawn.sessionId) : undefined;
      let roots =
        confirmed && !confirmed.meta.child && !confirmed.meta.review
          ? [confirmed]
          : candidates.filter((s) => turns.some((t) => s.meta.turns.includes(t) || tail(s).turns.includes(t)));
      // Before the first turn ends no turn id links a session to the companion: the only session started in its folder since the spawn is it.
      if (!roots.length && !turns.length && candidates.length === 1) roots = candidates;
      questions = roots.length === 1 ? tail(roots[0]).questions : null;
      if (roots.length === 1) {
        available = true;
        session = roots[0].file;
        sessionId = roots[0].meta.id;
        quests = questsFor(roots[0].file, "codex");
        vitals = codexVitalsFromReport(tail(roots[0]).vitals);
        const root = roots[0].meta.id;
        const belongs = (meta: (typeof roots)[number]["meta"]) => {
          const seen = new Set();
          let parent = meta.parent;
          while (parent && !seen.has(parent)) {
            if (parent === root) return true;
            seen.add(parent);
            parent = byId.get(parent)?.meta.parent;
          }
          return false;
        };
        const descendants = sessions.filter((s) => s.meta.child && !s.meta.review && belongs(s.meta));
        // The display cap must not discard spending by earlier helpers.
        usageChildren = descendants.map((s) => s.meta.id);
        children = descendants.slice(-20).map((s) => ({ id: s.meta.id, name: s.meta.name, state: tail(s).state }));
      }
    } else if (spawn.agent === "opencode") {
      available = true;
      try {
        const data = JSON.parse(readFileSync(paths.vitals(spawn.terminal), "utf8"));
        if (data.spawn === spawn.spawn) vitals = data;
      } catch {}
      try {
        const data = JSON.parse(readFileSync(paths.subagents(spawn.terminal), "utf8"));
        if (data.spawn === spawn.spawn) children = data.children;
      } catch {}
      try {
        const data = JSON.parse(readFileSync(paths.quests(spawn.terminal), "utf8"));
        if (data.spawn === spawn.spawn) quests = data.quests;
      } catch {}
    } else if (spawn.agent === "claude") {
      // Claude's latest status-line report, kept by the shell hook: vitals are computed here, not per report.
      let raw: any = null,
        reportedAt = 0;
      try {
        const file = paths.vitalsRaw(spawn.terminal);
        raw = JSON.parse(readFileSync(file, "utf8"));
        reportedAt = statSync(file).mtimeMs;
        if (raw?.spawn !== spawn.spawn || !raw.report) raw = null;
      } catch {}
      if (raw) {
        vitals = claudeVitals(raw.report, Math.round(reportedAt) || Date.now());
        if (typeof raw.report.transcript_path === "string") quests = questsFor(raw.report.transcript_path, "claude");
      } else {
        try {
          const data = JSON.parse(readFileSync(paths.vitals(spawn.terminal), "utf8"));
          if (data.spawn === spawn.spawn) vitals = data;
        } catch {}
      }
      if (!quests)
        try {
          const data = JSON.parse(readFileSync(paths.quests(spawn.terminal), "utf8"));
          if (data.spawn === spawn.spawn) quests = questsFor(data.file, "claude");
        } catch {}
      try {
        const data = JSON.parse(readFileSync(paths.subagents(spawn.terminal), "utf8"));
        if (data.spawn === spawn.spawn) {
          available = true;
          children = claudeChildren(spawn, data.children);
        }
      } catch {}
    }
    return {
      terminal: spawn.terminal,
      spawn: spawn.spawn,
      agent: spawn.agent,
      available,
      children,
      vitals,
      quests,
      ...(questions !== undefined ? { questions } : {}),
      ...(session ? { session, sessionId, usageChildren } : {}),
    };
  });
  cache.flush();
  return rows;
}
