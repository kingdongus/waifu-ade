// Only explicit, successful task-tool reports become quests. Never infer from prose.
import { readFileSync, statSync } from "node:fs";
export interface Quest {
  id: string;
  text: string;
  status: "pending" | "in_progress" | "completed";
}
const status = (s: unknown): s is Quest["status"] => ["pending", "in_progress", "completed"].includes(String(s));
export function questsFrom(text: string, agent: "claude" | "codex"): Quest[] | null {
  let tasks: Quest[] | null = null;
  const calls = new Map<string, any>(),
    applied = new Set<string>();
  const snapshot = (rows: any) => {
    if (
      !Array.isArray(rows) ||
      rows.length > 200 ||
      rows.some((r) => !status(r.status) || typeof (r.content ?? r.step ?? r.subject) !== "string")
    )
      return;
    tasks = rows.map((r, i) => ({ id: String(r.id ?? i), text: (r.content ?? r.step ?? r.subject).slice(0, 1000), status: r.status }));
  };
  for (const line of text.split("\n")) {
    let e: any;
    try {
      e = JSON.parse(line);
    } catch {
      continue;
    }
    if (agent === "codex") {
      const p = e.type === "response_item" ? e.payload : null;
      if (p?.type === "function_call" && /^(functions\.)?update_plan$/.test(p.name)) {
        try {
          calls.set(p.call_id, JSON.parse(p.arguments));
        } catch {}
      }
      if (
        p?.type === "function_call_output" &&
        calls.has(p.call_id) &&
        !applied.has(p.call_id) &&
        typeof p.output === "string" &&
        /Plan updated/i.test(p.output)
      ) {
        snapshot(calls.get(p.call_id).plan);
        applied.add(p.call_id);
      }
      continue;
    }
    if (!Array.isArray(e.message?.content)) continue;
    for (const p of e.message.content) {
      if (p.type === "tool_use" && ["TodoWrite", "TaskCreate", "TaskUpdate", "TaskList"].includes(p.name)) calls.set(p.id, p);
      if (p.type !== "tool_result" || p.is_error || !calls.has(p.tool_use_id) || applied.has(p.tool_use_id)) continue;
      applied.add(p.tool_use_id);
      const call = calls.get(p.tool_use_id),
        input = call.input ?? {};
      const result =
        typeof p.content === "string"
          ? p.content
          : (p.content ?? [])
              .filter((b: any) => b.type === "text")
              .map((b: any) => b.text)
              .join("\n");
      if (call.name === "TodoWrite") snapshot(input.todos);
      if (call.name === "TaskCreate" && typeof input.subject === "string") {
        const id = result.match(/Task #(\d+) created/i)?.[1];
        if (id)
          tasks = [
            ...((tasks as Quest[] | null) ?? []).filter((t: Quest) => t.id !== id),
            { id, text: input.subject.slice(0, 1000), status: "pending" as const },
          ].slice(-200);
      }
      if (call.name === "TaskUpdate" && tasks) {
        const id = String(input.taskId);
        if (input.status === "deleted") tasks = tasks.filter((t) => t.id !== id);
        else
          tasks = tasks.map((t) =>
            t.id === id
              ? {
                  ...t,
                  ...(status(input.status) ? { status: input.status } : {}),
                  ...(typeof input.subject === "string" ? { text: input.subject.slice(0, 1000) } : {}),
                }
              : t,
          );
      }
    }
  }
  return tasks;
}
export function readQuests(file: string, agent: "claude" | "codex") {
  try {
    if (statSync(file).size > 32 * 1024 * 1024) return null;
    return questsFrom(readFileSync(file, "utf8"), agent);
  } catch {
    return null;
  }
}
