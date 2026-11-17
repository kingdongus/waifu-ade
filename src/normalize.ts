// Turns an agent's markdown message into dialogue-box text. The rich form
// (blocks of styled spans) lives in rich.ts; this is its flat, plain-text
// view: inline markdown stripped, lists and tables as lines, code kept literal.

import { spanText, toBlocks, type Block } from "./rich.ts";

export type Part = { t: "say"; s: string } | { t: "stage"; s: string };

export interface NormalizeOptions {
  /** Stage directions to pick from for code blocks (in character). */
  stage: readonly string[];
  /** Cap on the spoken text, in characters (default: none). */
  maxChars?: number;
  /** Items kept from a list before "…" (default: all). */
  maxListItems?: number;
}

/**
 * The flat form of a message, kept for the plain `text` field and older
 * readers: paragraphs and headings as lines, a list or table as one part of
 * "• item" / "a │ b" lines, stage directions as their own parts.
 */
export function blocksToParts(blocks: Block[]): Part[] {
  const parts: Part[] = [];
  let list: string[] = [];
  const endList = () => {
    if (list.length) parts.push({ t: "say", s: list.join("\n") });
    list = [];
  };
  for (const b of blocks) {
    if (b.t === "li") {
      list.push(`${"  ".repeat(b.depth)}${b.marker} ${spanText(b.spans)}`);
      continue;
    }
    endList();
    if (b.t === "code") parts.push({ t: "say", s: b.text });
    else if (b.t === "stage") parts.push({ t: "stage", s: b.s });
    else if (b.t === "table") parts.push({ t: "say", s: b.rows.map((r) => r.map(spanText).join(" │ ")).join("\n") });
    else parts.push({ t: "say", s: spanText(b.spans) });
  }
  endList();
  return parts;
}

export function normalize(markdown: string, opts: NormalizeOptions): Part[] {
  const maxChars = opts.maxChars ?? Infinity;
  const maxItems = opts.maxListItems ?? Infinity;
  let blocks = toBlocks(markdown, opts.stage);
  if (Number.isFinite(maxItems)) {
    const kept: Block[] = [];
    let run = 0;
    for (const b of blocks) {
      if (b.t !== "li") {
        run = 0;
        kept.push(b);
        continue;
      }
      run += 1;
      if (run <= maxItems) kept.push(b);
      else if (run === maxItems + 1) kept.push({ t: "li", marker: "", depth: 0, spans: [{ s: "…" }] });
    }
    blocks = kept;
  }
  const parts = blocksToParts(blocks).map((p) => (p.t === "say" ? { t: "say" as const, s: p.s.replace(/^ (?=…$)/m, "") } : p));
  return Number.isFinite(maxChars) ? cap(parts, maxChars) : parts;
}

function cap(parts: Part[], max: number): Part[] {
  const out: Part[] = [];
  let used = 0;
  for (const p of parts) {
    if (p.t === "stage") {
      out.push(p);
      continue;
    }
    if (used >= max) {
      out.push({ t: "say", s: "…" });
      break;
    }
    if (used + p.s.length > max) {
      const room = max - used;
      const cut = p.s.slice(0, room);
      const space = cut.lastIndexOf(" ");
      out.push({ t: "say", s: (space > room * 0.6 ? cut.slice(0, space) : cut).trimEnd() + "…" });
      break;
    }
    out.push(p);
    used += p.s.length;
  }
  while (out.length && out.at(-1)!.t === "stage" && out.length > 1 && out.at(-2)!.s === "…") out.pop();
  return out;
}

export function plainText(parts: Part[]): string {
  return parts.map((p) => (p.t === "stage" ? `*${p.s}*` : p.s)).join("\n\n");
}
