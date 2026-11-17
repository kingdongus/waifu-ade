// Recorded tool calls only: no reasoning, image data, or inferred success.
import { transcriptEntries } from "./jsonl.ts";

export interface ToolActivity {
  id: string;
  tool: string;
  summary: string;
  outcome: "returned" | "failed" | "unconfirmed";
  result?: string;
}
const clip = (s: string, n: number) => (s.length > n ? `${s.slice(0, n - 1)}…` : s);
function text(value: any): string {
  if (typeof value === "string") return value;
  if (Array.isArray(value))
    return value
      .filter((v) => ["text", "input_text", "output_text"].includes(v?.type) && typeof v.text === "string")
      .map((v) => v.text)
      .join("\n");
  if (value && typeof value === "object") return typeof value.stdout === "string" ? value.stdout : "";
  return "";
}
function call(id: string, tool: string, input: any): ToolActivity {
  if (typeof input === "string") {
    try {
      input = JSON.parse(input);
    } catch {}
  }
  const summary =
    typeof input === "string"
      ? input
      : (input?.command ?? input?.cmd ?? input?.file_path ?? input?.path ?? input?.pattern ?? input?.query ?? input?.description ?? "");
  return { id, tool: clip(tool, 80), summary: clip(String(summary).replace(/\s+/g, " "), 240), outcome: "unconfirmed" };
}
function finish(item: ToolActivity, output: any, failed = false) {
  const result = text(output);
  // Shell wrappers explicitly report exit codes; arbitrary tool prose is not a success signal.
  const code = result.match(/(?:^|\n)(?:Exit code|Process exited with code|exit_code["']?\s*:)\s*(-?\d+)/i);
  const structured = [
    output,
    ...result.split("\n").map((line) => {
      try {
        return JSON.parse(line);
      } catch {
        return null;
      }
    }),
  ];
  const reportedFailure = structured.some(
    (value) =>
      value &&
      typeof value === "object" &&
      !Array.isArray(value) &&
      (value.isError === true ||
        (typeof value.exit_code === "number" && value.exit_code !== 0) ||
        (typeof value.metadata?.exit_code === "number" && value.metadata.exit_code !== 0)),
  );
  item.outcome = failed || reportedFailure || (code !== null && Number(code[1]) !== 0) ? "failed" : "returned";
  item.result = clip(result, 1200);
}

/**
 * A prompt in Claude's transcript: the start of a turn. Tool results are not,
 * nor is context added to a running turn (`turnCompanion`: a skill's body, an
 * image attachment). Harness prompts (a background task, a Stop hook's
 * feedback) do start turns, as do prompts Claude Code marks meta.
 */
export function startsTurn(e: any): boolean {
  const content = e?.message?.content;
  return (
    e?.type === "user" &&
    !e.toolUseResult &&
    !e.turnCompanion &&
    (typeof content === "string" ||
      (Array.isArray(content) && content.some((c: any) => c?.type === "text") && !content.some((c: any) => c?.type === "tool_result")))
  );
}

/** The newest turn's entries, from the prompt that started it to the end. Parsing stops there: a long session costs only its last turn. */
export function lastTurnEntries(transcript: string): any[] {
  const lines = transcript.split("\n");
  const out: any[] = [];
  for (let i = lines.length - 1; i >= 0; i--) {
    let e: any;
    try {
      e = JSON.parse(lines[i]);
    } catch {
      continue;
    }
    out.push(e);
    if (startsTurn(e)) break;
  }
  return out.reverse();
}

/** Latest user turn in Claude's transcript, pairing results by tool_use_id. */
export function claudeActivity(transcript: string | any[]): ToolActivity[] {
  const calls = new Map<string, ToolActivity>();
  for (const e of transcriptEntries(transcript)) {
    const content = e?.message?.content;
    if (startsTurn(e)) calls.clear();
    if (!Array.isArray(content)) continue;
    for (const c of content) {
      if (e.type === "assistant" && c?.type === "tool_use" && typeof c.id === "string" && typeof c.name === "string") {
        // Transcript snapshots may repeat a tool call after its result.
        if (!calls.has(c.id)) calls.set(c.id, call(c.id, c.name, c.input));
      }
      if (e.type === "user" && c?.type === "tool_result" && calls.has(c.tool_use_id))
        finish(calls.get(c.tool_use_id)!, c.content, c.is_error === true);
    }
  }
  return [...calls.values()].slice(-60);
}

/** Codex response items for this turn, including custom tools but never reasoning. */
export function codexActivity(rollout: string, turn: string): ToolActivity[] {
  const calls = new Map<string, ToolActivity>();
  let active = "";
  for (const line of rollout.split("\n")) {
    let e: any;
    try {
      e = JSON.parse(line);
    } catch {
      continue;
    }
    const p = e?.payload;
    if (e?.type === "turn_context" || (e?.type === "event_msg" && p?.type === "task_started")) active = p?.turn_id ?? "";
    if (e?.type !== "response_item" || !p) continue;
    const id = p.call_id;
    if (
      ["function_call", "custom_tool_call"].includes(p.type) &&
      (p.internal_chat_message_metadata_passthrough?.turn_id ?? p.turn_id ?? active) === turn &&
      typeof id === "string" &&
      typeof p.name === "string"
    ) {
      if (!calls.has(id)) calls.set(id, call(id, p.name, p.arguments ?? p.input));
    }
    if (["function_call_output", "custom_tool_call_output"].includes(p.type) && calls.has(id)) finish(calls.get(id)!, p.output);
  }
  return [...calls.values()].slice(-60);
}
