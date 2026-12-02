// Markdown → the dialogue box's rich text: blocks (paragraphs, headings, list
// items, tables, stage directions) made of styled spans (code, bold, links).
// Fenced code stays literal and keeps its position between prose blocks.

/** Text effects the agent can ask for, for a few words: `<wave>yes!</wave>`. */
export const EFFECTS = ["rainbow", "wave", "shake", "pulse"] as const;
export type Effect = (typeof EFFECTS)[number];

/** Inline style: plain (no k), inline code, bold, a link, or an effect (k "fx"). */
export interface Span {
  s: string;
  k?: "code" | "bold" | "link" | "fx";
  fx?: Effect;
}

export type Block =
  | { t: "p"; spans: Span[] }
  | { t: "h"; spans: Span[] }
  | { t: "li"; marker: string; depth: number; spans: Span[] }
  | { t: "table"; rows: Span[][][]; header: boolean }
  | { t: "stage"; s: string }
  | { t: "code"; language: string; text: string };

/** Joins neighbours of the same style, folds runs of spaces and (unless `edges` is false) trims the ends. */
function tidy(spans: Span[], edges = true): Span[] {
  const out: Span[] = [];
  for (const sp of spans) {
    const s = sp.k === "code" ? sp.s : sp.s.replace(/[ \t]+/g, " ");
    if (!s) continue;
    const last = out.at(-1);
    if (last && last.k === sp.k && last.fx === sp.fx) last.s += s;
    else out.push(sp.k ? (sp.fx ? { s, k: sp.k, fx: sp.fx } : { s, k: sp.k }) : { s });
  }
  if (out.length && edges) {
    if (out[0].k !== "code") out[0].s = out[0].s.replace(/^ +/, "");
    if (out[out.length - 1].k !== "code") out[out.length - 1].s = out[out.length - 1].s.replace(/ +$/, "");
  }
  return out.filter((sp) => sp.s);
}

/**
 * Inline markdown → spans: `code`, **bold** / __bold__, [text](url) and bare
 * URLs as links; *em* / _em_ and ~~strike~~ lose their markers; images keep
 * their alt text; HTML tags go.
 */
export function inlineSpans(src: string): Span[] {
  // Protect code before processing HTML or effects, including code nested in
  // emphasis. Pick a marker absent from the input so literal text cannot collide.
  let marker = "\uE000";
  while (src.includes(marker)) marker += "\uE000";
  const code: string[] = [];
  const masked = src.replace(/(?<!`)(`+)(?!`)([\s\S]*?)(?<!`)\1(?!`)/g, (_all, _ticks, body) => {
    const index = code.push(body.replace(/\r\n?|\n/g, " ")) - 1;
    return `${marker}${index}\uE001`;
  });
  const token = new RegExp(`${marker}(\\d+)\uE001`, "g");
  const out: Span[] = [];
  for (const span of spansOf(masked)) {
    let at = 0;
    for (const match of span.s.matchAll(token)) {
      if (match.index! > at) out.push({ ...span, s: span.s.slice(at, match.index) });
      out.push({ s: code[Number(match[1])], k: "code" });
      at = match.index! + match[0].length;
    }
    if (at < span.s.length) out.push({ ...span, s: span.s.slice(at) });
  }
  return tidy(out);
}

/** Inline spans of a fragment, its edge spaces kept (pieces around an effect). */
function spansOf(src: string): Span[] {
  // effects first: <wave>…</wave> keeps its words, as one effect span
  const fxSource = `<(${EFFECTS.join("|")})>([\\s\\S]*?)</\\1>`;
  if (new RegExp(fxSource).test(src)) {
    const fxRe = new RegExp(fxSource, "g");
    const out: Span[] = [];
    let at = 0;
    for (const m of src.matchAll(fxRe)) {
      out.push(...spansOf(src.slice(at, m.index)));
      const words = spanText(inlineSpans(m[2])).trim();
      if (words) out.push({ s: words, k: "fx", fx: m[1] as Effect });
      at = m.index! + m[0].length;
    }
    out.push(...spansOf(src.slice(at)));
    return tidy(out, false);
  }
  const s = src.replace(/<\/?[a-zA-Z][^>]*>/g, "");
  const out: Span[] = [];
  const plain = (t: string) => {
    if (!t) return;
    const stripped = t
      .replace(/(^|[^\w*])\*(?=\S)([^*\n]*?\S)\*(?!\w)/g, "$1$2")
      .replace(/(^|[^\w])_(?=\S)([^_\n]*?\S)_(?![\w])/g, "$1$2")
      .replace(/~~(.+?)~~/g, "$1");
    // bare URLs inside plain text
    let last = 0;
    for (const m of stripped.matchAll(/https?:\/\/[^\s)<>]+[^\s)<>.,;:!?'"]/g)) {
      if (m.index! > last) out.push({ s: stripped.slice(last, m.index) });
      out.push({ s: m[0], k: "link" });
      last = m.index! + m[0].length;
    }
    if (last < stripped.length) out.push({ s: stripped.slice(last) });
  };
  const re = /`([^`]+)`|!\[([^\]]*)\]\([^)]*\)|\[([^\]]+)\]\([^)]*\)|(\*\*|__)(?=\S)([\s\S]*?\S)\4/g;
  let at = 0;
  for (const m of s.matchAll(re)) {
    plain(s.slice(at, m.index));
    if (m[1] !== undefined) out.push({ s: m[1], k: "code" });
    else if (m[2] !== undefined) plain(m[2]);
    else if (m[3] !== undefined) out.push({ s: m[3], k: "link" });
    else if (m[5] !== undefined) for (const sp of inlineSpans(m[5])) out.push(sp.k ? sp : { s: sp.s, k: "bold" });
    at = m.index! + m[0].length;
  }
  plain(s.slice(at));
  return tidy(out, false);
}

export const spanText = (spans: Span[]) => spans.map((sp) => sp.s).join("");

function tableCells(line: string): string[] | null {
  const cells = line
    .trim()
    .replace(/^\|/, "")
    .replace(/\|$/, "")
    .split("|")
    .map((c) => c.trim());
  if (cells.every((c) => /^:?-{2,}:?$/.test(c) || c === "")) return null; // |---|---|
  return cells;
}

const LIST_ITEM = /^(\s*)([-*+]|\d+[.)])\s+(.*)$/;

export function toBlocks(markdown: string, _stageDirections: readonly string[] = []): Block[] {
  const lines = markdown.replace(/\r\n?/g, "\n").split("\n");
  const blocks: Block[] = [];
  let para: string[] = [];

  const flush = () => {
    const spans = inlineSpans(para.join(" "));
    if (spans.length) blocks.push({ t: "p", spans });
    para = [];
  };
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    const fence = line.match(/^ {0,3}(`{3,}|~{3,})(.*)$/);
    if (fence && !(fence[1][0] === "`" && fence[2].includes("`"))) {
      flush();
      const close = new RegExp(`^ {0,3}${fence[1][0]}{${fence[1].length},}\\s*$`);
      let j = i + 1;
      while (j < lines.length && !close.test(lines[j])) j++;
      blocks.push({ t: "code", language: fence[2].trim().split(/\s+/)[0] || "code", text: lines.slice(i + 1, j).join("\n") });
      i = j;
      continue;
    }
    if (/^\s*\|/.test(line)) {
      flush();
      const rows: Span[][][] = [];
      let header = false;
      for (; i < lines.length && /^\s*\|/.test(lines[i]); i++) {
        const cells = tableCells(lines[i]);
        if (cells === null) {
          if (rows.length === 1) header = true;
          continue;
        }
        rows.push(cells.map(inlineSpans));
      }
      i--;
      if (rows.length) blocks.push({ t: "table", rows, header });
      continue;
    }
    const item = line.match(LIST_ITEM);
    if (item) {
      flush();
      const depth = Math.min(3, Math.floor(item[1].replace(/\t/g, "    ").length / 2));
      const marker = /^\d/.test(item[2]) ? item[2].replace(")", ".") : "•";
      let text = item[3];
      // continuation lines (indented, not a new item or fence) belong to this item
      while (
        i + 1 < lines.length &&
        /^\s{2,}\S/.test(lines[i + 1]) &&
        !LIST_ITEM.test(lines[i + 1]) &&
        !/^\s*(```|~~~|\|)/.test(lines[i + 1])
      ) {
        text += " " + lines[++i].trim();
      }
      const spans = inlineSpans(text);
      if (spans.length) blocks.push({ t: "li", marker, depth, spans });
      continue;
    }
    if (/^\s*$/.test(line)) {
      flush();
      continue;
    }
    if (/^\s*([-*_])\s*\1\s*\1[\s\-*_]*$/.test(line)) {
      flush();
      continue;
    } // horizontal rule
    const heading = line.match(/^\s*#{1,6}\s+(.*?)\s*#*\s*$/);
    if (heading) {
      flush();
      const spans = inlineSpans(heading[1]);
      if (spans.length) blocks.push({ t: "h", spans });
      continue;
    }
    para.push(line.replace(/^\s*>\s?/, ""));
  }
  flush();
  return blocks;
}

/** Remove Claude's matched, line-delimited paste envelopes, never arbitrary tags. */
export function cleanUserText(text: string): string {
  const normalized = text.replace(/\r\n?/g, "\n");
  const envelope = /^[ \t]*<pasted_content id="([a-fA-F0-9]+)">[ \t]*\n([\s\S]*?)\n[ \t]*<\/pasted_content(?: id="\1")?>[ \t]*(?=\n|$)/gm;
  const trimmed = normalized.trim();
  const match = [...trimmed.matchAll(envelope)];
  if (match.length === 1 && match[0].index === 0 && match[0][0].length === trimmed.length) return match[0][2];
  return normalized.replace(envelope, (_all, _id, body) => body);
}

/** Whole-message transport envelopes only; ordinary inline markup stays literal. */
export function relayMessage(text: string): { text: string; terminal?: string; source?: string; sourceName?: string } {
  // Herdr IDs are base-36 (t1h, tzz), optionally qualified by a machine.
  const envelope = /^\s*<hc from="((?:[A-Za-z0-9][A-Za-z0-9_.-]*\/)?t[0-9a-z]+)">([\s\S]*)<\/hc>\s*$/;
  const hc = text.match(envelope);
  if (hc && hc[1].length <= 64 && !hc[1].includes("..")) {
    let body = hc[2];
    // Some agents add a wrapper themselves before hc adds the transport wrapper.
    // Collapse identical nesting; leave quoted examples and adjacent messages literal.
    for (;;) {
      const inner = body.match(envelope);
      if (!inner || inner[1] !== hc[1]) break;
      body = inner[2];
    }
    if (!body.includes("</hc>")) return { text: body, terminal: hc[1] };
  }
  const cross = text.match(/^\s*<cross-session-message\s+([^<>]+)>([\s\S]*)<\/cross-session-message>\s*$/);
  if (!cross || cross[2].includes("</cross-session-message>")) return { text };
  const attrs: Record<string, string> = {};
  const pattern = /([a-z][a-z-]*)\s*=\s*("([^"]*)"|'([^']*)')/g;
  let invalid = false;
  const rest = cross[1].replace(pattern, (_all, key, _quoted, double, single) => {
    if (key in attrs) invalid = true;
    attrs[key] = double ?? single;
    return "";
  });
  if (invalid || rest.trim() || !attrs.from) return { text };
  return {
    text: cross[2].replace(/^\r?\n/, "").replace(/\r?\n$/, ""),
    source: attrs.from,
    ...(attrs["from-name"] ? { sourceName: attrs["from-name"] } : {}),
  };
}

export interface ImageAttachment {
  path: string;
  preview: string;
  width?: number;
  height?: number;
  /** "Image #N" in the message: the text can name it ("[Image #2]"), and its link carries the same words. */
  number?: number;
}
const IMAGE_NOTE = "Attached images — open these files to inspect their visual contents:";
/** How many images one message may carry; the app's `MAX_IMAGES` (companion-chat/src/text.rs) is the same. */
export const MAX_IMAGES = 12;
/** Plain markdown transport. Only our UUID-named attachment files become image cards. */
export function imagePrompt(text: string, images: ImageAttachment[]): string {
  return images.length
    ? `${text || "What does this image show?"}\n\n${IMAGE_NOTE}\n${images.map((a) => `![${a.number ? `Image #${a.number}` : "Attached image"}](<${a.path}>)`).join("\n")}`
    : text;
}
export function splitImagePrompt(raw: string): { text: string; attachments?: ImageAttachment[] } {
  const at = raw.lastIndexOf(`\n\n${IMAGE_NOTE}\n`);
  if (at < 0) return { text: raw };
  // Whitespace after the last link is allowed: a harness can leave a line break there when it unwraps a paste.
  const lines = raw
    .slice(at + IMAGE_NOTE.length + 3)
    .trimEnd()
    .split("\n");
  const attachments: ImageAttachment[] = [];
  for (const line of lines) {
    const match = line.match(
      /^!\[(?:Attached image|Image #([1-9]\d{0,8}))\]\(<(\/[^<>\r\n]*\/attachments\/companion\/([a-f0-9-]{36}\.png))>\)$/,
    );
    if (!match) return { text: raw };
    attachments.push({ path: match[2], preview: `attachments/companion/${match[3]}`, ...(match[1] ? { number: Number(match[1]) } : {}) });
  }
  return attachments.length && attachments.length <= MAX_IMAGES ? { text: raw.slice(0, at), attachments } : { text: raw };
}
