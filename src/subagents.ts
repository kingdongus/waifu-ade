// Read-only snapshots for the HUD. Only lifecycle metadata leaves the transcript.
import { readQuests, type Quest } from "./quests.ts";
import { codexVitals, type Vitals } from "./vitals.ts";
import { openSync, readSync, closeSync, statSync, readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { home, paths } from "./paths.ts";
import { listSpawns, readItems } from "./store.ts";
export interface ChildState { id: string; name: string; state: "running" | "done" | "interrupted" | "unknown" }
export function codexSession(text: string) {
  try { const e = JSON.parse(text.split("\n", 1)[0]); return e.type === "session_meta" ? e.payload : null; } catch { return null; }
}
export function codexChildState(text: string, since: number): ChildState["state"] {
  let state: ChildState["state"] = "unknown";
  for (const line of text.split("\n")) {
    let e: any; try { e = JSON.parse(line); } catch { continue; }
    if (e.type !== "event_msg" || Date.parse(e.timestamp) < since || !Number.isFinite(Date.parse(e.timestamp))) continue;
    if (e.payload?.type === "task_started") state = "running";
    if (e.payload?.type === "task_complete") state = "done";
    if (e.payload?.type === "turn_aborted") state = "interrupted";
  }
  return state;
}
function section(file: string, tail = false) {
  const fd = openSync(file, "r");
  try {
    const size = statSync(file).size, max = tail ? 512 * 1024 : 128 * 1024;
    const start = tail ? Math.max(0, size - max) : 0;
    const b = Buffer.alloc(Math.min(size, max)); const n = readSync(fd,b,0,b.length,start);
    const text = b.subarray(0,n).toString("utf8");
    return start ? text.slice(text.indexOf("\n") + 1) : text;
  } finally { closeSync(fd); }
}
function filesSince(root: string, since: number): string[] {
  const out: string[] = [];
  const entries = (p: string) => { try { return readdirSync(p); } catch { return []; } };
  for (const y of entries(root).filter(n => /^\d{4}$/.test(n)))
    for (const m of entries(join(root,y)).filter(n => /^\d{2}$/.test(n)))
      for (const d of entries(join(root,y,m)).filter(n => /^\d{2}$/.test(n))) {
        if (Date.parse(`${y}-${m}-${d}T23:59:59Z`) < since - 86400000) continue;
        const dir = join(root,y,m,d);
        for (const f of entries(dir)) if (f.startsWith("rollout-") && f.endsWith(".jsonl")) out.push(join(dir,f));
      }
  return out;
}
export function subagentSnapshot() {
  const spawns = listSpawns();
  const codex = spawns.filter(s => s.agent === "codex");
  const sessions: {meta:any;head:string;tail:string;file:string}[] = [];
  if (codex.length) for (const file of filesSince(join(process.env.CODEX_HOME || join(home(),".codex"),"sessions"), Math.min(...codex.map(s => s.ts)))) {
    try { const head = section(file), meta = codexSession(head); if (meta) sessions.push({meta,head,file,tail:section(file,true)}); } catch {}
  }
  return spawns.map(spawn => {
    let children: ChildState[] = [], available = false;
    let quests: Quest[] | null = null;
    let vitals: Vitals | null = null;
    if (spawn.agent === "codex") {
      const turns = readItems(spawn.terminal).filter(i => i.spawn === spawn.spawn && i.kind === "say" && i.turn).map(i => i.turn!);
      const roots = sessions.filter(s => s.meta.thread_source !== "subagent" && !s.meta.source?.subagent && s.meta.cwd === spawn.cwd && Date.parse(s.meta.timestamp) >= spawn.ts - 2000 && turns.some(t => s.head.includes(t) || s.tail.includes(t)));
      if (roots.length === 1) {
        available = true;
        quests = readQuests(roots[0].file, "codex");
        vitals = codexVitals(roots[0].tail);
        const root = roots[0].meta.id;
        const parentOf = (m: any) => m.parent_thread_id ?? m.source?.subagent?.thread_spawn?.parent_thread_id;
        const belongs = (meta: any) => { const seen = new Set(); let parent = parentOf(meta); while (parent && !seen.has(parent)) { if (parent === root) return true; seen.add(parent); parent = parentOf(sessions.find(s => s.meta.id === parent)?.meta ?? {}); } return false; };
        children = sessions.filter(s => (s.meta.thread_source === "subagent" || s.meta.source?.subagent) && belongs(s.meta)).map(s => ({id:s.meta.id,name:String(s.meta.agent_path?.split("/").at(-1) || s.meta.agent_nickname || "Subagent").slice(0,60),state:codexChildState(s.tail,Date.parse(s.meta.timestamp))})).slice(-20);
      }
    } else if (spawn.agent === "claude") {
      try { const data = JSON.parse(readFileSync(paths.quests(spawn.terminal), "utf8")); if (data.spawn === spawn.spawn) quests = readQuests(data.file, "claude"); } catch {}
      try { const data = JSON.parse(readFileSync(paths.vitals(spawn.terminal), "utf8")); if (data.spawn === spawn.spawn) vitals = data; } catch {}
      try { const data = JSON.parse(readFileSync(paths.subagents(spawn.terminal),"utf8")); if(data.spawn === spawn.spawn) { available = true; children = data.children; } } catch {}
    }
    return { terminal:spawn.terminal, spawn:spawn.spawn, available, children, vitals, quests };
  });
}
