// Herdr Companions: a chat with one agent, RPG style.
// Props (set by `waifu spawn`): { terminal, character, spawn, tab }.
// Every message the agent writes is its own dialogue box with a portrait;
// earlier boxes keep the face they had, the newest follows the agent live.
// Your prompts are small lines on the right; the field at the bottom sends to
// the agent's terminal (`hc send`). Reads only its own state files
// (~/.local/state/herdr-companion); no network.

import { View, div, image } from "gpui-kit";
import { h_flex, v_flex, v_virtual_list, VirtualListScrollHandle, TextareaState, Textarea, TextView } from "gpui-base";
import { props, terminals, agents, panes, theme, settings, shared, setShared, home, appHome, exec, readTextFile, writeTextFile, watchFolder, run, nextCommand, hc, notify as toast } from "herdr";
import { imagePrompt, toBlocks } from "./rich.js";
import { fileReferences } from "./file-refs.js";
import { initBoard, refreshBoard, boardView, questDetail } from "./quest-board.js";
import { initBattlefield, closeBattlefield, battlefieldView, openBattleChat } from "./battlefield.js";
import { slashMatches } from "./slash-commands.js";
import { resourceMeters } from "./vitals.js";
import { PORTRAIT_PX, SMALL_PX, CHARACTERS } from "./sprites.js";
import { initParty, partyMethods } from "./party.js";
import { childrenFresh, observe, transcriptChanged } from "./live-data.js";
import { chatShown, flushSeen, loadSeen, markSeen, viewWatched } from "./news.js";
import {
  COLORS, PORTRAIT_INPUT, Portrait, breakLigatures, codeHtml, currentPortrait, fxLetter, hasEffects, labelOf, layoutRows, linesLength, measurer, parseItems, pixelFrame, portraitElement, releaseChatResources, visibleRich,
} from "./box.js";

const DEFAULTS = {
  chars_per_second: 45,
  font_override: null, // a font family for every character; null: each character's own
  text_size_override: null,
  portrait_px: PORTRAIT_PX / 2, // the newest box's face: 1:1 on a 2x display
  small_portrait_px: SMALL_PX / 2, // older boxes' faces
  text_scale: 1, // grows or shrinks every character's font (snapped to the font's crisp sizes)
  line_height: 1.45,
  max_columns: 90, // the text column holds about this many characters a line
  effects: true, // <rainbow> <wave> <shake> <pulse> in her messages; false: just her colour
  effect_seconds: 8, // effects play this long when a message arrives (or you click it), then hold still
  terminal: "auto", // the agent's terminal: "auto" opens it while the agent waits on you there, "collapsed", "open"
  stage_directions: true,
  auto_close: true,
  linger_done_ms: 8000,
  max_type_ms: 4000, // a long box types faster so it is done in about this long
  state_dir: null,
};
const UI_FONT = "Helvetica Neue";
const TICK_MS = 40;
const PORTRAIT_POLL_MS = 500;
const NEVER_SEEN_MS = 15_000;
const BACKSTOP_MS = 10_000; // reload even while watching: the folder watch is shared by every copy
const STUCK_MS = 20_000; // a host call that has not returned in this long is abandoned and recorded: the runtime caps outstanding tasks
/** Her plate colour mixed toward white, for bold and headings on the dark box. */
function lighten(hex, amount = 0.45) {
  const n = parseInt(hex.slice(1), 16);
  const ch = (shift) => Math.round(((n >> shift) & 255) + (255 - ((n >> shift) & 255)) * amount);
  return `#${[16, 8, 0].map((sh) => ch(sh).toString(16).padStart(2, "0")).join("")}`;
}
// Fixed pieces of a row, in logical px (the frame is 2 + 2 px a side).
const FRAME = 8, TEXT_PAD = 16, GAP = 8, INPUT_H = 40;
const TERMINAL_HEADER_PX = 34; // a folded terminal: just its header bar

const fileKey = (t) => String(t).replaceAll("/", "__");
/** Every printable ASCII character: each is measured once per font and size, so wrapping is exact even for proportional fonts. */
const GLYPHS = Array.from({ length: 95 }, (_, i) => String.fromCharCode(32 + i));

/**
 * One chat row, retained: the list hands the host the same view every frame,
 * and only a notified row is drawn again (its typing, its effects, its
 * selection). A new layout replaces its props.
 */
class ChatRow extends View {
  init(props) { this.props = props; }
  update(props) { this.props = props; }
  render() {
    const { owner, r, g } = this.props, context = owner.rowContext; // g: the geometry this row was laid out with
    return context ? owner.safeRow(r, context.ch, g, context.frame) : div();
  }
}

/** Retained view: native selection and click handlers live outside list callbacks. */
class CodeBlock extends View {
  init(props) { this.block = props; this.copied = false; }
  render() {
    const b = this.block;
    return v_flex().w_full().h(b.height).p(8).gap(4).bg(COLORS.well).border(1).border_color(COLORS.dark)
      .on_click((_e, cx) => cx.stop_propagation())
      .child(h_flex().h(24).items_center().justify_between().text_size(12).font_family("monospace").text_color(COLORS.dim)
        .child(div().child(b.language))
        .child(div().id(`copy-${b.key}`).px(8).py(2).text_color(COLORS.light).child(this.copied ? "Copied ✓" : "Copy")
          .on_click((_e, cx) => {
            cx.stop_propagation(); cx.write_to_clipboard(b.text); this.copied = true; cx.notify();
            cx.timer.after(1400, (cx) => { this.copied = false; cx.notify(); });
          })))
      .child(TextView.html(`code-${b.key}`, codeHtml(b.text)).selectable(true).scrollable(true)
        .w_full().h(b.height - 50).font_family("monospace").text_color(COLORS.code).text_size(16));
  }
}

/** Retained controls keep handlers out of virtual-list render callbacks. */
class FileReferences extends View {
  init(props) { this.refs = props; this.notice = ""; this.busy = false; }
  open(ref, mode, cx) {
    if (this.busy) return;
    this.busy = true; this.notice = "Opening…"; cx.notify();
    cx.spawn(async cx => {
      try {
        const result = await exec(`${appHome()}/helpers/companion-examine`, [this.refs.terminal, this.refs.spawn, ref.label, mode]);
        if (result.code !== 0) throw new Error(result.stderr?.trim() || "Could not open this file");
        this.notice = JSON.parse(result.stdout).notice;
      } catch (e) { this.notice = String(e?.message ?? e); }
      this.busy = false; cx.notify();
    });
  }
  render() {
    const b = this.refs;
    const button = (id, label, fn) => div().id(id).px(4).text_color(COLORS.link).cursor_pointer().hover(s => s.underline())
      .on_click((_e,cx) => { cx.stop_propagation(); fn(cx); }).child(label);
    return v_flex().id(`files-${b.key}`).w_full().min_w(0).h(b.height).font_family(UI_FONT).text_size(13).line_height("20px").gap(2)
      .on_click((_e,cx) => cx.stop_propagation())
      .child(div().h(20).min_w(0).overflow_hidden().whitespace_nowrap().text_color(COLORS.dim).child(this.notice || "Examine · click a path to open"))
      .child(v_flex().id(`file-list-${b.key}`).w_full().min_w(0).h(b.height - 24).overflow_y_scrollbar()
        .children(b.files.map((ref,i) => h_flex().id(`file-${i}`).h(24).min_w(0).gap(4).items_center()
          .child(button(`file-open-${i}`,ref.label,cx => this.open(ref,"open",cx)).flex_1().min_w(0).overflow_hidden().whitespace_nowrap())
          .child(button(`file-reveal-${i}`,"Finder",cx => this.open(ref,"reveal",cx)).flex_none()))));
  }
}

export default class Companion extends View {
  contextProps() { return this.localProps || props(); }
  detachedChat() { return Boolean(this.contextProps()?.floating || this.contextProps()?.dedicated); }
  async openView(args,cx) {
    if(this.viewBusy)return;this.viewBusy=true;cx.notify();
    try { const r=await exec(`${appHome()}/helpers/companion-views`,args);if(r.code!==0)throw new Error(r.stderr||r.stdout);const result=JSON.parse(r.stdout);if(result.warnings?.length)toast({title:"View migration",body:result.warnings.join("\n"),level:"warning"}); }
    catch(e){toast({title:"Could not open view",body:String(e.message||e),level:"error"});}
    finally{this.viewBusy=false;cx.notify();}
  }
  init(_props, cx) {
    this.localProps = _props?.floating ? _props : null;
    this.battlefieldMode = !this.contextProps()?.questId && this.contextProps()?.mode !== "chat" && !this.contextProps()?.floating;
    initBoard(this, cx);
    if (this.contextProps()?.questId) {
      this.questDialog = true;
      cx.spawn(cx => refreshBoard(this,cx));
      this.questTimer = cx.timer.every(2000,cx => cx.spawn(cx => refreshBoard(this,cx)));
      this.questFocus.get("close").focus();
      return;
    }
    this.cfg = { ...DEFAULTS };
    this.items = [];
    this.codeViews = new Map();
    this.rowViews = new Map(); // one retained ChatRow per row, by item id
    this.rowContext = null; // what the rows draw with: the character and the frame of the last render
    this.fileViews = new Map();
    this.attachments = [];
    this.pastingImage = false;
    this.sending = false;
    this.waitingReply = null;
    this.pendingYous = []; // sent from the field, not in the log yet; oldest first
    this.sentHistory = [];
    this.historyBrowse = null;
    this.inputFocused = false;
    this.slashIndex = 0;
    this.slashDismissed = null;
    this.interrupting = false;
    this.slashCommand = null; // terminal handoff; local commands may never emit chat hooks
    this.typingId = null; // the newest say box being typed out
    this.revealed = Infinity;
    this.revealTimer = null;
    this.latestId = null;
    this.doneUntil = 0;
    this.fileStatus = null;
    this.watching = false;
    this.lastReload = 0;
    this.seenLive = false;
    this.seenLabel = false;
    this.goneSince = null;
    this.closing = false;
    this.startedAt = Date.now();
    void loadSeen();
    this.listW = 0; // the chat list's width
    this.glyphs = { key: "", w: {}, n: 0 }; // measured widths of GLYPHS in the box font, at its size
    this.probe = {}; // probe widths as they report: x + glyph×10 + x
    this.sendError = null;
    this.focus = cx.focus_handle();
    this.choiceFocus = cx.focus_handle();
    this.choice = null;
    initParty(this, cx);
    initBattlefield(this,cx,Companion);
    this.choiceText = TextareaState.new({ placeholder: "Or write your own answer…" });
    this.choiceText.set_auto_grow(1, 3);
    this.choiceText.on("change", (_e, cx) => cx.notify());
    this.scroll = VirtualListScrollHandle.new();

    // A textarea so Shift+Enter can add a line; Enter still sends.
    this.input = TextareaState.new({ placeholder: `Talk to ${CHARACTERS[this.contextProps()?.character]?.name ?? "your companion"}…` });
    this.input.set_auto_grow(1, 6);
    this.input.on("focus", () => { this.inputFocused = true; });
    this.input.on("blur", () => { this.inputFocused = false; });
    this.input.on("change", (_e, cx) => { this.slashIndex = 0; this.slashDismissed = null; cx.notify(); });
    this.input.on("paste_other", (_e, cx) => { cx.spawn(async (cx) => this.pasteImage(cx)); });
    cx.bind_keys([
      { keystroke: "escape", action: "companion.escape", context: "CompanionInput" },
      { keystroke: "escape", action: "companion.escape", context: "CompanionInput > Input" },
      ...["up", "down", "tab"].map(key => ({ keystroke: key, action: `companion.slash.${key}`, context: "CompanionSlash > Input" })),
      ...["up", "down", "enter", "space", "1", "2", "3", "4", "5", "6", "7", "8", "9"].map(key => ({ keystroke: key, action: `companion.choice.${key}`, context: "CompanionChoices" })),
      { keystroke: "ctrl-v", action: "companion.image.paste", context: "CompanionInput > Input" },
      { keystroke: "up", action: "companion.history.previous", context: "CompanionRecall > Input" },
      { keystroke: "down", action: "companion.history.next", context: "CompanionRecall > Input" },
      { keystroke: "alt-up", action: "companion.history.previous", context: "CompanionInput > Input" },
      { keystroke: "alt-down", action: "companion.history.next", context: "CompanionInput > Input" },
    ]);
    this.input.on("submit", (e, cx) => {
      // Textarea inserts Shift+Enter itself before emitting submit.
      if (!e?.shift) cx.spawn(async (cx) => { await this.send(cx); });
    });

    this.key = this.contextProps()?.resourceKey || `${this.contextProps()?.terminal}/${this.contextProps()?.spawn ?? ""}/${this.contextProps()?.floating ? "floating" : "pane"}`;
    this.pin = {
      terminal: this.contextProps()?.terminal,
      character: this.contextProps()?.character ?? null,
      side: DEFAULTS.portrait_px,
      mouthOpen: false,
      blinking: false,
      fileStatus: null,
      typing: () => this.typingId !== null,
      asking: () => Boolean(this.ask && !this.answered[this.ask.id]),
      waitingState: () => this.replyIndicator()?.state,
      linger: () => Date.now() < this.doneUntil,
      focus: () => { if(!this.closing)this.input.focus(); },
      dispose: () => this.dispose(),
    };
    PORTRAIT_INPUT.set(this.key, this.pin);
    this.portrait = cx.new(Portrait, { key: this.key });
    this.fxStart = new Map(); // message id → when its effects started playing
    this.fxTimer = null;
    this.ask = null; // a permission question waiting for an answer here
    this.answered = {};
    this.aliveText = undefined; // what the heartbeat file last held (writeTextFile replaces only what it expects)
    this.termOpen = this.contextProps()?.terminalLayout !== "collapsed";
    this.autoOpened = false;
    this.portraitShown = null;

    cx.spawn(async (cx) => {
      await this.loadSettings();
      if(this.closing)return;
      this.pin.effects = this.cfg.effects;
      this.pin.side = this.portraitSide();
      if(!this.battlefieldMode)await this.reload(cx, true);
      await this.refreshParty(cx);
      if(!this.closing&&!this.battlefieldMode)this.watch(cx);
    });
    if (!this.contextProps()?.floating) cx.spawn(async (cx) => {
      for (;;) {
        const c = await nextCommand();
        if (c === "migrate") cx.spawn(cx=>this.openView(["migrate",JSON.stringify(panes())],cx));
        if (c === "focus") {
          if(this.battlefieldMode) { const member=this.partyMembers().find(m=>m.terminal===this.contextProps()?.terminal);if(member)openBattleChat(this,member,cx,Companion); }
          else this.input.focus();
        }
        cx.notify();
      }
    });
    this.dataTimer = cx.timer.every(2000, (cx) => {
      for (const [field, file] of [["renderFailure", "render-error.json"], ["reloadFailure", "reload-error.json"]]) {
        if (!this[field]) continue;
        const failure = this[field]; this[field] = null;
        cx.spawn(async () => {
          const path = `${this.stateDir()}/${file}`;
          try { const previous = await readTextFile(path).catch(() => null); await writeTextFile(path, JSON.stringify(failure), previous); } catch {}
        });
      }
      if (!this.closing) this.tick(cx);
    });
    // The live face follows the agent within half a second: a lookup and a compare.
    // The live face and the terminal fold follow the agent only while someone can see them; the 2 s tick keeps the rest.
    if(!this.battlefieldMode)this.portraitTimer = cx.timer.every(PORTRAIT_POLL_MS, (cx) => { if (!viewWatched(this.contextProps())) return; this.refreshPortrait(cx); this.maybeBlink(cx); this.followTerminal(cx); });
    this.nextBlink = Date.now() + 3000;
  }

  // ---- data: settings, the chat log and status files (the party HUD is in party.js)

  stateDir() {
    return this.cfg.state_dir || `${home()}/.local/state/herdr-companion`;
  }

  async loadSettings() {
    try {
      const text = await readTextFile(`${appHome()}/mods/companion/settings.json`);
      if (text) this.cfg = { ...DEFAULTS, ...JSON.parse(text) };
    } catch (_e) {
      this.cfg = { ...DEFAULTS };
    }
  }

  term() {
    const addr = this.contextProps()?.terminal;
    return terminals().find((t) => t.address === addr && t.state !== "finished" && (!this.detachedChat() || labelOf(t,"companion.spawn") === this.contextProps()?.spawn));
  }

  /** The character on the terminal's label; props as fallback while core catches up. */
  characterId(term) {
    const label = labelOf(term, "companion.character");
    if (term && label === undefined && this.seenLabel) return null; // released
    if (label) this.seenLabel = true;
    return label || this.contextProps()?.character || null;
  }

  async reload(cx, initial) {
    if(this.closing||this.battlefieldMode)return;
    this.reloadInitial ||= Boolean(initial);
    if(this.reloadJob){this.reloadQueued=true;return this.reloadJob;}
    const job=this.reloadJob=(async()=>{
      do {
        const first=this.reloadInitial;
        this.reloadInitial=false;this.reloadQueued=false;
        await this.loadTranscript(cx,first);
      } while(this.reloadQueued&&!this.closing);
    })();
    this.reloadStarted=Date.now();
    // A failing load must not end the watch loop or the backstop: record it (the 2 s tick writes it out) and try again on the next change.
    try { await job; }
    catch (e) { this.reloadFailure = { ts: Date.now(), terminal: this.contextProps()?.terminal, spawn: this.contextProps()?.spawn, message: String(e?.message ?? e), stack: String(e?.stack ?? "").slice(0, 2000) }; }
    finally { if (this.reloadJob===job) this.reloadJob=null; }
  }

  /** A host call that never returns would otherwise freeze this chat and, through the ticks that wait on it, exhaust the runtime's task budget. */
  dropStuck() {
    const now = Date.now();
    if (this.reloadJob && now - this.reloadStarted > STUCK_MS) {
      this.reloadFailure = { ts: now, terminal: this.contextProps()?.terminal, spawn: this.contextProps()?.spawn, message: `log reload did not return in ${STUCK_MS} ms: abandoned, reloading afresh` };
      this.reloadJob = null; this.watching = false;
    }
    if (this.heartbeatSince && now - this.heartbeatSince > STUCK_MS) { this.reloadFailure ??= { ts: now, terminal: this.contextProps()?.terminal, message: "heartbeat write did not return: abandoned" }; this.heartbeatSince = null; this.aliveText = undefined; }
    if (this.partyLoading && this.partySince && now - this.partySince > 3 * STUCK_MS) { this.reloadFailure ??= { ts: now, terminal: this.contextProps()?.terminal, message: "party refresh did not return: abandoned" }; this.partyLoading = false; }
  }

  async loadTranscript(cx, initial) {
    const addr = this.contextProps()?.terminal;
    if (!addr) return;
    const dir = this.stateDir();
    const [logText, statusText, askText] = await Promise.all([
      readTextFile(`${dir}/messages/${fileKey(addr)}.jsonl`).catch(() => null),
      readTextFile(`${dir}/status/${fileKey(addr)}.json`).catch(() => null),
      readTextFile(`${dir}/asks/${fileKey(addr)}.json`).catch(() => null),
    ]);
    if(this.closing)return;
    this.lastReload=Date.now();
    const spawn = this.contextProps()?.spawn;
    const messagesChanged = initial || logText !== this.loadedLog || spawn !== this.loadedSpawn;
    if(!messagesChanged && statusText===this.loadedStatus && askText===this.loadedAsk)return;
    this.loadedStatus=statusText;this.loadedAsk=askText;
    try {
      const ask = askText ? JSON.parse(askText) : null;
      this.ask = ask && (!this.contextProps()?.spawn || !ask.spawn || ask.spawn === this.contextProps()?.spawn) ? ask : null;
    } catch (_e) {
      this.ask = null;
    }
    const all = messagesChanged ? parseItems(logText) : this.items;
    const items = messagesChanged && spawn ? all.filter((m) => !m.spawn || m.spawn === spawn) : all;
    try {
      const statusRecord = statusText ? JSON.parse(statusText) : null;
      this.fileStatus = statusRecord?.status ?? null;
      this.statusTs = statusRecord?.ts && (!statusRecord.spawn || statusRecord.spawn === spawn) ? statusRecord.ts : null;
      this.noteSeen(cx);
      if (this.waitingReply && statusRecord?.ts >= this.waitingReply.ts && (!statusRecord.spawn || statusRecord.spawn === this.contextProps()?.spawn)) this.waitingReply.active = true;
    } catch (_e) {
      this.fileStatus = null;
    }
    const before = this.items.length;
    if (messagesChanged) {
      const keptCode = new Set();
      const keptFiles = new Set();
      for (const it of items) {
        // Reparse old logs too: previous versions replaced fences with stage directions.
        if (it.kind === "say" && it.raw) it.blocks = toBlocks(it.raw);
        it.fileRefs = it.kind === "say" ? fileReferences(it.raw ?? it.text ?? "") : [];
        if (it.fileRefs.length) {
          keptFiles.add(it.id);
          const data = {key:it.id, files:it.fileRefs, terminal:addr, spawn, height:24 + Math.min(3,it.fileRefs.length) * 24};
          const signature = JSON.stringify(data), old = this.fileViews.get(it.id);
          if (old?.signature !== signature) {
            old?.view.release();
            this.fileViews.set(it.id, {signature,view:cx.new(FileReferences,data)});
          }
        }
        let index = 0;
        for (const b of it.blocks ?? []) {
          if (b.t !== "code") continue;
          b.key = `${it.id}-${index++}`;
          keptCode.add(b.key);
          const height = Math.min(300, Math.max(100, b.text.split("\n").length * 24 + 76));
          const signature = JSON.stringify([b.language, b.text]);
          const old = this.codeViews.get(b.key);
          if (old?.signature !== signature) {
            old?.view.release();
            this.codeViews.set(b.key, { signature, view: cx.new(CodeBlock, { ...b, height }) });
          }
        }
      }
      for (const [key, value] of this.codeViews) if (!keptCode.has(key)) { value.view.release(); this.codeViews.delete(key); }
      for (const [key, value] of this.fileViews) if (!keptFiles.has(key)) { value.view.release(); this.fileViews.delete(key); }
      this.items = items;
      this.loadedLog = logText;
      this.loadedSpawn = spawn;
      this.rowCache = null;
    }
    if (this.pendingYous.length) {
      // Each logged prompt acknowledges one send: the same text sent twice stays pending once.
      const pool = items.filter((m) => m.kind === "you" && !m.sender);
      this.pendingYous = this.pendingYous.filter((pending) => {
        const i = pool.findIndex((m) => !pending.knownIds.has(m.id) && m.ts >= pending.ts - 2000
          && m.text === pending.text
          && JSON.stringify((m.attachments ?? []).map(a => a.path)) === JSON.stringify(pending.attachments.map(a => a.path)));
        if (i < 0) return true;
        const [taken] = pool.splice(i, 1);
        for (const other of this.pendingYous) other.knownIds.add(taken.id); // one log line answers one send, on later reloads too
        return false;
      });
    }

    const newest = items.filter((m) => m.kind === "say").at(-1);
    if ((newest?.id ?? null) !== this.latestId) {
      this.latestId = newest?.id ?? null;
      if (initial || !newest || !chatShown(this.contextProps())) this.stopTyping(cx); // nobody is looking: no animation
      else {
        this.doneUntil = Date.now() + this.cfg.linger_done_ms;
        this.typeOut(cx, newest);
        if (hasEffects(newest.blocks)) this.playEffects(newest.id, cx);
      }
    }
    this.rows();
    this.syncRowViews(cx);
    if (items.length !== before) this.stickToBottom(cx);
    this.pin.fileStatus = this.fileStatus;
    this.refreshPortrait(cx);
    cx.notify();
  }

  watch(cx) {
    this.watching = true; // set before the first await: one loop per copy
    cx.spawn(async (cx) => {
      for (;;) {
        try {
          const changed = await watchFolder(this.stateDir());
          if (this.closing) return;
          if (transcriptChanged(changed,this.stateDir(),this.contextProps()?.terminal)) await this.reload(cx, false);
        } catch (_e) {
          this.watching = false; // no folder yet: the 2 s tick polls instead
          return;
        }
      }
    });
  }

  /**
   * A chat on the shown tab has seen whatever its companion had done by then.
   * Checked when the log loads and on every tick: the tab may be shown later.
   */
  noteSeen(cx) {
    if (this.battlefieldMode || !this.statusTs || !chatShown(this.contextProps())) return;
    if (markSeen(this.contextProps()?.terminal, this.contextProps()?.spawn, this.statusTs)) cx.notify();
  }

  tick(cx) {
    let dirty = false;
    flushSeen();
    // Marks change in other views; the Party cards and Hub labels follow within a tick.
    const newsKey = this.partyMembers().filter(m => m.news).map(m => m.terminal).join();
    if (newsKey !== this.lastNewsKey) { this.lastNewsKey = newsKey; dirty = true; }
    if(this.contextProps()?.hub) {
      const blocked=this.partyMembers().filter(m=>m.state==='blocked').length;
      if(this.lastHubBadge!==blocked){this.lastHubBadge=blocked;cx.spawn(async()=>{try{await exec(`${appHome()}/helpers/companion-views`,['badge',String(blocked)]);}catch{this.lastHubBadge=undefined;}});}
    }
    const jump=shared("companion.battlefield.jump");
    if(this.battlefieldMode && jump && jump.terminal===this.contextProps()?.terminal && jump.ts!==this.lastBattleJump) {
      this.lastBattleJump=jump.ts;
      const member=this.partyMembers().find(m=>m.terminal===jump.terminal && m.spawn===jump.spawn);
      if(member)openBattleChat(this,member,cx,Companion);
    }
    this.dropStuck();
    if (!this.partyLoading) { this.partySince = Date.now(); cx.spawn(async (cx) => this.refreshParty(cx)); }
    if(this.battlefieldMode){ if (dirty) cx.notify(); return; }
    this.noteSeen(cx);
    this.heartbeat(cx);
    // One reload at a time: a tick never queues behind one still running.
    if (!this.reloadJob && (!this.watching || Date.now() - this.lastReload > BACKSTOP_MS)) {
      cx.spawn(async (cx) => {
        await this.reload(cx, false);
        if (!this.watching) this.watch(cx);
      });
    }
    const live = this.term();
    if (live) {
      this.seenLive = true;
      this.goneSince = null;
    } else if ((this.seenLive || Date.now() - this.startedAt > NEVER_SEEN_MS) && !this.closing) {
      this.seenLive = true; // a terminal that never showed up (e.g. it ended while Herdr was closed) has ended too
      this.goneSince ??= Date.now();
      dirty = true;
      if (!this.battlefieldMode && !this.detachedChat() && this.cfg.auto_close && this.worktreeEditor?.mode !== "delete" && Date.now() - this.goneSince > 3000) this.closeSelf();
    }
    if (this.doneUntil && Date.now() > this.doneUntil) {
      this.doneUntil = 0;
      dirty = true;
    }
    this.refreshPortrait(cx);
    if (dirty) cx.notify();
  }

  // ---- live state: reply indicator, portrait, scrolling, heartbeat, answers

  /** Rebuilds the live portrait only when its picture changes. Not from render. */
  replyIndicator() {
    const term = this.term();
    const live = agents().find(a => a.address === this.contextProps()?.terminal);
    const status = live?.status || (typeof term?.status === "string" ? term.status : term?.status?.state) || this.fileStatus;
    const waiting = this.waitingReply;
    if (waiting && this.items.some(m => m.kind === "say" && !waiting.knownIds.has(m.id) && m.ts >= waiting.ts - 2000)) this.waitingReply = null;
    if (!this.waitingReply) {
      if (this.items.at(-1)?.kind !== "you" || !["working", "blocked"].includes(status)) return null;
    }
    if (!term) return { state: "error", text: "Session ended before a reply arrived." };
    if (this.pin?.asking() || status === "blocked") {
      if (this.waitingReply) this.waitingReply.active = true;
      return { state: "blocked", text: "Waiting for your input…" };
    }
    if (status === "error") return { state: "error", text: "Something went wrong. Check the terminal." };
    if (status === "working" && this.waitingReply) this.waitingReply.active = true;
    if (this.waitingReply?.active && ["idle", "done"].includes(status)) return { state: "idle", text: "Finished without a reply. Check the terminal." };
    return { state: "working", text: "Thinking…" };
  }

  refreshPortrait(cx, force = false) {
    const character = this.characterId(this.term());
    const state = character ? currentPortrait(this.pin) : null;
    const indicator = this.replyIndicator();
    const indicatorKey = indicator?.text || "";
    if (this.indicatorShown !== indicatorKey) { this.indicatorShown = indicatorKey; this.rowCache = null; cx.notify(); }
    const key = `${character}/${state}/${this.pin.side}`;
    if (!force && key === this.portraitShown) return;
    this.pin.character = character;
    this.portraitShown = key;
    cx.notify(this.portrait);
  }

  /** Scrolls to the newest row once the list has laid it out (now, and again next frame). */
  stickToBottom(cx) {
    this.scroll.scroll_to_bottom();
    cx.timer.after(32, () => this.scroll.scroll_to_bottom());
  }

  /** Tells the hooks a box is open, so a permission question can be asked here (src/ask.ts). */
  heartbeat(cx) {
    const addr = this.contextProps()?.terminal;
    if (!addr || this.closing || this.battlefieldMode) return;
    if (this.heartbeatSince) return; // the previous beat has not returned yet: never pile a second behind it
    const path = `${this.stateDir()}/alive/${fileKey(addr)}`;
    const text = String(Date.now());
    const started = this.heartbeatSince = Date.now();
    cx.spawn(async () => {
      try {
        if (this.aliveText === undefined) this.aliveText = await readTextFile(path).catch(() => null);
        await writeTextFile(path, text, this.aliveText);
        this.aliveText = text;
      } catch (_e) {
        this.aliveText = undefined; // someone else wrote it (an older copy): read it again next time
      } finally { if (this.heartbeatSince === started) this.heartbeatSince = null; }
    });
  }

  /** Answers the waiting permission question; the hook passes it to the agent. */
  answer(kind, cx) {
    const ask = this.ask;
    if (!ask || this.answered[ask.id]) return;
    this.answered[ask.id] = kind;
    cx.notify();
    this.refreshPortrait(cx);
    cx.spawn(async (cx) => {
      try {
        await writeTextFile(`${this.stateDir()}/answers/${ask.id}.json`, JSON.stringify({ answer: kind }), null);
        // Codex has no hook waiting for the file: the observer types the answer into its form on its next pass.
        if (labelOf(this.term(), "companion.agent") === "codex") observe(this, { force: true }).catch(() => {});
      } catch (e) {
        this.answered[ask.id] = undefined;
        this.sendError = `Couldn't answer here (${String(e?.message ?? e)}); answer in the terminal.`;
        this.setTerminal(true, cx);
      }
      cx.notify();
    });
  }

  // ---- the agent's terminal pane: folded to its header, opened while it needs you

  termPane() {
    const addr = this.contextProps()?.terminal;
    return panes().find((p) => p.terminal === addr)?.pane;
  }

  setTerminal(open, cx) {
    if (this.detachedChat()) { if(open) run("terminal.peek",{terminal:this.contextProps().terminal}); this.termOpen=open;cx?.notify();return; }
    const term = this.termPane(), me = this.myPane();
    if (!term || !me) return;
    if (open) { run("layout.resize", { id: term, weight: 1 }); run("layout.resize", { id: me, weight: 1 }); }
    else { run("layout.resize", { id: term, px: TERMINAL_HEADER_PX }); run("layout.resize", { id: me, weight: 1 }); }
    this.termOpen = open;
    cx?.notify();
  }

  /**
   * "auto": a prompt in the terminal itself (the agent reports blocked and no
   * question is waiting here) opens it; once answered it folds back, but only
   * if it was opened here, so a layout you dragged stays as you left it.
   */
  terminalBlocked(t) {
    const status = agents().find(a => a.address === this.contextProps()?.terminal)?.status;
    const word = typeof t?.status === "string" ? t.status : t?.status?.state;
    return status === "blocked" || word === "blocked" || t?.report?.state === "blocked";
  }

  followTerminal(cx) {
    if (this.battlefieldMode || this.detachedChat()) return;
    if (this.slashCommand) return; // keep local command output/menus open until Back to chat
    if ((this.cfg.terminal ?? "auto") !== "auto") return;
    const t = this.term();
    const blockedThere = this.terminalBlocked(t) && !this.pin.asking();
    if (blockedThere && !this.termOpen) { this.autoOpened = true; this.setTerminal(true, cx); }
    else if (!blockedThere && this.autoOpened && this.termOpen) { this.autoOpened = false; this.setTerminal(false, cx); }
  }

  /** Eyes closed for 140 ms every 3–6 s while idle, when the character has a blink frame. */
  maybeBlink(cx) {
    const id = this.pin.character;
    if (!id || !CHARACTERS[id]?.frames?.includes("blink") || Date.now() < this.nextBlink) return;
    this.nextBlink = Date.now() + 3000 + Math.random() * 3000;
    if (currentPortrait(this.pin) !== "idle") return;
    this.pin.blinking = true;
    cx.notify(this.portrait);
    cx.timer.after(140, (cx) => { this.pin.blinking = false; cx.notify(this.portrait); });
  }

  // ---- typing

  typeOut(cx, item) {
    this.revealTimer?.cancel();
    const row = this.rows().find((r) => r.item.id === item.id);
    const total = row ? linesLength(row.lines) : 0;
    if (!total || !(this.cfg.chars_per_second > 0)) return this.stopTyping(cx); // chars_per_second 0: text appears at once
    this.typingId = item.id;
    this.revealed = 0;
    const perTick = (this.cfg.chars_per_second * TICK_MS) / 1000;
    const step = Math.max(1, Math.round(perTick), Math.ceil(total / Math.max(1, (this.cfg.max_type_ms || 4000) / TICK_MS)));
    this.refreshPortrait(cx);
    let ticks = 0;
    this.revealTimer = cx.timer.every(TICK_MS, (cx) => {
      const id = this.typingId;
      this.revealed += step;
      if (this.revealed >= total) {
        this.stopTyping(cx); // draws the row whole
        this.pin.mouthOpen = false;
        this.refreshPortrait(cx, true);
        return;
      }
      if (++ticks % 4 === 0 && CHARACTERS[this.pin.character]?.frames?.includes("talk")) {
        this.pin.mouthOpen = !this.pin.mouthOpen; // a 160 ms lip flap: one image swap in the portrait view
        cx.notify(this.portrait);
      }
      this.notifyRow(id, cx); // the typing row alone
    });
  }

  /** Ends the typing animation; with `cx`, the row shows its whole text at once. */
  stopTyping(cx) {
    const id = this.typingId;
    this.revealTimer?.cancel();
    this.revealTimer = null;
    this.typingId = null;
    this.revealed = Infinity;
    if (cx && id) this.notifyRow(id, cx);
  }

  // ---- sending

  backToChat(cx) {
    this.slashCommand = null;
    this.autoOpened = false;
    this.setTerminal(false, cx);
    const pane = this.myPane();
    if (pane) run("pane.focus", { pane });
    this.input.focus();
    cx.notify();
  }

  /** History is local to this chat. Keep unsent edits separate from stored messages. */
  historyEntries() {
    const logged = this.items.filter((it) => it.kind === "you" && !it.sender).map((it) => ({
      text: (it.attachments?.length ? it.text : it.raw) ?? it.text ?? (it.parts ?? []).map((p) => p.s).join("\n\n"), ts: it.ts ?? 0,
    }));
    const recent = this.sentHistory.filter((entry) => !logged.some((it) => it.text === entry.text && Math.abs(it.ts - entry.ts) < 5000));
    return [...logged, ...recent].sort((a, b) => a.ts - b.ts).map((it) => it.text).filter((value, i, all) => value && value !== all[i - 1]);
  }

  browseHistory(direction, cx) {
    let history = this.historyBrowse;
    if (!history) {
      if (direction > 0) return;
      const entries = this.historyEntries();
      if (!entries.length) return;
      history = this.historyBrowse = { entries, index: entries.length, edits: new Map(), shown: this.input.value() };
    }
    history.edits.set(history.index, this.input.value());
    const index = Math.max(0, Math.min(history.entries.length, history.index + direction));
    history.index = index;
    const value = history.edits.get(index) ?? history.entries[index] ?? "";
    history.shown = value;
    this.input.set_value(value);
    this.input.set_selected_range({ start: value.length, end: value.length });
    if (index === history.entries.length) this.historyBrowse = null;
    cx.notify();
  }

  canRecallWithArrows() {
    return !this.input.value() || Boolean(this.historyBrowse && this.input.value() === this.historyBrowse.shown);
  }

  async pasteImage(cx) {
    if (this.pastingImage || this.sending) return;
    if (this.attachments.length >= 4) { this.sendError = "Up to four images per message. Remove one before pasting another."; cx.notify(); return; }
    if (this.contextProps()?.terminal?.includes("/")) { this.sendError = "Image paste currently supports agents on this Mac. Use the remote terminal to attach an image."; cx.notify(); return; }
    this.pastingImage = true;
    this.sendError = null;
    cx.notify();
    try {
      const result = await exec(`${appHome()}/helpers/companion-clipboard`, [`${appHome()}/attachments/companion`]);
      const data = JSON.parse(result.stdout || "{}");
      if (result.code !== 0 || data.error) throw new Error(data.error || result.stderr || "Could not paste the image.");
      if (data.empty) this.sendError = "No image on the clipboard. Copy an image, then paste again.";
      else if (typeof data.path === "string" && /^attachments\/companion\/[a-f0-9-]{36}\.png$/.test(data.preview)) this.attachments.push(data);
      else throw new Error("The clipboard helper returned an invalid image.");
    } catch (e) {
      this.sendError = `Image paste failed: ${e?.message ?? e}. Run waifu install if the helper is missing (macOS only).`;
    }
    this.pastingImage = false;
    cx.notify();
  }

  slashOptions() {
    const draft = this.input.value();
    if (this.slashDismissed === draft || !this.term()) return [];
    return slashMatches(labelOf(this.term(), "companion.agent"), draft);
  }

  moveSlash(delta,cx) {
    const options = this.slashOptions();
    if (!options.length) return;
    this.slashIndex = ((this.slashIndex || 0) + delta + options.length) % options.length;
    cx.notify();
  }

  completeSlash(cx, index = this.slashIndex || 0) {
    const option = this.slashOptions()[index];
    if (!option) return;
    this.input.set_value(`${option.command} `);
    this.input.focus();
    this.slashIndex = 0;
    cx.notify();
  }

  slashMenu(ch) {
    const options = this.slashOptions();
    if (!options.length) return null;
    const selected = Math.min(this.slashIndex || 0,options.length-1);
    const start = Math.max(0, Math.min(selected-2,options.length-5));
    return v_flex().id("slash-menu").w_full().min_w(0).flex_none().gap(2).p(6).bg(COLORS.fill).border(1).border_color(COLORS.dark)
      .child(div().text_size(11).text_color(COLORS.dim).child(`Commands · ↑↓ choose · Tab complete · Esc dismiss · ${selected+1}/${options.length}`))
      .children(options.slice(start,start+5).map((option,i) => div().id(`slash-option-${start+i}`).w_full().min_w(0).px(6).py(3)
        .bg(start+i === selected ? COLORS.dark : COLORS.fill).text_size(13).text_color(start+i === selected ? ch.plate : COLORS.text)
        .accessibility_label(`${option.command}: ${option.description}`).on_click((_e,cx) => { cx.stop_propagation(); this.completeSlash(cx,start+i); })
        .child(`${option.command}  ·  ${option.description}`)));
  }

  escape(cx) {
    if (this.slashOptions().length) { this.slashDismissed = this.input.value(); cx.notify(); return; }
    const focused = this.focusId; this.stopTyping(cx); this.focusId = null; if (focused) this.notifyRow(focused, cx); this.refreshPortrait(cx); cx.notify();
    if (!this.term() || this.interrupting) return;
    const status = agents().find(a => a.address === this.contextProps()?.terminal)?.status;
    const termStatus = this.term()?.status;
    if ((status || (typeof termStatus === "string" ? termStatus : termStatus?.state)) !== "working" && !this.waitingReply) return;
    this.interrupting = true; this.sendError = null; cx.notify();
    cx.spawn(async cx => {
      try {
        const r = await hc(["interrupt",this.contextProps()?.terminal]);
        if (r.code !== 0) throw new Error(r.stderr || r.stdout || "Interrupt failed.");
        this.waitingReply = null;
      } catch (e) { this.sendError = `Could not interrupt: ${e.message || e}`; }
      finally { this.interrupting = false; cx.notify(); this.refreshPortrait(cx); }
    });
  }

  async send(cx) {
    const draft = this.input.value();
    const text = draft.trim();
    if (this.pastingImage || this.sending || (!text && !this.attachments.length)) return;
    if (this.detachedChat() && !this.term()) { this.sendError = "This session has ended.";cx.notify();return; }
    if (text.startsWith("/") && this.attachments.length) { this.sendError = "Send images with a message, or remove them before using a slash command."; cx.notify(); return; }
    const attached = [...this.attachments];
    const displayText = text || "What does this image show?";
    const payload = imagePrompt(text, attached);
    const addr = this.contextProps()?.terminal;
    const slash = text.startsWith("/");
    const terminalWasOpen = this.termOpen;
    const sentAt = Date.now();
    this.sending = true;
    this.attachments = [];
    this.historyBrowse = null;
    this.sendError = null;
    this.waitingReply = slash ? null : { ts: sentAt, knownIds: new Set(this.items.map(m => m.id)), active: false };
    this.refreshPortrait(cx);
    const pending = slash ? null : { text: displayText, attachments: attached, ts: sentAt, knownIds: new Set(this.items.map(m => m.id)) };
    if (pending) this.pendingYous.push(pending);
    const forget = () => { this.pendingYous = this.pendingYous.filter((p) => p !== pending); };
    cx.notify();
    this.stickToBottom(cx);
    try {
      if (slash) {
        this.slashCommand = text.split(/\s/)[0];
        this.autoOpened = false;
        this.setTerminal(true, cx);
        // Let GPUI lay out the pane and propagate the PTY size before Codex
        // renders local command output. Resizing afterwards can erase it.
        await cx.sleep(150);
      }
      const r = await hc(["send", addr, payload]);
      if (r.code !== 0) {
        forget();
        this.waitingReply = null;
        this.attachments = attached;
        this.sendError = r.code === 9 ? "She's waiting on you in the terminal above." : (r.stderr || r.stdout || `hc send failed (${r.code})`).trim().split("\n")[0];
      } else {
        // Keep the draft until delivery succeeds. If the user edited it while
        // hc was in flight, their newer work must survive either outcome.
        if (this.input.value() === draft) this.input.set_value("");
        this.sentHistory.push({ text: displayText, ts: sentAt });
        if (slash) {
          this.slashCommand = text.split(/\s/)[0];
          this.autoOpened = false;
          this.setTerminal(true, cx);
          if (!this.detachedChat()) run("pane.focus", { terminal: addr });
        }
      }
    } catch (e) {
      forget();
      this.waitingReply = null;
      this.attachments = attached;
      this.sendError = String(e?.message ?? e);
    }
    if (slash && this.sendError) {
      this.slashCommand = null;
      this.setTerminal(terminalWasOpen, cx);
    }
    this.sending = false;
    this.refreshPortrait(cx);
    cx.notify();
  }

  // ---- layout

  zoom() { return Number(settings().zoom) || 1; }

  portraitSide() {
    return Number(this.cfg.portrait_px) || PORTRAIT_PX / 2;
  }

  /**
   * The character's font (or the override) and its size. `text_scale` grows
   * or shrinks it; for fonts drawn on a pixel grid (`fontStep`) the size snaps
   * to a whole number of grid steps, where every stroke stays even.
   */
  font() {
    const ch = CHARACTERS[this.pin.character ?? this.contextProps()?.character];
    const family = this.cfg.font_override || ch?.font || "PxPlus IBM VGA 8x16";
    let size = Number(this.cfg.text_size_override) || (ch?.fontSize || 16) * (Number(this.cfg.text_scale) || 1);
    const step = this.cfg.font_override || this.cfg.text_size_override ? 0 : ch?.fontStep;
    if (step) size = Math.max(step, Math.round(size / step) * step);
    return { family, size, ligatures: this.cfg.font_override ? true : ch?.ligatures !== false };
  }

  /** Measured glyph widths for the current font, once every probe has reported. */
  glyphTable() {
    const f = this.font();
    const key = `${f.family}|${f.size}|${this.zoom()}`;
    if (this.glyphs.key !== key) { this.glyphs = { key, w: {}, n: 0 }; this.probe = {}; }
    return this.glyphs;
  }

  /** Once every probe has reported: glyph = (probe − 2·x) / 10, with x = probe("x") / 12. */
  settleGlyphs(cx) {
    const g = this.glyphTable();
    if (g.n === GLYPHS.length || !GLYPHS.every((ch) => this.probe[ch] > 0)) return;
    const x = this.probe.x / 12;
    for (const ch of GLYPHS) g.w[ch] = Math.max(0, (this.probe[ch] - 2 * x) / 10);
    g.n = GLYPHS.length;
    cx.notify();
    this.stickToBottom(cx);
  }

  /**
   * How the text is laid out: pixel widths from the measured glyphs (a 2%
   * margin for rounding), or a monospace guess until they are in. The text
   * column holds about `max_columns` characters, however wide the pane.
   */
  grid() {
    const size = this.font().size;
    const lineH = Math.round(size * (Number(this.cfg.line_height) || 1.45));
    const small = Math.max(11, Math.round(size * 0.82));
    const smallLineH = Math.round(small * 1.4);
    const table = this.glyphTable();
    const ready = table.n === GLYPHS.length;
    const avg = ready ? Object.values(table.w).reduce((a, b) => a + b, 0) / GLYPHS.length : size * 0.6;
    const measure = ready ? measurer(table.w, avg) : (str) => str.length * size * 0.6;
    const smallRatio = small / size;
    const listW = this.listW || 800;
    const side = Math.min(this.portraitSide(), Math.max(48, Math.floor(listW * 0.22)));
    this.pin.side = side;
    const portraitBox = side + 12;
    const smallSide = Math.min(Number(this.cfg.small_portrait_px) || SMALL_PX / 2, side);
    const smallBox = smallSide + 12;
    // the text box's inner width: the column cap, or what the pane leaves beside the big face
    const fit = listW - portraitBox - 8 - FRAME - 20 - 4;
    const cap = (Number(this.cfg.max_columns) || 90) * (ready ? measure("abcdefghijklmnopqrstuvwxyz etaoin shrdlu ") / 41 : avg);
    const textW = Math.max(24, Math.min(fit, cap));
    const boxW = textW + FRAME + 20;
    return {
      size, small, lineH, smallLineH, portraitBox, smallBox, smallSide, ready, boxW,
      listWidth: listW, columnW: boxW + 8 + portraitBox,
      textWidth: textW * 0.98,
      youWidth: Math.min(textW, (boxW + 8 + portraitBox) * 0.7) * 0.98,
      measure,
      measureSmall: (str) => measure(str) * smallRatio,
      textPad: FRAME + TEXT_PAD,
      plateH: lineH + 6,
      blockGap: Math.round(lineH * 0.5),
      headGap: Math.round(lineH * 0.9),
      indentStep: measure("    "),
      cellPad: Math.round(size * 0.5),
      youPad: 12,
      sepH: Math.round(small * 2.2),
      gap: GAP,
      stage: this.cfg.stage_directions,
      shape: this.font().ligatures ? null : breakLigatures,
      newestId: this.latestId,
      now: Date.now(),
    };
  }

  rows(cx) {
    const g = this.grid();
    const indicator = this.replyIndicator();
    if (indicator) g.newestId = "reply-indicator";
    const t = theme();
    const key = [indicator?.text, this.items.length, this.items.at(-1)?.id, this.items.at(-1)?.face, Math.round(g.textWidth), g.ready, this.glyphs.key, g.portraitBox, g.smallBox, this.pendingYous.map((p) => p.ts).join(","), this.latestId, g.lineH, t.canvas ?? t.background, this.cfg.effects].join("|");
    if (this.rowCache?.key !== key) {
      // Transcript wrapping must not run inside Herdr's 50ms render budget.
      // Use the current geometry with an empty list until the event completes;
      // mixing old row geometry with a new list width clips the whole chat.
      if (cx) {
        if (!this.layoutPending) {
          this.layoutPending = true;
          cx.timer.after(1, cx => {
            this.layoutPending = false;
            this.rows();
            this.syncRowViews(cx);
            cx.notify();
            this.stickToBottom(cx);
          });
        }
        this.rowCache = { key: null, rows: [], g };
        return this.rowCache.rows;
      }
      let items = this.pendingYous.length
        ? [...this.items, ...this.pendingYous.map((p, i) => ({ kind: "you", id: `pending-${i}`, parts: [{ t: "say", s: p.text }], attachments: p.attachments, pending: true }))]
        : this.items;
      if (indicator) items = [...items, { kind: "say", id: "reply-indicator", temporary: true, parts: [{ t: "stage", s: indicator.text }] }];
      this.rowCache = { key, rows: layoutRows(items, g), g };
    }
    return this.rowCache.rows;
  }

  /**
   * One retained view per row, by item id. A new layout re-props only the rows
   * whose drawing changed (text, face, size, theme); vanished rows are released.
   */
  syncRowViews(cx) {
    const rows = this.rowCache?.rows ?? [], g = this.rowCache?.g, keep = new Set();
    if (!g) return;
    const t = theme(), look = [t.canvas ?? t.background, this.cfg.effects, g.listWidth, g.columnW, g.size, g.lineH, g.small, g.ready];
    for (const r of rows) {
      if (r.spacer || r.item?.temporary) continue;
      keep.add(r.item.id);
      const signature = JSON.stringify([r.height, r.big, r.nameplate, r.sep ? r.label : null, r.item.face, r.item.pending, r.item.activity?.length, r.item.attachments?.map((a) => a.preview), r.item.sender, r.lines, look]);
      const old = this.rowViews.get(r.item.id);
      if (!old) this.rowViews.set(r.item.id, { signature, view: cx.new(ChatRow, { owner: this, r, g }) });
      else if (old.signature !== signature) { old.signature = signature; old.view.set_props({ owner: this, r, g }); }
    }
    for (const [id, v] of this.rowViews) if (!keep.has(id)) { v.view.release(); this.rowViews.delete(id); }
  }

  /** Redraws one retained row. Without one, the whole window when `orWindow`, else nothing. */
  notifyRow(id, cx, orWindow = true) {
    const v = id ? this.rowViews.get(id) : null;
    if (v) cx.notify(v.view); else if (orWindow) cx.notify();
  }

  myPane() {
    if (this.detachedChat()) return null;
    const tab = this.contextProps()?.tab;
    return panes().find((p) => p.mod === "companion" && (!tab || p.tab === tab))?.pane;
  }

  /**
   * Closes the box. Alone in its tab (the agent's terminal is gone), it closes
   * the tab instead, confirmed: as the last tab of its space, a plain close
   * would wait on a dialog nobody answers.
   */
  closeSelf() {
    const pane = this.myPane();
    if (!pane) return;
    this.closing = true;
    closeBattlefield(this);
    const tab = this.contextProps()?.tab;
    const alone = tab && panes().filter((p) => p.tab === tab).length === 1;
    if (alone) run("tab.close", { id: tab, confirmed: true });
    else run("pane.close", { pane });
  }

  // ---- view

  render(cx) {
    try { return this.renderContent(cx); }
    catch (e) { this.renderFailure = { ts: Date.now(), terminal: this.contextProps()?.terminal, error: `${String(e)}\n${e?.stack || ""}` }; throw e; }
  }

  renderContent(cx) {
    if (this.questDialog) return questDetail(this,cx);
    if (this.battlefieldMode) return battlefieldView(this,cx,Companion);
    const t = theme();
    const term = this.term();
    const id = this.characterId(term);
    const ch = id ? CHARACTERS[id] : null;
    const outside = t.canvas ?? t.background;

    const root = v_flex()
      .id("companion-root")
      .size_full().min_w(0).min_h(0).overflow_hidden()
      .on_size_change((s, cx) => {
        // Measure the pane, not the list's intrinsic content width. Otherwise
        // old fixed-width rows can keep the measurement wide after a split.
        const paneHeight = s.height / this.zoom();
        if (Math.abs(paneHeight - (this.paneH || 0)) > 1) { this.paneH = paneHeight; cx.notify(); }
        const width = Math.max(1, s.width / this.zoom() - 12);
        if (Math.abs(width - this.listW) > 1) {
          this.listW = width;
          this.rowCache = null;
          cx.notify();
          cx.notify(this.portrait);
          this.stickToBottom(cx);
        }
      })
      .bg(outside)
      .p(6)
      .gap(6)
      .font_family(UI_FONT)
      .track_focus(this.focus)
      .key_context("CompanionInput")
      .on_action("companion.escape", (_e, cx) => { cx.stop_propagation(); this.escape(cx); })
      .on_action("companion.slash.up", (_e, cx) => { cx.stop_propagation(); this.moveSlash(-1,cx); })
      .on_action("companion.slash.down", (_e, cx) => { cx.stop_propagation(); this.moveSlash(1,cx); })
      .on_action("companion.slash.tab", (_e, cx) => { cx.stop_propagation(); this.completeSlash(cx); })
      .on_action("companion.image.paste", (_e, cx) => { cx.stop_propagation(); cx.spawn(async (cx) => this.pasteImage(cx)); })
      .on_action("companion.history.previous", (_e, cx) => { cx.stop_propagation(); this.browseHistory(-1, cx); })
      .on_action("companion.history.next", (_e, cx) => { cx.stop_propagation(); this.browseHistory(1, cx); })
      .on_click((_e, cx) => { if (this.typingId) { this.stopTyping(cx); cx.notify(); this.refreshPortrait(cx); } })
      ;

    if (!this.contextProps()?.floating) root.child(div().id("open-battlefield").text_size(13).text_color(COLORS.light).py(4).child("← Hub").on_click((_e,cx)=>{cx.spawn(cx=>this.openView(["hub"],cx));}));
    if (!this.detachedChat()) root.child(boardView(this, cx));
    if (!ch) return root.child(this.notice(t, this.seenLabel ? "This companion was released." : "No companion here.", true));

    const ended = !term && this.seenLive;
    const rows = this.rows(cx);
    const g = this.rowCache.g;
    const frame = { fill: COLORS.fill, light: COLORS.light, dark: COLORS.dark, outside, u: 2 };
    this.rowContext = { ch, frame };

    const list = div()
      .id("chat")
      .font_family(this.font().family)
      .w_full().min_w(0).overflow_hidden()
      .relative()
      .flex_1()
      .min_h(0)
      // Row heights depend on the width and the measured cell: when either changes, stay with the newest row.
      .on_size_change((s, cx) => {
        const h = Math.abs(s.height / this.zoom() - (this.listH ?? 0)) > 1;
        if (h) { this.listH = s.height / this.zoom(); cx.notify(); this.stickToBottom(cx); }
      })
      .child(
        rows.length
          ? this.chatList(rows, ch, g, frame)
          : div().size_full().flex().items_end().child(div().text_color(COLORS.dim).child(ended ? `${ch.name} waves goodbye. The session has ended.` : `${ch.name} is ready.`)),
      )
      // Invisible probes measure every character of the box font once (outside
      // the virtual list: a size handler inside its rows blanks the list).
      .when(!g.ready, (el) => el.children(GLYPHS.map((ch, i) =>
        div().id(`glyph-${i}`).absolute().top(0).left(0).opacity(0).text_size(g.size).whitespace_nowrap()
          // a space alone may not measure: "x x" minus "xx" is done by bracketing every glyph with x
          .child(`x${ch.repeat(10)}x`)
          .on_size_change((s, cx) => { this.probe[ch] = s.width / this.zoom(); this.settleGlyphs(cx); }),
      )));

    const controlGrid = { ...g, size: 16, small: 13, lineH: 24, smallLineH: 18 };
    const actions = this.actions(ch, controlGrid);
    const ask = this.askPanel(ch, controlGrid, frame);
    const party = this.detachedChat() ? null : this.partyHud(cx);
    const resources = shared("companion.children");
    const resourceRow = childrenFresh(resources) ? resources.rows.find(r => r.terminal === this.contextProps()?.terminal && r.spawn === this.contextProps()?.spawn) : null;
    const instructions = this.instructionsPanel();
    return root.when(Boolean(party), el => el.child(party)).when(Boolean(instructions), el => el.child(instructions)).child(this.worktreePanel()).child(resourceMeters(resourceRow?.vitals, false, "companion-vitals")).child(list).child(this.questLog(resourceRow?.quests, ch)).when(Boolean(ask), (el) => el.child(ask)).when(Boolean(actions), (el) => el.child(actions)).child(this.inputRow(t, ch, term, ended));
  }

  /**
   * The rows in a virtual list, bottom-anchored like a chat: while they don't
   * fill the pane, a spacer row on top pushes them down to the input field.
   */
  chatList(rows, ch, g, frame) {
    const total = rows.reduce((n, r) => n + r.height, 0);
    const spare = Math.max(0, Math.floor((this.listH ?? 0) - total));
    const all = spare > 0 ? [{ spacer: true, height: spare, item: { id: "spacer" } }, ...rows] : rows;
    const list = v_virtual_list("chat-rows", all.length, all.map((r) => r.height), (i) => all[i].item.id, (range) =>
      all.slice(range.start, range.end).map((r) => r.spacer ? div().id("spacer").w(g.listWidth).h(r.height)
        : r.item.temporary ? this.safeRow(r, ch, g, frame)
        : (this.rowViews.get(r.item.id)?.view ?? this.safeRow(r, ch, g, frame))),
    ).track_scroll(this.scroll).w(g.listWidth).h_full().min_w(0)
      .on_item_click((key, cx) => { this.clickedMessage = key; if (this.typingId) { this.stopTyping(cx); this.refreshPortrait(cx); cx.notify(); } })
      .on_item_secondary_click((key, _e, cx) => { const it = this.items.find((m) => m.id === key); if (it) this.copy(it, cx); });
    // VirtualList only dispatches item callbacks. A real Div receives the
    // bubbling native click event, including the system double-click count.
    return div().id("chat-click-surface").w(g.listWidth).h_full().min_w(0).child(list)
      .on_click((e,cx) => { cx.stop_propagation(); const key = this.clickedMessage; this.clickedMessage = null; if (e.click_count === 2 && key) this.clickItem(key,cx); });
  }

  /** A row that throws would blank the whole list (the error ends the list's render): show it in place instead. */
  safeRow(r, ch, g, frame) {
    try {
      return this.row(r, ch, g, frame);
    } catch (e) {
      return div().id(`err-${r.item.id}`).w_full().h(r.height).px(12).text_size(12).text_color("#ff6b6b").child(`companion: this message couldn't be drawn (${String(e?.message ?? e).slice(0, 160)})`);
    }
  }

  /**
   * Plays a message's effects for `effect_seconds`: one clock for every box,
   * ticking only while something plays (each tick redraws the window).
   */
  playEffects(id, cx) {
    if (this.cfg.effects === false) return;
    this.fxStart.set(id, Date.now());
    if (this.fxTimer) return;
    this.fxTimer = cx.timer.every(60, (cx) => {
      const until = (Number(this.cfg.effect_seconds) || 8) * 1000;
      const ended = [...this.fxStart].filter(([, t0]) => Date.now() - t0 > until).map(([k]) => k);
      for (const k of ended) this.fxStart.delete(k);
      if (!this.fxStart.size) { this.fxTimer?.cancel(); this.fxTimer = null; }
      // The playing rows, and a last still frame for the ended ones; a row that is gone plays no more.
      for (const k of [...this.fxStart.keys(), ...ended]) { if (this.rowViews.has(k)) this.notifyRow(k, cx, false); else this.fxStart.delete(k); }
    });
  }

  /** Double-click selects a message; native click counts respect the system double-click setting. */
  clickItem(key, cx) {
    if (this.typingId) { this.stopTyping(cx); this.refreshPortrait(cx); cx.notify(); return; }
    const it = this.items.find((m) => m.id === key);
    if (it && hasEffects(it.blocks)) this.playEffects(it.id, cx);
    const previous = this.focusId;
    this.focusId = it && this.focusId !== key ? key : null;
    if (previous) this.notifyRow(previous, cx);
    if (this.focusId) this.notifyRow(this.focusId, cx);
    cx.notify();
  }

  copy(it, cx) {
    cx.write_to_clipboard(it.raw ?? it.text ?? (it.parts ?? []).map((p) => p.s).join("\n\n"));
    this.copiedId = it.id;
    cx.notify();
    cx.timer.after(1400, (cx) => { if (this.copiedId === it.id) { this.copiedId = null; cx.notify(); } });
  }

  /**
   * A permission question from the agent, answered here: what it wants to do,
   * then Allow / Always allow / Deny / Answer in terminal.
   */
  askPanel(ch, g, frame) {
    const ask = this.ask;
    if (!ask || this.answered[ask.id]) return null;
    if (ask.questions?.length) return this.questionPanel(ch, g);
    const verb = { Bash: "run", Edit: "edit", MultiEdit: "edit", Write: "write", Read: "read", WebFetch: "fetch", WebSearch: "search for" }[ask.tool] ?? `use ${ask.tool} on`;
    const btn = (id, label, kind, strong) => div().id(id).px(12).py(4).border(2).border_color(strong ? ch.plate : COLORS.dark).bg(strong ? ch.plate : COLORS.fill)
      .text_color(strong ? "#ffffff" : COLORS.light).hover((st) => st.border_color(COLORS.light)).on_click((_e, cx) => { cx.stop_propagation(); this.answer(kind, cx); }).child(label);
    const body = v_flex().gap(6).p(10).text_size(g.size).line_height(`${g.lineH}px`)
      .child(h_flex().gap(8).items_center()
        .child(div().px(8).py(1).bg(ch.plate).text_color("#ffffff").child(ch.name))
        .child(div().text_color(COLORS.text).child(`needs your OK to ${verb}:`)))
      .child(div().text_color(COLORS.code).child(ask.summary || ask.tool))
      .when(Boolean(ask.detail), (el) => el.child(div().max_h(g.lineH * 6).overflow_hidden().text_size(g.small).line_height(`${g.smallLineH}px`).text_color(COLORS.dim).child(ask.detail)))
      .child(h_flex().flex_wrap().gap(8).pt(4)
        .child(btn("ask-allow", "Allow", "allow", true))
        .when(Boolean(ask.canAlways), (el) => el.child(btn("ask-always", "Always allow", "always", false)))
        .child(btn("ask-deny", "Deny", "deny", false))
        .child(btn("ask-terminal", "Answer in terminal", "terminal", false)));
    const side = g.smallSide;
    const face = div().relative().w(side).h(side).child(portraitElement("ask-face", this.pin.character, "blocked", true, true));
    return h_flex().id("ask").flex_none().w_full().justify_center().child(
      h_flex().w(g.columnW).gap(8).items_start()
        .child(div().flex_1().child(pixelFrame("ask-frame", body, { ...frame, light: ch.plate })))
        .child(div().flex_none().w(g.smallBox).h(g.smallBox).child(pixelFrame("ask-pf", div().flex().size_full().items_center().justify_center().bg(COLORS.well).child(face), frame))),
    );
  }

  choiceState() {
    if (this.choice?.id !== this.ask?.id) {
      this.choice = { id: this.ask?.id, page: 0, cursor: 0, picked: [], answers: {} };
      this.choiceText.set_value("");
    }
    return this.choice;
  }

  choose(index, cx) {
    const state = this.choiceState(), q = this.ask?.questions?.[state.page];
    if (!q?.options[index]) return;
    state.cursor = index;
    state.picked = q.multiSelect
      ? state.picked.includes(index) ? state.picked.filter(i => i !== index) : [...state.picked, index]
      : [index];
    this.choiceText.set_value("");
    this.choiceFocus.focus();
    cx.notify();
  }

  confirmChoice(cx) {
    const state = this.choiceState(), q = this.ask?.questions?.[state.page];
    if (!q) return;
    const value = this.choiceText.value().trim() || state.picked.map(i => q.options[i].label).join(", ");
    if (!value) return;
    state.answers[q.question] = value;
    if (state.page + 1 === this.ask.questions.length) this.answer({ answers: { ...state.answers } }, cx);
    else { state.page++; state.cursor = 0; state.picked = []; this.choiceText.set_value(""); cx.notify(); }
  }

  questionPanel(ch, g) {
    const state = this.choiceState(), q = this.ask.questions[state.page];
    const button = (id, label, fn) => div().id(id).px(8).py(4).border(1).border_color(ch.plate).text_color(COLORS.light).child(label)
      .on_click((_e, cx) => { cx.stop_propagation(); fn(cx); });
    let menu = v_flex().id("question-options").min_w(0).gap(4).track_focus(this.choiceFocus).key_context("CompanionChoices");
    for (const key of ["up", "down", "enter", "space", "1", "2", "3", "4", "5", "6", "7", "8", "9"]) {
      menu = menu.on_action(`companion.choice.${key}`, (_e, cx) => {
        cx.stop_propagation();
        if (key === "up" || key === "down") { state.cursor = (state.cursor + (key === "up" ? -1 : 1) + q.options.length) % q.options.length; cx.notify(); }
        else if (key === "enter") { if (!q.multiSelect && !this.choiceText.value().trim()) this.choose(state.cursor, cx); this.confirmChoice(cx); }
        else this.choose(key === "space" ? state.cursor : Number(key) - 1, cx);
      });
    }
    menu = menu.children(q.options.map((option, i) => v_flex().id(`choice-${i}`).min_w(0).p(6).gap(2)
      .bg(state.picked.includes(i) ? COLORS.you : COLORS.fill).border(1).border_color(state.cursor === i ? ch.plate : COLORS.dark)
      .child(div().text_color(COLORS.light).child(`${state.cursor === i ? "▶" : " "} ${i + 1}. ${state.picked.includes(i) ? "✓ " : ""}${option.label}`))
      .when(Boolean(option.description), el => el.child(div().text_size(g.small).text_color(COLORS.dim).child(option.description)))
      .on_click((_e, cx) => { cx.stop_propagation(); this.choose(i, cx); })));
    return v_flex().id("question-panel").flex_none().min_w(0).w_full().max_h(Math.max(180, (this.paneH || 600) * 0.55)).overflow_y_scroll().gap(6).p(8)
      .bg(COLORS.fill).border(2).border_color(ch.plate).text_size(g.small).text_color(COLORS.light)
      .child(div().child(`${ch.name} asks · ${state.page + 1}/${this.ask.questions.length}`))
      .child(div().text_size(g.size).child(q.question))
      .child(div().text_color(COLORS.dim).child(!q.options.length ? "Type your answer, then confirm." : q.multiSelect ? "Choose one or more. Click an option to use ↑↓ / 1–9 / Space; Enter confirms." : "Choose an option, then confirm. Click an option to use ↑↓ / 1–9 / Enter."))
      .when(q.options.length > 0, el => el.child(menu))
      .child(Textarea.new(this.choiceText).w_full().min_h(32).bg(COLORS.you).px(6))
      .child(h_flex().flex_wrap().gap(8)
        .child(button("choice-confirm", state.page + 1 === this.ask.questions.length ? "Send answer" : "Next question", cx => this.confirmChoice(cx)))
        .child(button("choice-terminal", "Answer in terminal", cx => this.answer("terminal", cx))));
  }

  questLog(tasks, ch) {
    if (!tasks?.length) return div();
    const key = `companion.quests.${this.contextProps()?.terminal}.${this.contextProps()?.spawn}`;
    const open = shared(key) === true;
    const done = tasks.filter(t => t.status === "completed").length;
    const working = tasks.filter(t => t.status === "in_progress").length;
    return v_flex().id("quest-log").w_full().min_w(0).flex_none().text_size(13).gap(4)
      .child(div().id("quest-toggle").py(4).text_color(ch.plate).cursor_pointer()
        .on_click((_e, cx) => { setShared(key, !open); cx.notify(); })
        .child(`${open ? "▾" : "▸"} Quest log · ${done}/${tasks.length} complete${working ? ` · ${working} working` : ""}`))
      .when(open, el => el.child(v_flex().id("quest-tasks").max_h(Math.min(180, (this.paneH || 600) * 0.22)).overflow_y_scrollbar().gap(4)
        .children(tasks.map((t, i) => div().id(`quest-${i}`).text_color(t.status === "in_progress" ? ch.plate : t.status === "completed" ? COLORS.dim : COLORS.light)
          .child(`${t.status === "completed" ? "✓" : t.status === "in_progress" ? "◆" : "○"} ${t.text}`)))));
  }

  /** Below the chat: actions and code attachments for the selected box. */
  actions(ch, g) {
    const it = this.items.find((m) => m.id === this.focusId);
    const btn = (id, label, fn) => div().id(id).px(8).py(2).border(1).border_color(COLORS.dark).text_color(COLORS.light)
      .hover((st) => st.border_color(ch.plate)).on_click((_e, cx) => { cx.stop_propagation(); fn(cx); }).child(label);
    if (!it) return null;
    const bar = h_flex().flex_wrap().min_w(0).gap(8).items_center().text_size(Math.max(11, g.small - 1)).text_color(COLORS.dim)
      .child(div().child(it.sender ? `${CHARACTERS[it.sender.character]?.name ?? it.sender.name ?? it.sender.terminal}’s message:` : it.kind === "you" ? "Your message:" : `${ch.name}'s message:`))
      .child(btn("act-copy", this.copiedId === it.id ? "copied ✓" : "copy", (cx) => this.copy(it, cx)))
      .child(btn("act-close", "✕", (cx) => { const id = this.focusId; this.focusId = null; if (id) this.notifyRow(id, cx); cx.notify(); }))
      .child(div().text_color(COLORS.off).child("right-click a box to copy it"));
    if (!it.activity?.length) return bar;
    const log = v_flex().id("activity-log").min_w(0).w_full().max_h(Math.min(240, (this.paneH || 600) * 0.3)).overflow_y_scroll().gap(6).p(8).bg(COLORS.fill)
      .children(it.activity.map((a, i) => v_flex().id(`activity-${i}`).min_w(0).gap(2)
        .child(div().text_color(a.outcome === "failed" ? "#ff8b83" : COLORS.light).child(`${a.tool} · ${{ returned: "Returned", failed: "Failed", unconfirmed: "No result recorded" }[a.outcome] ?? "Unknown"}${a.summary ? ` · ${a.summary}` : ""}`))
        .when(Boolean(a.result), el => el.child(div().text_color(COLORS.dim).child(a.result)))
        .on_mouse_down("right", (_e, cx) => { cx.stop_propagation(); cx.write_to_clipboard(`${a.tool}: ${a.summary}\n${a.outcome}\n${a.result || ""}`); })));
    return v_flex().min_w(0).w_full().flex_none().gap(4).text_size(g.small).child(bar)
      .child(div().text_color(COLORS.dim).child("Recorded tools · last 60 · result previews · right-click a tool to copy"))
      .child(log);
  }

  activitySummary(it) {
    const counts = new Map();
    for (const a of it.activity ?? []) counts.set(a.tool, (counts.get(a.tool) || 0) + 1);
    const failed = (it.activity ?? []).filter(a => a.outcome === "failed").length;
    return `${[...counts].map(([tool, n]) => `${tool} ×${n}`).join(" · ")}${failed ? ` · ${failed} failed` : ""} · double-click reply for tools ▸`;
  }

  /**
   * One chat row, in a column centred in the pane: a turn separator, your
   * prompt on the right, or her box with a face (big on the newest box).
   * No event handlers in here: gpui-kit refuses them inside list item
   * renderers, and the error blanks the whole list. Clicks come from the
   * list's on_item_click / on_item_secondary_click instead.
   */
  row(r, ch, g, frame) {
    const it = r.item;
    const column = (inner) => h_flex().id(`row-${it.id}`).w(g.listWidth).min_w(0).h(r.height).justify_center().child(inner.flex_none().min_w(0));
    if (r.sep) {
      return column(h_flex().w(g.columnW).h(r.height).items_center().gap(10).text_size(g.small).text_color(COLORS.off)
        .child(div().flex_1().h(1).bg(COLORS.rule)).child(div().child(r.label)).child(div().flex_1().h(1).bg(COLORS.rule)));
    }
    if (it.kind === "you") {
      const sender = it.sender && CHARACTERS[it.sender.character];
      const thumb = Math.min(96, Math.floor((g.youWidth - 8 * ((it.attachments?.length || 1) - 1)) / (it.attachments?.length || 1)));
      const bubble = v_flex().px(10).py(4).border(1).border_color(sender?.plate ?? (this.focusId === it.id ? ch.plate : COLORS.you)).bg(COLORS.you)
        .text_size(g.small).line_height(`${g.smallLineH}px`).text_color(it.pending ? COLORS.dim : COLORS.light)
        .when(Boolean(it.sender), (el) => el.child(h_flex().h(g.plateH).items_start().child(
          div().px(8).py(1).bg(sender?.plate ?? COLORS.dark).text_color("#141428").child(sender?.name ?? it.sender.name ?? `From ${it.sender.terminal}`))))
        .when(Boolean(it.attachments?.length), (el) => el.child(h_flex().h(104).gap(8).items_center().children(
          (it.attachments ?? []).map((a) => image(a.preview).w(thumb).h(thumb)))))
        .children(r.lines.map((l, i) => div().id(`y-${it.id}-${i}`).h(l.h).pl(l.indent || 0).whitespace_nowrap().child(l.segs.map((sg) => sg.s).join("") || " ")));
      return column(h_flex().w(g.columnW).h(r.height).justify_end().items_start().gap(8)
        .when(Boolean(sender), (el) => el.child(div().flex_none().w(g.smallBox).h(g.smallBox).child(pixelFrame(`sender-${it.id}`,
          div().flex().size_full().items_center().justify_center().bg(COLORS.well).child(
            div().relative().w(g.smallSide).h(g.smallSide).child(portraitElement(`sender-face-${it.id}`, it.sender.character, "idle", true, true))),
          { ...frame, light: sender.plate }))))
        .child(bubble));
    }
    const newest = r.big;
    const selecting = this.focusId === it.id; // clicked: framed in her colour, actions below the chat
    const lines = it.id === this.typingId ? visibleRich(r.lines, this.revealed) : r.lines;
    const plateLight = lighten(ch.plate);
    const color = (k) => (k === "code" ? COLORS.code : k === "link" ? COLORS.link : k === "bold" || k === "head" ? plateLight : k === "stage" ? COLORS.dim : k === "marker" ? ch.plate : COLORS.text);
    const t0 = this.fxStart.get(it.id);
    const fxT = t0 === undefined ? null : Date.now() - t0;
    let letterIndex = 0; // rainbows and waves flow on across lines
    const fxSeg = (sg, key) => {
      if (this.cfg.effects === false) return div().id(key).flex_none().whitespace_nowrap().text_color(plateLight).child(sg.s);
      if (sg.fx === "pulse") {
        const el = div().id(key).flex_none().whitespace_nowrap().text_color(plateLight).child(sg.s);
        return fxT === null ? el : el.loop("opacity", { from: 0.35, to: 1, period: 900 });
      }
      return h_flex().id(key).flex_none().children([...sg.s].map((ch, j) => {
        const L = fxLetter(sg.fx, letterIndex++, fxT, g.size);
        return div().id(`${key}-${j}`).flex_none().whitespace_nowrap().relative().top(L.dy).left(L.dx)
          .text_color(L.color ?? plateLight).child(ch);
      }));
    };
    const seg = (sg, key) => (sg.k === "fx" ? fxSeg(sg, key)
      : div().id(key).flex_none().whitespace_nowrap().text_color(color(sg.k)).when(sg.k === "link", (el) => el.underline()).child(sg.s));
    const line = (l, i) => {
      if (l.files) return div().h(l.h).w_full().child(this.fileViews.get(l.files)?.view);
      if (l.code) return div().h(l.h).w_full().child(this.codeViews.get(l.code.key)?.view);
      if (l.cells) {
        return h_flex().id(`l-${it.id}-${i}`).h(l.h).items_center().when(Boolean(l.header), (el) => el.border_b(1).border_color(COLORS.dark))
          .children(l.cells.map((c, j) => h_flex().id(`c-${it.id}-${i}-${j}`).flex_none().w(c.w).px(g.cellPad)
            .children(c.segs.map((sg, k) => seg(sg, `s-${it.id}-${i}-${j}-${k}`)))));
      }
      return h_flex().id(`l-${it.id}-${i}`).h(l.h).pl(l.indent || 0).children(l.segs.map((sg, k) => seg(sg, `s-${it.id}-${i}-${k}`)));
    };
    const body = v_flex().id(`tb-${it.id}`).w_full().children(lines.map(line));
    const text = v_flex().size_full().min_w(0).px(10).py(8).text_size(g.size).line_height(`${g.lineH}px`)
      .when(r.nameplate, (el) => el.child(h_flex().h(g.plateH).items_start().child(div().px(8).py(1).bg(ch.plate).text_color("#ffffff").child(ch.name))))
      .child(body);
    const boxFrame = selecting ? { ...frame, light: ch.plate } : frame;
    const side = newest ? this.pin.side : g.smallSide;
    const faceBox = newest ? g.portraitBox : g.smallBox;
    const face = newest
      ? this.portrait
      : div().relative().w(side).h(side).child(portraitElement(`f-${it.id}`, it.character ?? this.contextProps()?.character, it.face ?? "idle", true, true));
    const activityH = it.activity?.length ? g.smallLineH + 8 : 0;
    const contentH = r.height - activityH;
    const boxes = h_flex().w(g.columnW).h(contentH).items_start().gap(8).pb(g.gap)
      .child(div().flex_none().min_w(0).max_w(g.boxW).w(g.boxW).h(contentH - g.gap).child(pixelFrame(`tf-${it.id}`, text, boxFrame)))
      .child(div().flex_none().w(g.portraitBox).h(faceBox).flex().justify_center().child(
        div().w(faceBox).h(faceBox).child(pixelFrame(`pf-${it.id}`, div().flex().size_full().items_center().justify_center().bg(COLORS.well).child(face), frame)),
      ));
    return column(v_flex().w(g.columnW).h(r.height).child(boxes)
      .when(Boolean(activityH), el => el.child(div().h(activityH).text_size(g.small).text_color(COLORS.dim).whitespace_nowrap().overflow_hidden().child(this.activitySummary(it)))));
  }

  inputRow(t, ch, term, ended) {
    const blocked = term && this.terminalBlocked(term);
    const note = ended ? "The session has ended." : blocked && !this.pin.asking() ? `${ch.name} needs you in the terminal above.` : this.sendError;
    return v_flex().w_full().min_w(0).flex_none().gap(4)
      .when(Boolean(this.attachments.length), (el) => el.child(h_flex().flex_wrap().gap(8).children(this.attachments.map((a, i) =>
        v_flex().gap(2).child(image(a.preview).w(96).h(96))
          .child(div().id(`remove-image-${i}`).text_size(12).text_color(COLORS.light).child(`Image ${i + 1} · Remove`)
            .on_click((_e, cx) => { this.attachments.splice(i, 1); cx.notify(); }))
      ))))
      .when(this.pastingImage, (el) => el.child(div().text_size(12).text_color(COLORS.dim).child("Pasting image…")))
      .when(Boolean(this.slashCommand) && !ended, (el) => el.child(h_flex().gap(8).items_center().text_size(12).text_color(COLORS.dim)
        .child(div().child(`${this.slashCommand} sent to the agent's terminal above.`))
        .child(div().id("back-to-chat").px(8).py(3).border(1).border_color(ch.plate).text_color(COLORS.light)
          .hover((st) => st.text_color(ch.plate)).child("Back to chat")
          .on_click((_e, cx) => { cx.stop_propagation(); this.backToChat(cx); }))))
      .when(Boolean(this.slashOptions().length), el => el.child(this.slashMenu(ch)))
      .when(this.interrupting, el => el.child(div().text_size(12).text_color(COLORS.dim).child("Interrupting…")))
      .when(Boolean(note), (el) => el.child(div().text_size(12).text_color(blocked ? (t.blocked ?? COLORS.dim) : COLORS.dim).child(note)))
      .child(
        // The field takes the whole width; the hints and the terminal toggle sit on their own row beneath it.
        v_flex().w_full().min_w(0).key_context(this.slashOptions().length ? "CompanionSlash" : this.canRecallWithArrows() ? "CompanionRecall" : "CompanionDraft").gap(4).items_end().child(
          Textarea.new(this.input).w_full().min_w(0).min_h(INPUT_H - 4).px(10).border(2).border_color(blocked ? (t.blocked ?? ch.plate) : COLORS.dark)
            .bg(COLORS.fill).text_color(COLORS.text).text_size(16),
        ).child(h_flex().flex_none().flex_wrap().gap(8).items_center()
          // Cmd+V / Ctrl+V paste images and ⇧⏎ adds a line (see the guide); the row keeps the hints that are not obvious.
          .child(div().text_color(COLORS.dim).text_size(12).child("⏎ send · ⌥↑↓ history · Esc stop"))
          .child(div().id("term-toggle").px(6).py(2).text_size(12).text_color(COLORS.dim).hover((st) => st.text_color(COLORS.light))
            .on_click((_e, cx) => { if (this.detachedChat()) this.setTerminal(true,cx); else if (this.slashCommand && this.termOpen) this.backToChat(cx); else { this.autoOpened = false; this.setTerminal(!this.termOpen, cx); } })
            .child(this.detachedChat() ? "Terminal ↗" : this.termOpen ? "terminal ▾" : "terminal ▴"))),
      );
  }

  notice(t, text, closable) {
    return h_flex()
      .size_full()
      .items_center()
      .justify_center()
      .gap(10)
      .text_color(t.dim)
      .child(div().child(text))
      .when(closable && Boolean(this.myPane()), (el) =>
        el.child(div().id("close").px(8).py(2).border(1).border_color(t.border).hover((s) => s.bg(t.hover)).on_click(() => this.closeSelf()).child("Close")),
      );
  }

  dispose() {
    if(this.disposed)return;
    this.disposed=true;
    this.closing = true;
    this.dataTimer?.cancel();this.portraitTimer?.cancel();this.fxTimer?.cancel();
    closeBattlefield(this);
    for(const w of this.battleChats || []) {releaseChatResources(w.resourceKey);w.view.release();}
    this.battleChats=[];
    if (this.questDialog) { this.questTimer?.cancel(); return; }
    this.revealTimer?.cancel();
    for (const { view } of this.codeViews.values()) view.release();
    this.codeViews.clear();
    for (const {view} of this.fileViews.values()) view.release();
    this.fileViews.clear();
    for (const { view } of this.rowViews.values()) view.release();
    this.rowViews.clear();
    if(PORTRAIT_INPUT.get(this.key)===this.pin)PORTRAIT_INPUT.delete(this.key);
  }

  async close(_cx) {this.dispose();}
}
// The party HUD, worktree editor and shared instructions editor (party.js).
Object.assign(Companion.prototype, partyMethods);
