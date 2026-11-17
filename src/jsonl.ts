// Line-delimited JSON files (agent transcripts, Codex rollouts): read a bounded
// section, parse once, extract many times. Broken or partial lines are skipped.
import { closeSync, openSync, readSync, statSync } from "node:fs";

/** The head of a JSONL file, or its tail cut at the first whole line (nothing when one line fills the window). */
export function section(file: string, tail = false, max = tail ? 512 * 1024 : 128 * 1024): string {
  const fd = openSync(file, "r");
  try {
    const size = statSync(file).size;
    const start = tail ? Math.max(0, size - max) : 0;
    const b = Buffer.alloc(Math.min(size, max));
    const n = readSync(fd, b, 0, b.length, start);
    const text = b.subarray(0, n).toString("utf8");
    if (!start) return text;
    const nl = text.indexOf("\n");
    return nl < 0 ? "" : text.slice(nl + 1);
  } finally {
    closeSync(fd);
  }
}

/** Parsed entries; an already parsed list passes through. */
export function transcriptEntries(transcript: string | any[]): any[] {
  if (Array.isArray(transcript)) return transcript;
  const out: any[] = [];
  for (const line of transcript.split("\n")) {
    try {
      out.push(JSON.parse(line));
    } catch {
      /* skipped */
    }
  }
  return out;
}
