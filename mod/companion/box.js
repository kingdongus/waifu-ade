// Drawing helpers for the companion box: portraits and a pixel-art window frame.
//
// Portraits are PNGs (portraits/<id>/<state>.png, PORTRAIT_PX square, built
// by scripts/build-sprites.ts) drawn with image() at half that size: exactly
// one image pixel per screen pixel on a 2x display, so pixel art stays crisp
// even though GPUI samples images linearly.

import { View, div, image } from "gpui-kit";
import { cleanUserText, relayMessage, splitImagePrompt, toBlocks } from "./rich.js";
import { agents, terminals } from "herdr";
import { CHARACTERS } from "./sprites.js";

export const portraitPath = (character, state) => `mods/companion/portraits/${character}/${state}.png`;
export const hasFrame = (character, frame) => Boolean(CHARACTERS[character]?.frames?.includes(frame));

/** Recover fenced attachments from raw markdown, including existing chat logs. */
export function codeAttachments(raw) {
  return toBlocks(raw ?? "").filter((b) => b.t === "code").map(({ language, text }) => ({ language, text }));
}

/** Literal code, never interpreted as markdown, links, HTML, or text effects. */
export function codeHtml(text) {
  return `<pre><code>${text.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;")}</code></pre>`;
}

/** The dialogue palette shared by the chat and the party HUD. */
export const COLORS = {
  fill: "#141428", light: "#e9e6f5", dark: "#3b3a5c", text: "#f4f2ff", dim: "#a7a3c2", off: "#55536f", well: "#1d1d3a", you: "#262645",
  code: "#8fe3c0", link: "#8cc4ff", rule: "#2c2b4a",
};

/**
 * Inputs from each dialogue box to its portrait, by key (terminal + spawn).
 * The portrait is a retained child view, so the typewriter's redraws don't
 * rebuild its paths; the box notifies it only when its portrait changes.
 */
/** One line for a failed `hc send`: code 9 is the program waiting at a dialog, which only its terminal can answer. */
export function describeSendFailure(r, where = "in the terminal above") {
  return r.code === 9 ? `She's waiting on you ${where}.` : (r.stderr || r.stdout || `hc send failed (${r.code})`).trim().split("\n")[0];
}

export const PORTRAIT_INPUT = new Map();

/** Child Entity.release() does not invoke View.close(); release its JS roots too. */
export function releaseChatResources(resourceKey) {
  if(resourceKey)PORTRAIT_INPUT.get(resourceKey)?.dispose?.();
}

export function focusChatResources(resourceKey) {
  PORTRAIT_INPUT.get(resourceKey)?.focus?.();
}

export function currentPortrait(input) {
  const waiting = input.waitingState?.();
  if (waiting) return waiting;
  const term = terminals().find((t) => t.address === input.terminal && t.state !== "finished");
  const agent = agents().find((a) => a.address === input.terminal);
  return portraitState({ term, agent, fileStatus: input.fileStatus, typing: input.typing(), linger: input.linger(), asking: input.asking?.() });
}

/** The portrait: two stacked slots that cross-fade when the expression changes. */
export class Portrait extends View {
  init(props) {
    this.key = props?.key;
    this.slots = null;
    this.front = "a";
  }

  update(props) {
    this.key = props?.key;
  }

  render() {
    const input = PORTRAIT_INPUT.get(this.key);
    if (!input?.character) return div();
    const state = currentPortrait(input);
    // Both slots exist from the first frame (the back one at opacity 0), so the first change fades too.
    if (!this.slots) this.slots = { a: state, b: state };
    else if (this.slots[this.front] !== state) {
      const other = this.front === "a" ? "b" : "a";
      this.slots[other] = state;
      this.front = other;
    }
    this.shown = state;
    // Optional frames drawn over the face, switched instantly (no fade): the
    // mouth flaps while a box types, the eyes blink now and then when idle.
    const talking = input.typing() && hasFrame(input.character, "talk");
    const overlay = talking ? (input.mouthOpen ? "talk" : "idle") : state === "idle" && input.blinking && hasFrame(input.character, "blink") ? "blink" : null;
    this.overlay = overlay;
    return div()
      .id("portrait")
      .relative()
      .w(input.side)
      .h(input.side)
      // Keep the expression visible underneath transient frames. Fading it
      // out for a 140 ms blink leaves it dim when the overlay is removed,
      // since the expression's opacity transition takes 220 ms.
      .child(portraitElement("slot-a", input.character, this.slots.a, this.front === "a"))
      .child(portraitElement("slot-b", input.character, this.slots.b, this.front === "b"))
      .when(Boolean(overlay), (el) => el.child(image(portraitPath(input.character, overlay)).absolute().top(0).left(0).size_full()))
      .when(state === "working", el => el.child(workingHearts(input.character, input.side, input.effects !== false)));

  }
}

/** Retained portrait owns the animation, so chat redraws do not restart it. */
export function workingHearts(character, side, animate = true) {
  const size = Math.max(12, Math.min(22, side * 0.12));
  return div().id("working-hearts").absolute().left(3).top(3).w(size + 6).h(size * 3.4)
    .accessibility_label("Working").children([0, 1, 2].map(i => {
      const heart = div().id(`working-heart-${i}`).absolute().left(0).top(i * size).text_size(size)
        .text_color(CHARACTERS[character]?.plate ?? "#ffffff").child("♥");
      return animate ? heart.loop("top", { from: i * size + (i % 2 ? 5 : 0), to: i * size + (i % 2 ? 0 : 5), period: 850 + i * 180 })
        .loop("opacity", { from: 0.5, to: 1, period: 1000 + i * 170 }) : heart;
    }));
}

/** One portrait filling its parent (which must be relative and square). */
export function portraitElement(id, character, state, visible, small = false) {
  return div()
    .id(id)
    .absolute()
    .top(0)
    .left(0)
    .size_full()
    .opacity(visible ? 1 : 0)
    .transition("opacity", { duration: 220, easing: "ease-out" })
    .child(image(small ? portraitPath(character, `${state}.sm`) : portraitPath(character, state)).size_full());
}

/**
 * An RPG window: dark fill, a light inner rule, a dark outer rule and cut
 * corners. `u` is one frame pixel in logical px.
 */
export function pixelFrame(id, inner, { fill, light, dark, outside, u = 2 }) {
  const notch = (side) => {
    const n = div().absolute().w(u).h(u).bg(outside);
    return side === "tl" ? n.top(0).left(0) : side === "tr" ? n.top(0).right(0) : side === "bl" ? n.bottom(0).left(0) : n.bottom(0).right(0);
  };
  return div()
    .id(id)
    .relative()
    .flex()
    .size_full().min_w(0)
    .bg(dark)
    .p(u)
    .child(div().flex().size_full().min_w(0).bg(light).p(u).child(div().flex().size_full().min_w(0).bg(fill).child(inner)))
    .child(notch("tl"))
    .child(notch("tr"))
    .child(notch("bl"))
    .child(notch("br"));
}

/** Labels arrive as {k: v} or ["k=v"]. */
export function labelOf(term, key) {
  const l = term?.labels;
  if (!l) return undefined;
  if (Array.isArray(l)) {
    for (const x of l) {
      if (typeof x === "string" && x.startsWith(`${key}=`)) return x.slice(key.length + 1);
      if (Array.isArray(x) && x[0] === key) return x[1];
    }
    return undefined;
  }
  return l[key];
}

/** Parses the chat log JSONL (v2 items; v1 lines read as `say`), skipping blank and broken lines. */
export function parseItems(text) {
  const out = [];
  for (const line of (text ?? "").split("\n")) {
    if (!line.trim()) continue;
    try {
      const r = JSON.parse(line);
      if (r?.v === 2 && Array.isArray(r.parts)) {
        if (r.kind === "you") {
          const original = r.raw ?? r.text ?? r.parts.map((p) => p.s).join("\n\n");
          const relay = relayMessage(r.agent === "claude" ? cleanUserText(original) : original.replace(/\r\n?/g, "\n"));
          const text = r.agent === "claude" ? cleanUserText(relay.text) : relay.text;
          const sender = r.sender ?? (relay.terminal ? { terminal: relay.terminal } : relay.source ? { terminal: relay.source, source: relay.source, name: relay.sourceName ?? "Another session" } : undefined);
          const display = splitImagePrompt(text);
          out.push({ ...r, ...(sender ? { sender } : {}), raw: text, ...display, parts: [{ t: "say", s: display.text }] });
        } else out.push(r);
      }
      else if (r?.v === 1 && Array.isArray(r.parts)) out.push({ ...r, v: 2, kind: "say", id: `v1-${r.ts}`, face: "done" });
    } catch (_e) {
      // a broken line is skipped
    }
  }
  return out;
}
export const parseMessages = parseItems;

/**
 * Which portrait to show. An error report first, then a permission prompt;
 * while a new line is being typed the turn is over, so "done" beats a
 * "working" that Herdr hasn't cleared yet; then live status; "done" lingers a
 * few seconds after a line so it isn't lost when Herdr marks the tab seen.
 * Agents that don't report use the hook-written status file.
 */
export function portraitState({ term, agent, fileStatus, typing = false, linger = false, asking = false }) {
  const report = term?.report;
  const word = typeof term?.status === "string" ? term.status : term?.status?.state;
  if (report?.state === "error" || word === "error") return "error";
  if (asking) return "blocked"; // a permission question is waiting in the chat
  const live = agent?.status ?? (word && word !== "unknown" ? word : null);
  if (live === "blocked") return "blocked";
  if (typing) return "done";
  if (live === "working") return "working";
  if (linger || live === "done") return "done";
  if (!live && fileStatus === "working") return "working";
  if (!live && fileStatus === "error") return "error";
  return "idle";
}

/**
 * Word-wraps parts to `cols` columns: [{t, s}] lines, one part's paragraphs
 * after another. Words longer than a line are broken.
 */
/**
 * Word-wraps parts to a line width: [{t, s}] lines, one part's paragraphs
 * after another, a blank line between parts. `limit` is in the units of
 * `measure` (default: characters, for a monospaced grid); pass a pixel width
 * and a glyph-width function to wrap a proportional font exactly. Words
 * longer than a line are broken.
 */
export function wrapParts(parts, limit, measure = (str) => str.length) {
  const width = Math.max(measure("MMMMMMMM"), limit);
  const lines = [];
  for (const [n, p] of parts.entries()) {
    if (n > 0) lines.push({ t: p.t, s: "" }); // a blank line between paragraphs, lists and tables
    const text = p.t === "stage" ? `*${p.s}*` : p.s;
    for (const para of text.split("\n")) {
      for(const row of wrapSpans([{s:para}],width,measure))lines.push({t:p.t,s:row.segs.map(s=>s.s).join('')});
    }
  }
  return lines;
}

/** Text width from per-character widths (unknown characters: the average; joiners: none). */
export function measurer(glyphs, fallback) {
  return (str) => {
    let w = 0;
    for (const ch of str) w += ch === ZWNJ ? 0 : glyphs[ch] ?? fallback;
    return w;
  };
}

export const ZWNJ = "\u200c";
/** Puts a zero-width non-joiner inside fi/fl/ff/ffi/ffl so a font can't form ligatures. */
export function breakLigatures(str) {
  return str.replace(/f(?=[fil])/g, `f${ZWNJ}`);
}

export function pageLength(page) {
  return page.reduce((n, l) => n + l.s.length, 0);
}

/** The first `n` characters of a page, line by line. */
export function visibleLines(page, n) {
  const out = [];
  let left = n;
  for (const l of page) {
    if (left <= 0) break;
    out.push({ t: l.t, s: l.s.slice(0, left) });
    left -= l.s.length;
  }
  return out;
}

// ---- rich text layout
//
// A message arrives as blocks of styled spans (src/rich.ts). Here they are
// laid out into lines on measured glyph widths, so every row's height is
// known before the virtual list draws it:
//   line = { segs: [{s, k}], indent, h, cells? }
// k: undefined (plain) | "code" | "bold" | "link" | "head" | "stage" | "marker".

const tokens = (str) => str.split(/(\s+)/).filter((t) => t !== "");

/**
 * Wraps styled spans to `width` (measure units). The first line starts at
 * `first` (after an optional `prefix` segment, e.g. a list marker); later
 * lines start at `rest`: a hanging indent.
 */
export function wrapSpans(spans, width, measure, { first = 0, rest = 0, prefix = null, h = 20 } = {}) {
  const lines = [];
  let segs = [], used = 0, indent = first, pendingSpace = false;
  if (prefix) { segs.push(prefix); used = measure(prefix.s); }
  const minimum=measure("MMMMMM"),spaceWidth=measure(" ");
  const room = () => Math.max(minimum, width - indent);
  const push = (s, k, fx) => {
    const last = segs.at(-1);
    if (last && last.k === k && last.fx === fx) last.s += s;
    else segs.push(k ? (fx ? { s, k, fx } : { s, k }) : { s });
  };
  const newLine = () => { lines.push({ segs, indent, h }); segs = []; used = 0; indent = rest; pendingSpace = false; };
  for (const sp of spans) {
    for (const tok of tokens(sp.s)) {
      if (/^\s+$/.test(tok)) { if (used > 0) pendingSpace = true; continue; }
      const wordWidth=measure(tok),space = pendingSpace ? spaceWidth : 0;
      if (used > 0 && used + space + wordWidth > room()) newLine();
      // a space inside an effect stays in it (the rainbow flows across words); others are plain
      else if (pendingSpace && used > 0) { const inFx = sp.k === "fx" && segs.at(-1)?.fx === sp.fx; push(" ", inFx ? "fx" : undefined, inFx ? sp.fx : undefined); used += space; }
      pendingSpace = false;
      if(wordWidth<=room()-used){push(tok,sp.k,sp.fx);used+=wordWidth;continue;}
      // Measure long tokens once, then advance by Unicode code point. Repeated
      // measurements of every remaining suffix made a 128KB token take seconds.
      let chunk='',chunkWidth=0;
      for(const char of tok){
        const charWidth=measure(char);
        if(used+chunkWidth+charWidth>room() && (used>0||chunk)){
          if(chunk)push(chunk,sp.k,sp.fx);
          newLine();chunk='';chunkWidth=0;
        }
        chunk+=char;chunkWidth+=charWidth;
      }
      if(chunk){push(chunk,sp.k,sp.fx);used+=chunkWidth;}
    }
  }
  if (segs.length || !lines.length) lines.push({ segs, indent, h });
  return lines;
}

export const lineText = (line) => (line.code || line.files) ? "" : (line.cells ? line.cells.map((c) => c.segs.map((g) => g.s).join("")).join("") : line.segs.map((g) => g.s).join(""));
export const linesLength = (lines) => lines.reduce((n, l) => n + lineText(l).length, 0);

/** The first `n` characters of laid-out lines, segment by segment. */
export function visibleRich(lines, n) {
  const out = [];
  let left = n;
  for (const l of lines) {
    if (l.code || l.files) { out.push(l); continue; }
    if (left <= 0) continue;
    if (l.cells) {
      const cells = l.cells.map((c) => ({ ...c, segs: cut(c.segs) }));
      out.push({ ...l, cells });
      continue;
    }
    out.push({ ...l, segs: cut(l.segs) });
  }
  return out;
  function cut(segs) {
    const res = [];
    for (const g of segs) {
      if (left <= 0) break;
      res.push({ ...g, s: g.s.slice(0, left) });
      left -= g.s.length;
    }
    return res;
  }
}

/** Old items (no blocks): their flat parts as paragraphs and stage directions. */
export function partsToBlocks(parts) {
  const out = [];
  for (const p of parts ?? []) {
    if (p.t === "stage") { out.push({ t: "stage", s: p.s }); continue; }
    for (const line of p.s.split("\n")) if (line.trim()) out.push({ t: "p", spans: [{ s: line }] });
  }
  return out;
}

const shapeSpans = (spans, shape) => (shape ? spans.map((sp) => ({ ...sp, s: shape(sp.s) })) : spans);
const styled = (spans, k) => spans.map((sp) => (sp.k === "code" || sp.k === "link" || sp.k === "fx" ? sp : { ...sp, k }));

/** Does a message use text effects (so its arrival starts the animation clock)? */
export const hasEffects = (blocks) => (blocks ?? []).some((b) => (b.spans ?? []).some((sp) => sp.k === "fx"));

// ---- text effects: per-letter colour and offset at time t (ms since the effect started; null = still)

function hsl(h, s, l) {
  const k = (n) => (n + h / 30) % 12, a = s * Math.min(l, 1 - l);
  const f = (n) => Math.round(255 * (l - a * Math.max(-1, Math.min(k(n) - 3, 9 - k(n), 1))));
  return `#${[f(0), f(8), f(4)].map((v) => v.toString(16).padStart(2, "0")).join("")}`;
}
/** Small stable noise in [-1, 1]. */
function noise(i, j) {
  let h = Math.imul(i * 374761393 + j * 668265263, 1274126177);
  h = Math.imul(h ^ (h >>> 13), 1103515245);
  return (((h ^ (h >>> 16)) >>> 0) / 4294967295) * 2 - 1;
}
/** One letter of an effect: { color?, dy, dx }. `size` is the font size. */
export function fxLetter(fx, i, t, size) {
  const still = t === null || t === undefined;
  if (fx === "rainbow") return { color: hsl((i * 28 + (still ? 0 : t * 0.3)) % 360, 0.85, 0.7), dx: 0, dy: 0 };
  if (fx === "wave") {
    const amp = size * 0.16;
    return { dx: 0, dy: -Math.sin((still ? 0 : t * 0.009) + i * 0.55) * amp };
  }
  if (fx === "shake") {
    if (still) return { dx: 0, dy: 0 };
    const step = Math.floor(t / 45), amp = Math.max(1, size * 0.07);
    return { dx: noise(i, step) * amp, dy: noise(i + 97, step) * amp };
  }
  return { dx: 0, dy: 0 };
}

/** Blocks → lines, with spacing between blocks and table grids where they fit. */
export function layoutBlocks(blocks, g) {
  const lines = [];
  const width = g.textWidth;
  const m = g.measure;
  let prev = null;
  for (const b0 of blocks) {
    const b = b0.t === "code" || b0.t === "table" ? b0 : b0.t === "stage" ? b0 : { ...b0, spans: shapeSpans(b0.spans, g.shape) };
    if (b.t === "stage" && !g.stage) continue;
    if (prev) {
      const gap = b.t === "h" ? g.headGap : prev.t === "li" && b.t === "li" ? 0 : g.blockGap;
      if (gap) lines.push({ segs: [], indent: 0, h: gap, gap: true });
    }
    if (b.t === "code") lines.push({ code: b, segs: [], indent: 0, h: Math.min(300, Math.max(100, b.text.split("\n").length * 24 + 76)) });
    else if (b.t === "p") lines.push(...wrapSpans(b.spans, width, m, { h: g.lineH }));
    else if (b.t === "h") lines.push(...wrapSpans(styled(b.spans, "head"), width, m, { h: g.lineH }));
    else if (b.t === "stage") lines.push(...wrapSpans([{ s: `*${g.shape ? g.shape(b.s) : b.s}*`, k: "stage" }], width, m, { h: g.lineH }));
    else if (b.t === "li") {
      const base = b.depth * g.indentStep;
      const prefix = { s: `${b.marker} `, k: "marker" };
      lines.push(...wrapSpans(b.spans, width, m, { first: base, rest: base + m(prefix.s), prefix, h: g.lineH }));
    } else if (b.t === "table") lines.push(...layoutTable(b, g));
    prev = b;
  }
  return lines;
}

/** A table as a grid of measured columns, or as "a │ b" lines when it doesn't fit. */
export function layoutTable(b, g) {
  const m = g.measure, padX = g.cellPad;
  const rows = b.rows.map((r) => r.map((cell) => shapeSpans(cell, g.shape)));
  const cols = Math.max(...rows.map((r) => r.length));
  const widths = Array.from({ length: cols }, (_, i) => Math.max(0, ...rows.map((r) => m((r[i] ?? []).map((sp) => sp.s).join("")))) + padX * 2);
  const total = widths.reduce((a, w) => a + w, 0);
  if (total <= g.textWidth) {
    return rows.map((r, ri) => ({
      indent: 0,
      h: g.lineH,
      header: b.header && ri === 0,
      cells: widths.map((w, i) => ({ w, segs: b.header && ri === 0 ? styled(r[i] ?? [], "head") : (r[i] ?? []) })),
    }));
  }
  return rows.flatMap((r) => {
    const spans = [];
    r.forEach((cell, i) => { if (i) spans.push({ s: " │ ", k: "marker" }); spans.push(...cell); });
    return wrapSpans(spans, g.textWidth, m, { h: g.lineH });
  });
}

const pad2 = (n) => String(n).padStart(2, "0");
const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
/** "14:03", or "Nov 6, 14:03" for another day. */
export function turnLabel(ts, now = Date.now()) {
  const d = new Date(ts), n = new Date(now);
  const time = `${pad2(d.getHours())}:${pad2(d.getMinutes())}`;
  return d.toDateString() === n.toDateString() ? time : `${MONTHS[d.getMonth()]} ${d.getDate()}, ${time}`;
}

/**
 * The chat's rows with exact heights. A turn separator (time) goes before
 * each of your prompts; the first `say` of a turn carries the nameplate; the
 * newest `say` gets the big portrait, older ones the small face.
 */
export function layoutRows(items, g) {
  const rows = [];
  let prevKind = null;
  for (const it of items) {
    if (it.kind === "you") {
      if (it.ts && !it.pending) rows.push({ item: { id: `sep-${it.id}` }, sep: true, label: turnLabel(it.ts, g.now), height: g.sepH });
      const lines = it.parts.flatMap((p) => p.s.replace(/\r\n?/g, "\n").split("\n").flatMap((line) => {
        const leading = line.match(/^[ \t]*/)[0].replaceAll("\t", "    ");
        const indent = Math.min(g.youWidth * 0.5, g.measureSmall(leading));
        const body = line.trimStart();
        return wrapSpans([{ s: g.shape ? g.shape(body) : body }], g.youWidth, g.measureSmall, { first: indent, rest: indent, h: g.smallLineH });
      }));
      rows.push({ item: it, lines, nameplate: false, height: Math.max(lines.length * g.smallLineH + g.youPad + (it.attachments?.length ? 104 : 0) + (it.sender ? g.plateH : 0), it.sender ? g.smallBox : 0) + g.gap });
    } else {
      const blocks = [...(it.blocks?.length ? it.blocks : partsToBlocks(it.parts))];
      const lines = layoutBlocks(blocks, g);
      if (it.fileRefs?.length) lines.push({files:it.id,segs:[],indent:0,h:24 + Math.min(3,it.fileRefs.length) * 24});
      const nameplate = prevKind !== "say";
      const big = it.id === g.newestId;
      const text = lines.reduce((n, l) => n + l.h, 0) + g.textPad + (nameplate ? g.plateH : 0);
      rows.push({ item: it, lines, nameplate, big, height: Math.max(big ? g.portraitBox : g.smallBox, text) + g.gap + (it.activity?.length ? g.smallLineH + 8 : 0) });
    }
    prevKind = it.kind;
  }
  return rows;
}
