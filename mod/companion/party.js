// The party HUD: every live companion grouped by project and worktree, with
// add, dismiss, worktree rename/nuke and the shared instructions editor.
// The methods are mixed into the Companion view (they use its pane size, zoom,
// state folder and props through `this`); initParty sets up their state.

import { div } from "gpui-kit";
import { h_flex, v_flex, TextareaState, Textarea, Popover } from "gpui-base";
import { terminals, agents, shared, setShared, appHome, exec, readTextFile, writeTextFile, run, notify as toast } from "herdr";
import { refreshBoard, boardBudget } from "./quest-board.js";
import { openBattleChat } from "./battlefield.js";
import { resourceMeters } from "./vitals.js";
import { canHaveNews, hasNews, loadSeen } from "./news.js";
import { completions, leaderboard } from "./leaderboard.js";
import { CHARACTERS } from "./sprites.js";
import { COLORS, labelOf, portraitElement } from "./box.js";
import { pollData, publishChanged, dataFresh } from "./live-data.js";

const fileKey = (t) => String(t).replaceAll("/", "__");
const invalidateWorkspaces=()=>setShared("companion.workspaces.poll",(Number(shared("companion.workspaces.poll"))||0)+1);

/** Focus handles, editors and caches the party HUD needs; call from the owner's init. */
export function initParty(owner, cx) {
  owner.partyAsks = {};
  owner.partyStatus = {}; // the companions' status records: when each last finished
  owner.leaderboardFocus = new Map(); // one focus handle per leaderboard row
  owner.partyLoading = false;
  owner.dismissFocus = new Map(owner.partyMembers().map(member => [member.terminal,cx.focus_handle()]));
  owner.partyFocus = new Map(owner.partyMembers().map(member => [member.terminal, cx.focus_handle()]));
  owner.partyGroupFocus = new Map();
  for (const member of owner.partyMembers()) {
    owner.partyGroupFocus.set(`project:${member.project}`, cx.focus_handle());
    owner.partyGroupFocus.set(`worktree:${member.worktree}`, cx.focus_handle());
  }
  owner.partyAddFocus = new Map(owner.partyMembers().map(member => [member.worktree, cx.focus_handle()]));
  owner.projectAddFocus = new Map(owner.partyMembers().map(member => [member.project,cx.focus_handle()]));
  owner.partyToggleFocus = cx.focus_handle();
  owner.partyScrollFocus = cx.focus_handle();
  owner.worktreeActionFocus = new Map();
  for (const member of owner.partyMembers()) for (const action of ["rename","nuke","battle-nuke","battle-add"]) owner.worktreeActionFocus.set(`${action}:${member.worktree}`,cx.focus_handle());
  owner.worktreePanelFocus = new Map(["worktree-save","worktree-cancel","worktree-delete-confirm","worktree-review-refresh"].map(id => [id,cx.focus_handle()]));
  owner.worktreeText = TextareaState.new({placeholder:"Worktree display name", rows:1});
  // Names take dashes for spaces, typed or pasted. A name that already has
  // spaces keeps them until one more arrives. The space key has put a dash at
  // the caret and noted the result; should the host type the space anyway, it
  // is dropped here rather than doubled.
  owner.worktreeText.on("change", (_e,cx) => {
    let v = owner.worktreeText.value();
    const dashed = owner.worktreeDashed, was = owner.worktreeTyped ?? v;
    owner.worktreeDashed = undefined;
    const spaces = (s) => s.split(" ").length - 1;
    if (dashed !== undefined && spaces(v) === spaces(dashed) + 1 && [...v].some((c, i) => c === " " && v.slice(0, i) + v.slice(i + 1) === dashed)) v = dashed;
    const fixed = spaces(v) > spaces(was) ? v.replaceAll(" ", "-") : v;
    if (fixed !== owner.worktreeText.value()) owner.worktreeText.set_value(fixed);
    owner.worktreeTyped = fixed;
    cx.notify();
  });
  owner.worktreeText.on("submit", (_e,cx) => { if (owner.worktreeEditor?.mode === "rename") cx.spawn(cx => owner.saveWorktreeName(cx)); });
  owner.instructionsText = TextareaState.new({ placeholder: "Rules for every new companion, across projects and agent types…", rows: 6 });
  owner.instructionsText.on("change", (_e, cx) => { owner.instructionsNotice = "Unsaved changes"; cx.notify(); });
  owner.instructionsText.on("submit", (e, cx) => { if (!e?.shift) owner.instructionsText.replace("\n"); cx.notify(); });
  owner.instructionsFocus = { open: cx.focus_handle(), save: cx.focus_handle(), close: cx.focus_handle() };
}

export const partyMethods = {
  partyMembers(terminalRows = terminals(), live = agents()) {
    const workspaces = shared("companion.workspaces") || [];
    return terminalRows.filter(t => t.state === "live" && CHARACTERS[labelOf(t, "companion.character")]).map(t => {
      const character = labelOf(t, "companion.character");
      const a = live.find(a => a.address === t.address);
      const status = a?.status ?? (typeof t.status === "string" ? t.status : t.status?.state) ?? t.report?.state ?? null;
      const cached = this.partyAsks[t.address];
      const ask = cached && cached.spawn === labelOf(t, "companion.spawn") && Date.now() - cached.ts < 300000 ? cached : null;
      const state = ask ? "blocked" : status;
      // A stale "done" record must not flag a companion that is working again.
      const news = canHaveNews(state) && hasNews(this.partyStatus?.[t.address], t.address, labelOf(t, "companion.spawn"));
      const reason = ask?.questions?.length ? ask.questions[0].question
        : ask ? `${ask.tool}: ${ask.summary}` : state === "blocked" ? "Needs you in terminal" : null;
      const workspace = workspaces.find(w => w.terminal === t.address && w.spawn === labelOf(t, "companion.spawn"));
      const worktree = workspace?.worktree || labelOf(t, "companion.worktree") || t.cwd || t.address;
      const project = workspace?.project || labelOf(t, "companion.project") || worktree;
      const remote = t.address.includes("/") ? `${t.address.split("/")[0]}:` : "";
      return { terminal: t.address, spawn:labelOf(t,"companion.spawn"), character, state, news, reason, cwd: t.cwd, worktree: remote + worktree, project: remote + project, name: workspace?.name ?? "", branch: workspace?.branch ?? labelOf(t, "companion.branch") ?? "", current: t.address === this.contextProps()?.terminal };
    });
  },

  async refreshParty(cx) {
    if (this.partyLoading || this.closing) return;
    this.partyLoading = true;
    try {
      await refreshBoard(this, cx);
      if(this.closing)return;
      for (const member of this.partyMembers()) {
        if (!this.projectAddFocus.has(member.project)) this.projectAddFocus.set(member.project,cx.focus_handle());
        for (const action of ["rename","nuke","battle-nuke","battle-add"]) if (!this.worktreeActionFocus.has(`${action}:${member.worktree}`)) this.worktreeActionFocus.set(`${action}:${member.worktree}`,cx.focus_handle());
        for (const key of [`project:${member.project}`, `worktree:${member.worktree}`]) {
          if (!this.partyGroupFocus.has(key)) this.partyGroupFocus.set(key, cx.focus_handle());
        }
        if (!this.partyAddFocus.has(member.worktree)) this.partyAddFocus.set(member.worktree, cx.focus_handle());
        if (!this.dismissFocus.has(member.terminal)) this.dismissFocus.set(member.terminal,cx.focus_handle());
        if (!this.partyFocus.has(member.terminal)) this.partyFocus.set(member.terminal, cx.focus_handle());
      }
      for (const row of leaderboard(completions(shared("companion.quest-board")))) if (!this.leaderboardFocus.has(row.character)) this.leaderboardFocus.set(row.character, cx.focus_handle());
      const workspaces=await pollData(`${appHome()}:workspaces`,10000,async()=>{
        const result = await exec(`${appHome()}/helpers/companion-workspaces`, []);
        const rows = JSON.parse(result.stdout);
        if(result.code!==0||!Array.isArray(rows))throw new Error('Could not load workspaces');
        return rows;
      },{revision:shared("companion.workspaces.poll")});
      if(workspaces.value)publishChanged("companion.workspaces",workspaces.value);
      if(this.closing)return;
      if(workspaces.value){
        for (const member of this.partyMembers()) {
          for (const key of [`project:${member.project}`, `worktree:${member.worktree}`]) {
            if (!this.partyGroupFocus.has(key)) this.partyGroupFocus.set(key, cx.focus_handle());
          }
          if (!this.partyAddFocus.has(member.worktree)) this.partyAddFocus.set(member.worktree, cx.focus_handle());
        }
      }
      const children=await pollData(`${appHome()}:children`,5000,async()=>{
        const result = await exec(`${appHome()}/helpers/companion-subagents`, []);
        const rows=JSON.parse(result.stdout);
        if(result.code!==0||!Array.isArray(rows))throw new Error('Could not load companion status');
        return rows;
      });
      if(children.value && JSON.stringify(shared("companion.children")?.rows)!==JSON.stringify(children.value))
        publishChanged("companion.children",{ts:children.success,rows:children.value});
      if(this.closing)return;
      const fresh=dataFresh(`${appHome()}:children`,shared("companion.children"));
      if(this.childrenFresh!==fresh){this.childrenFresh=fresh;cx.notify();}
      const members=this.partyMembers();
      await loadSeen(); // which replies were seen, before the first marks are drawn
      // One pass per companion: its pending permission question, and, when it rests, when it last finished.
      const records=await pollData(`${this.stateDir()}:asks+status`,1500,async()=>{
        const rows=await Promise.all(members.map(async member => {
          if (member.terminal.includes("/")) return [member.terminal, null, null];
          const read=async name=>{ try { return JSON.parse(await readTextFile(`${this.stateDir()}/${name}/${fileKey(member.terminal)}.json`) || "null"); } catch { return null; } };
          const [ask,status]=await Promise.all([read("asks"), canHaveNews(member.state) ? read("status") : null]);
          return [member.terminal, ask, status];
        }));
        return { asks:Object.fromEntries(rows.map(([t,a])=>[t,a])), statuses:Object.fromEntries(rows.map(([t,,s])=>[t,s])) };
      },{revision:members.map(m=>`${m.terminal}:${m.spawn}`).sort().join('|')});
      if(this.closing)return;
      if(records.value && JSON.stringify(records.value.asks)!==JSON.stringify(this.partyAsks)){this.partyAsks=records.value.asks;cx.notify();}
      if(records.value && JSON.stringify(records.value.statuses)!==JSON.stringify(this.partyStatus)){this.partyStatus=records.value.statuses;cx.notify();}
    } finally { this.partyLoading = false; }
  },

  async dismissCompanion(member, cx) {
    const key = `companion.dismiss:${member.terminal}:${member.spawn}`;
    if (shared(key)?.busy || member.terminal.includes("/")) return;
    setShared(key,{busy:true}); cx.notify();
    try {
      const result = await exec(`${appHome()}/helpers/companion-dismiss`,[member.terminal,member.spawn || ""]);
      if (result.code !== 0) throw new Error(result.stderr?.trim() || "Could not dismiss companion.");
      const data = JSON.parse(result.stdout);
      setShared(key,{busy:false});
      setShared("companion.dismiss.notice",(data.warnings || []).join(" "));
      invalidateWorkspaces();
      await this.refreshParty(cx);
    } catch (e) {
      setShared(key,{busy:false});
      const message=`Dismiss ${CHARACTERS[member.character]?.name || member.terminal}: ${String(e?.message || e)}`;
      setShared("companion.dismiss.notice",message);
      toast({title:"Could not remove companion",body:message,level:"error"});
    }
    cx.notify();
  },

  async addProjectWorktree(project, source, cx) {
    const key = `companion.project-add:${project}`;
    if (shared(key)?.busy) return;
    setShared(key,{busy:true}); cx.notify();
    try {
      const result = await exec(`${appHome()}/helpers/companion-project-add`,[source.terminal,source.spawn || ""]);
      if (result.code !== 0) throw new Error(result.stderr?.trim() || "Could not create worktree.");
      const added = JSON.parse(result.stdout);
      if (!added.terminal || !added.worktree) throw new Error("The launcher did not return a worktree.");
      setShared(`companion.collapsed:project:${project}`,false);
      invalidateWorkspaces();
      setShared(key,{busy:false,message:(added.warnings || []).join(" ")});
      await this.refreshParty(cx);
    } catch (e) { const message=String(e?.message || e); setShared(key,{busy:false,message}); toast({title:"Could not create workspace",body:message,level:"error"}); }
    cx.notify();
  },

  async addCompanion(path, terminal, cx) {
    const key = `companion.add:${path}`;
    if (shared(key)?.busy) return;
    setShared(key, { busy: true });
    cx.notify();
    try {
      const result = await exec(`${appHome()}/helpers/companion-add`, [terminal]);
      if (result.code !== 0) throw new Error(result.stderr?.trim() || "Could not launch companion.");
      const added = JSON.parse(result.stdout);
      if (!added.terminal) throw new Error("The launcher did not return a companion.");
      setShared(key, { busy: false, message: (added.warnings || []).join(" ") });
      await this.refreshParty(cx);
    } catch (e) {
      setShared(key, { busy: false, message: String(e?.message || e) });
    }
    cx.notify();
  },

  instructionsPath() { return `${appHome()}/companion/instructions.md`; },

  async openInstructions(cx) {
    if (this.instructionsOpen) { if (this.instructionsLoaded) this.instructionsText.focus(); return; }
    if (this.instructionsSaving || this.instructionsLoading) return;
    this.instructionsOpen = true;
    this.instructionsLoaded = false;
    this.instructionsLoading = true;
    this.instructionsNotice = "Loading…";
    cx.notify();
    try {
      this.instructionsSaved = await readTextFile(this.instructionsPath());
      this.instructionsText.set_value(this.instructionsSaved ?? "");
      this.instructionsLoaded = true;
      this.instructionsNotice = "";
      this.instructionsText.focus();
    } catch (e) { this.instructionsNotice = `Could not load instructions: ${String(e?.message || e)}`; }
    finally { this.instructionsLoading = false; cx.notify(); }
  },

  async saveInstructions(cx) {
    if (!this.instructionsLoaded || this.instructionsSaving) return;
    const text = this.instructionsText.value();
    if (text.length > 32000) { this.instructionsNotice = "Keep shared instructions under 32,000 characters."; cx.notify(); return; }
    this.instructionsSaving = true;
    this.instructionsNotice = "Saving…";
    cx.notify();
    try {
      // Compare against the opened version: another companion's editor must
      // never silently overwrite this editor (or vice versa).
      await writeTextFile(this.instructionsPath(), text, this.instructionsSaved);
      this.instructionsSaved = text;
      this.instructionsNotice = this.instructionsText.value() === text ? "Saved · applies to new companions" : "Saved · you have unsaved edits";
    } catch (e) {
      this.instructionsNotice = `Could not save. Your draft is kept. If edited elsewhere, reload the saved version (or close and reopen the classic editor). ${String(e?.message || e)}`;
    } finally { this.instructionsSaving = false; cx.notify(); }
  },

  instructionsPanel({height=0,overlay=false} = {}) {
    if (!this.instructionsOpen) return null;
    const button = (key, label, action) => div().id(`instructions-${key}`).px(8).py(4).border(1).border_color(COLORS.dark)
      .role("button").accessibility_label(label).track_focus(this.instructionsFocus[key]).tab_stop(true)
      .on_click((_e, cx) => { cx.stop_propagation(); action(cx); })
      .on_key_down((e, cx) => { if (e.key === "enter" || e.key === "space") { cx.stop_propagation(); action(cx); } }).child(label);
    return v_flex().id("shared-instructions-editor").w_full().min_w(0).flex_none().when(!overlay,el=>el.max_h(Math.max(130, Math.min(320, (this.paneH || 600) * 0.45))))
      .overflow_y_scroll().gap(6).p(8).bg(COLORS.fill).border(1).border_color(COLORS.dark).text_size(13).text_color(COLORS.light)
      .key_context("CompanionInstructions")
      .child(div().child("Shared instructions"))
      .child(div().text_color(COLORS.dim).child("For all new Claude and Codex companions, including +. Existing sessions keep their original instructions. Saved across restarts."))
      .when(this.instructionsLoaded === true, el => el.child(Textarea.new(this.instructionsText).w_full().min_w(0).h(overlay?Math.max(150,height-160):150).text_size(14).bg(COLORS.you)))
      .child(h_flex().flex_wrap().gap(8)
        .child(button("save", this.instructionsSaving ? "Saving…" : "Save", cx => cx.spawn(async cx => this.saveInstructions(cx))))
        .when(overlay,el=>el.child(button("close", this.instructionsLoaded && this.instructionsText.value() !== (this.instructionsSaved ?? "") ? "Discard draft & reload" : "Reload saved", cx => { if (!this.instructionsSaving && !this.instructionsLoading) { this.instructionsOpen=false;cx.spawn(cx=>this.openInstructions(cx)); } })))
        .when(!overlay,el=>el.child(button("close", this.instructionsLoaded && this.instructionsText.value() !== (this.instructionsSaved ?? "") ? "Discard changes" : "Close", cx => { if (!this.instructionsSaving && !this.instructionsLoading) { this.instructionsOpen = false; cx.notify(); } }))))
      .when(Boolean(this.instructionsNotice), el => el.child(div().child(this.instructionsNotice)));
  },

  editWorktree(member, mode, cx) {
    if (this.worktreeEditor?.busy) return;
    const terminal = terminals().find(t => t.address === member.terminal);
    this.worktreeEditor = {mode, terminal:member.terminal, spawn:labelOf(terminal,"companion.spawn"), path:member.worktree, name:member.name || member.worktree.split("/").pop(), busy:false};
    this.worktreeText.set_value(mode === "delete" ? "" : this.worktreeEditor.name || "");
    this.worktreeTyped = this.worktreeText.value(); this.worktreeDashed = undefined;
    if (mode === "delete") cx.spawn(cx => this.inspectWorktree(cx));
    if (mode === "delete") this.worktreePanelFocus.get("worktree-cancel").focus();
    else this.worktreeText.focus();
    cx.notify();
  },

  async saveWorktreeName(cx) {
    const edit = this.worktreeEditor;
    if (!edit || edit.busy) return;
    edit.busy = true; edit.error = null; cx.notify();
    try {
      const result = await exec(`${appHome()}/helpers/companion-worktree-admin`, ["rename", edit.terminal, edit.spawn, this.worktreeText.value()]);
      if (result.code !== 0) throw new Error(result.stderr?.trim() || "Could not rename worktree");
      const saved = JSON.parse(result.stdout);
      setShared("companion.workspaces", (shared("companion.workspaces") || []).map(w => w.worktree === saved.path ? {...w,name:saved.name} : w));
      invalidateWorkspaces();
      if(this.worktreeEditor===edit)this.worktreeEditor = null;
    } catch (e) { edit.error = String(e?.message ?? e); }
    edit.busy = false; cx.notify();
  },

  async inspectWorktree(cx) {
    const edit = this.worktreeEditor;
    if (!edit || edit.busy) return;
    edit.busy = true; edit.error = null; edit.preview = null; edit.notice = "Inspecting worktree…"; this.worktreeText.set_value(""); cx.notify();
    try {
      const result = await exec(`${appHome()}/helpers/companion-worktree-admin`,["inspect",edit.terminal,edit.spawn]);
      if (result.code !== 0) throw new Error(result.stderr?.trim() || "Could not inspect worktree");
      edit.preview = JSON.parse(result.stdout); edit.notice = null;
    } catch (e) { edit.error = String(e?.message ?? e); edit.notice = null; }
    edit.busy = false; cx.notify();
  },

  async deleteWorktree(cx) {
    const edit = this.worktreeEditor, plan = edit?.preview;
    if (!plan || edit.busy) return;
    edit.busy = true; edit.error = null; edit.notice = "Starting removal…"; cx.notify();
    try {
      const result = await exec(`${appHome()}/helpers/companion-worktree-admin`,["delete",edit.terminal,edit.spawn,plan.token,plan.phrase]);
      if (result.code !== 0) throw new Error(result.stderr?.trim() || "Could not remove worktree");
      const {id} = JSON.parse(result.stdout); edit.job = id;
      for (let i = 0; i < 600; i++) {
        const poll = await exec(`${appHome()}/helpers/companion-worktree-admin`,["status",id]);
        if (poll.code !== 0) throw new Error(`Could not read removal status. Job ${id} continues independently.`);
        const job = JSON.parse(poll.stdout); edit.notice = job.message; cx.notify();
        if (job.state === "failed") throw new Error(job.message);
        if (job.state === "done") {
          setShared("companion.workspaces",(shared("companion.workspaces") || []).filter(w => w.worktree !== plan.path));
          invalidateWorkspaces(); edit.done = true;
          this.worktreeEditor = null;
          toast({title:`Deleted ${edit.name}`,body:job.message || "Worktree removed.",level:job.result?.warnings?.length ? "warning" : "success",timeout:4000});
          break;
        }
        await cx.sleep(1000);
      }
      if (!edit.done) throw new Error(`Removal is still running. Status is saved in worktree job ${id}.`);
    } catch (e) { edit.error = String(e?.message ?? e); edit.preview = null; edit.notice = null; }
    edit.busy = false; cx.notify();
  },

  worktreeRename(member, {prefix="party",scale=1} = {}) {
    const path=member.worktree,id=`${prefix}-rename-${path}`;
    const isOpen=()=>this.worktreeEditor?.inlineId===id;
    const changed=cx=>{this.battleDirty=true;cx.notify();if(this.battleScene)cx.notify(this.battleScene);};
    const close=cx=>{if(isOpen()){this.worktreeEditor=null;changed(cx);}};
    const open=cx=>{
      if(isOpen()||this.worktreeEditor?.busy)return;
      this.editWorktree(member,"rename",cx);
      this.worktreeEditor.inline=true;this.worktreeEditor.inlineId=id;changed(cx);
    };
    const save=cx=>{if(isOpen())cx.spawn(cx=>this.saveWorktreeName(cx));};
    return Popover.new(`${prefix}-rename-popover-${path}`).open(Boolean(isOpen()))
      .on_open_change((shown,cx)=>shown?open(cx):close(cx))
      .trigger(div().id(prefix==="party"?`worktree-rename-${path}`:id).flex_none().w(28*scale).h((prefix==="party"?22:26)*scale)
        .flex().items_center().justify_center().text_size(18*scale).text_color("#d9bd7a").cursor_pointer()
        .role("button").accessibility_label(`Rename ${member.name||path.split("/").pop()}`).tooltip("Rename workspace")
        .when(Boolean(this.worktreeActionFocus.get(`rename:${path}`)),el=>el.track_focus(this.worktreeActionFocus.get(`rename:${path}`)).tab_stop(true))
        .on_click((_e,cx)=>{cx.stop_propagation();open(cx);})
        .on_key_down((e,cx)=>{if(e.key==="enter"||e.key==="space"){cx.stop_propagation();open(cx);}}).child("✎"))
      .content(isOpen()?v_flex().id(`${prefix}-rename-editor-${path}`).w(280).p(6).gap(6).bg("#191f20").border(1).border_color("#63583d")
        .on_mouse_down("left",(_e,cx)=>cx.stop_propagation())
        .on_scroll_wheel((_e,cx)=>cx.stop_propagation())
        .on_key_down((e,cx)=>{
          if(e.key==="escape"){cx.stop_propagation();close(cx);}
          // Space would bubble to the header's toggle and fold the group away; it becomes a dash at the caret instead.
          else if(e.key==="space"){cx.stop_propagation();this.worktreeText.replace("-");this.worktreeDashed=this.worktreeText.value();cx.notify();}
        })
        // One row: the name field and a save button beside it (Enter in the field saves too).
        .child(h_flex().w_full().items_center().gap(6)
          .child(Textarea.new(this.worktreeText).w(228).h(32))
          .child(div().id(`${prefix}-rename-save-${path}`).flex_none().w(32).h(32).flex().items_center().justify_center()
            .border(1).border_color("#63583d").text_color("#d9bd7a").text_size(18)
            .cursor_pointer().role("button").accessibility_label("Save workspace name").tooltip(this.worktreeEditor.busy?"Saving…":"Save name")
            .track_focus(this.worktreePanelFocus.get("worktree-save")).tab_stop(true)
            .on_click((_e,cx)=>{cx.stop_propagation();save(cx);})
            .on_key_down((e,cx)=>{if(e.key==="enter"||e.key==="space"){cx.stop_propagation();save(cx);}})
            .child(this.worktreeEditor.busy?"…":"✓")))
        .when(Boolean(this.worktreeEditor?.error),el=>el.child(div().text_size(12).text_color("#ff8b83").child(this.worktreeEditor.error))):div());
  },

  worktreePanel() {
    const edit = this.worktreeEditor;
    if (!edit || edit.inline) return div();
    const button = (id,label,fn) => div().id(id).px(8).py(4).border(1).border_color(COLORS.dark).role("button").accessibility_label(label)
      .track_focus(this.worktreePanelFocus.get(id)).tab_stop(true)
      .on_key_down((e,cx) => { if (e.key === "enter" || e.key === "space") { cx.stop_propagation(); if (!edit.busy) fn(cx); } })
      .on_click((_e,cx) => { cx.stop_propagation(); if (!edit.busy) fn(cx); }).child(label);
    if (edit.mode === "delete") {
      const plan = edit.preview;
      const ready = plan && !edit.busy;
      return v_flex().id("worktree-delete-review").w_full().min_w(0).flex_none().max_h(Math.max(150,Math.min(360,(this.paneH || 600) * 0.5))).overflow_y_scrollbar()
        .gap(6).p(8).bg(COLORS.fill).text_size(13).text_color(COLORS.light)
        .child(div().text_color("#ff8b83").child(`Delete ${edit.name}?`))
        .child(div().child(edit.path))
        .when(Boolean(plan),el => el
          .child(div().child(`Permanently delete this folder, including untracked and ignored files, and ${plan.branch ? `branch ${plan.branch} (including unmerged commits)` : "its detached checkout"}.`))
          .child(div().child(`${plan.changes} changed/untracked entries. Stop ${plan.terminals.length} terminals: ${plan.terminals.map(t => `${CHARACTERS[t.name]?.name || t.name} (${t.terminal})`).join(", ")}. Their companion chat history will also be removed.`))
          .child(div().child("Are you sure? This cannot be undone.")))
        .child(h_flex().flex_wrap().gap(8)
          .when(Boolean(plan),el => el.child(button("worktree-delete-confirm",edit.busy ? "Removing…" : "Yes, delete",cx => { if (ready) cx.spawn(cx => this.deleteWorktree(cx)); }).text_color(ready ? "#ff8b83" : COLORS.dim)))
          .when(!edit.done && !edit.busy,el => el.child(button("worktree-review-refresh","Review again",cx => cx.spawn(cx => this.inspectWorktree(cx)))))
          .child(button("worktree-cancel",edit.done ? "Close" : "Cancel",cx => { this.worktreeEditor = null; cx.notify(); })))
        .when(Boolean(edit.notice),el => el.child(div().child(edit.notice)))
        .when(Boolean(edit.error),el => el.child(div().text_color("#ff8b83").child(edit.error)));
    }
    return v_flex().id("worktree-editor").w_full().min_w(0).flex_none().gap(6).p(8).text_size(13).text_color(COLORS.light).bg(COLORS.fill)
      .child(div().child(`Rename ${edit.name}`))
      .child(div().text_color(COLORS.dim).child(edit.path))
      .child(div().child("Display name only. Leave blank to use the folder name."))
      .child(Textarea.new(this.worktreeText).w_full().min_w(0).h(36))
      .child(h_flex().gap(8).child(button("worktree-save",edit.busy ? "Saving…" : "Save",cx => cx.spawn(cx => this.saveWorktreeName(cx))))
        .child(button("worktree-cancel","Cancel",cx => { this.worktreeEditor = null; cx.notify(); })))
      .when(Boolean(edit.error),el => el.child(div().text_color("#ff8b83").child(edit.error)));
  },

  partyHud(cx, {expanded=false} = {}) {
    const terminalRows = terminals();
    const members = this.partyMembers(terminalRows);
    if (!members.length) return null;
    const hidden = !expanded && shared("companion.party.hidden") === true;
    const summary = group => `${group.filter(m => m.state === "working").length} working${group.some(m => m.state === "blocked") ? ` · ${group.filter(m => m.state === "blocked").length} need you` : ""}`;
    const collapsed = key => shared(`companion.collapsed:${key}`) === true;
    const compactHeaders = (this.listW || 800) < 560;
    const headerHeight = compactHeaders ? 50 : 26;
    const groupToggle = (key, name, group) => {
      const shut = collapsed(key);
      const focus = this.partyGroupFocus.get(key);
      const label = `${shut ? "▸" : "▾"} ${name}`;
      const toggle = (_e, cx) => { cx.stop_propagation(); setShared(`companion.collapsed:${key}`, !collapsed(key)); cx.notify(); };
      return h_flex().id(`party-toggle-${key}`).flex_1().min_w(0).overflow_hidden().h(22).gap(6).items_center().text_size(11).text_color(COLORS.light)
        .role("button").accessibility_label(`${shut ? "Expand" : "Collapse"} ${name} · ${summary(group)}`)
        .tooltip(`${key.slice(key.indexOf(":") + 1)} · ${group.length} companions · ${summary(group)}`)
        .when(Boolean(focus), el => el.track_focus(focus).tab_stop(true))
        .on_click(toggle).on_key_down((e, cx) => { if (e.key === "enter" || e.key === "space") toggle(e, cx); })
        .child(div().flex_1().min_w(0).whitespace_nowrap().overflow_hidden().child(label))
        .child(div().flex_none().whitespace_nowrap().text_size(10).text_color(COLORS.dim).child(summary(group)));
    };
    const groupHeader = (key, name, group, actions) => {
      const heading = groupToggle(key,name,group);
      const controls = actions.flex_none().h(22).gap(8).items_center();
      return compactHeaders
        ? v_flex().id(`party-header-${key}`).w_full().min_w(0).h(headerHeight).gap(6)
          .child(h_flex().w_full().min_w(0).h(22).child(heading))
          .child(h_flex().w_full().h(22).justify_end().child(controls))
        : h_flex().id(`party-header-${key}`).w_full().min_w(0).h(headerHeight).gap(12).items_center().child(heading).child(controls);
    };
    const toggleParty = () => setShared("companion.party.hidden", !hidden);
    const toggle = div().id("party-toggle").flex_none().px(6).py(4).text_size(12).text_color(COLORS.dim)
      .role("button").track_focus(this.partyToggleFocus).tab_stop(true).accessibility_label(hidden ? "Show party" : "Hide party")
      .on_key_down((e, cx) => { if (e.key === "enter" || e.key === "space") { cx.stop_propagation(); toggleParty(); } })
      .child(hidden ? `Party · ${members.length} · ${summary(members)} ▸` : "Party ▾")
      .on_click((_e, cx) => { cx.stop_propagation(); toggleParty(); cx.notify(); });
    const openInstructions = cx => cx.spawn(async cx => this.openInstructions(cx));
    const header = h_flex().w_full().min_w(0).flex_none().flex_wrap().gap(8).items_center().child(toggle)
      .child(div().id("shared-instructions-open").px(6).py(4).text_size(12).text_color(COLORS.light)
        .role("button").accessibility_label("Edit shared instructions").track_focus(this.instructionsFocus.open).tab_stop(true)
        .on_click((_e, cx) => { cx.stop_propagation(); openInstructions(cx); })
        .on_key_down((e, cx) => { if (e.key === "enter" || e.key === "space") { cx.stop_propagation(); openInstructions(cx); } })
        .child("Shared instructions"));
    const dismissNotice = shared("companion.dismiss.notice");
    const notice = dismissNotice ? div().text_size(11).text_color(COLORS.light).child(dismissNotice)
      .on_click((_e,cx) => { setShared("companion.dismiss.notice",""); cx.notify(); }) : null;
    if (hidden) return v_flex().id("party-hud").w_full().flex_none().child(header).when(Boolean(notice),el => el.child(notice));
    const snapshot = shared("companion.children");
    const fresh = dataFresh(`${appHome()}:children`,snapshot);
    const childRows = fresh ? snapshot.rows : [];
    const showChildren = childRows.some(r => r.children?.length);
    const groups = new Map();
    for (const member of members) {
      if (!groups.has(member.worktree)) groups.set(member.worktree, []);
      groups.get(member.worktree).push(member);
    }
    // Reserve room for the vertical scrollbar, including in narrow split panes.
    const groupWidth = Math.max(1, (this.listW || 800) - 12);
    const cardWidth = Math.min(174, Math.max(1, groupWidth - 10));
    const columns = Math.max(1, Math.floor((groupWidth - 10 + 4) / (cardWidth + 4)));
    const cardHeight = (showChildren ? 68 : 48) + 30 + 22;
    const card = member => {
      const ch = CHARACTERS[member.character];
      const state = member.state;
      const label = member.news ? "New reply" : ({ working: "Working", blocked: "Needs you", done: "Done", idle: "Ready" })[state] ?? "Status unknown";
      const face = ["working", "blocked", "done", "idle"].includes(state) ? state : "idle";
      const detail = (member.reason || label).replace(/\s+/g, " ");
      const childRow = childRows.find(r => r.terminal === member.terminal && r.spawn === labelOf(terminalRows.find(t => t.address === member.terminal), "companion.spawn"));
      const children = childRow?.children ?? [];
      const running = children.filter(c => c.state === "running").length;
      const done = children.filter(c => c.state === "done").length;
      const other = children.length - running - done;
      const childSummary = children.length ? `${running} running · ${done} done${other ? ` · ${other} other` : ""}` : childRow?.available ? "No subagents" : "Subagents unavailable";
      const childDetails = children.length ? children.map(c => `${c.name}: ${c.state}`).join("; ") : childSummary;
      const full = `${ch.name} · ${label}${member.reason ? ` · ${member.reason}` : ""} · ${member.terminal}${member.cwd ? ` · ${member.cwd}` : ""} · ${childDetails}`;
      const focus = this.partyFocus.get(member.terminal);
      const jump = cx => this.battlefieldMode ? openBattleChat(this,member,cx,this.constructor) : run("agent.focus", { terminal: member.terminal });
      const dismissState = shared(`companion.dismiss:${member.terminal}:${member.spawn}`) || {};
      const dismissFocus = this.dismissFocus.get(member.terminal);
      const dismiss = (_e,cx) => { cx.stop_propagation(); cx.spawn(cx => this.dismissCompanion(member,cx)); };
      return v_flex().id(`party-${member.terminal}`).flex_none().w(cardWidth).h(cardHeight).px(5)
        .border(1).border_color(state === "blocked" || member.news || member.current ? ch.plate : COLORS.dark).bg(member.current ? COLORS.you : COLORS.fill)
        .role("button").accessibility_label(full).tooltip(full).when(Boolean(focus), el => el.track_focus(focus).tab_stop(true))
        .on_key_down((e, cx) => { if (e.key === "enter" || e.key === "space") { cx.stop_propagation(); jump(cx); } })
        .on_click((_e, cx) => { cx.stop_propagation(); jump(cx); })
        .child(h_flex().w_full().h(46).flex_none().gap(6).items_center().child(div().id(`party-portrait-${member.terminal}`).relative().flex_none().w(36).h(36).cursor_pointer()
          .on_click((_e,cx)=>{cx.stop_propagation();jump(cx);})
          .child(portraitElement(`party-face-${member.terminal}`, member.character, face, true, true)))
        .child(v_flex().min_w(0).flex_1().gap(2)
          .child(div().text_size(12).text_color(ch.plate).child(`${state === "blocked" ? "! " : ""}${ch.name}${member.current ? " · here" : ""}`))
          .child(div().text_size(11).text_color(COLORS.light).whitespace_nowrap().overflow_hidden().child(detail.length > 25 ? `${detail.slice(0, 24)}…` : detail))))
        .child(resourceMeters(childRow?.vitals, true, `party-vitals-${member.terminal}`))
        .when(showChildren, el => el.child(div().text_size(10).text_color(running ? ch.plate : COLORS.dim).whitespace_nowrap().overflow_hidden().child(children.length ? childSummary : "")))
        .child(h_flex().w_full().h(22).justify_end().items_center()
          .when(!member.terminal.includes("/"),el => el.child(div().id(`party-dismiss-${member.terminal}`).flex_none().px(6).text_size(11).text_color(COLORS.dim)
            .role("button").accessibility_label(`Dismiss ${ch.name}`).tooltip("Stop this companion and close its panels. Keep the worktree and archive its chat.")
            .when(Boolean(dismissFocus),el => el.track_focus(dismissFocus).tab_stop(true))
            .on_click(dismiss).on_key_down((e,cx) => { if (e.key === "enter" || e.key === "space") dismiss(e,cx); })
            .child(dismissState.busy ? "Dismissing…" : "Dismiss"))));
    };
    const worktreeView = (path, group) => {
      const name = group[0].name || path.split("/").filter(Boolean).pop() || path;
      const branch = group[0].branch;
      const heading = branch ? `${name} · ${branch}` : name;
      const source = group.find(m => m.current) || group[0];
      const agent = labelOf(terminalRows.find(t => t.address === source.terminal), "companion.agent");
      const canAdd = !source.terminal.includes("/") && ["claude", "codex"].includes(agent);
      const addState = shared(`companion.add:${path}`) || {};
      const focus = this.partyAddFocus.get(path);
      const add = (e, cx) => { cx.stop_propagation(); if (canAdd && !addState.busy) cx.spawn(cx => this.addCompanion(path, source.terminal, cx)); };
      const addButton = div().id(`party-add-${path}`).flex_none().w(26).h(20).text_size(14).text_color(canAdd ? COLORS.light : COLORS.dim)
        .role("button").accessibility_label(`Add random companion to ${name}`)
        .tooltip(canAdd ? `Add random companion · ${agent}` : "Adding companions requires a local Claude or Codex session")
        .when(Boolean(focus), el => el.track_focus(focus).tab_stop(true))
        .child(addState.busy ? "…" : "+").on_click(add)
        .on_key_down((e, cx) => { if (e.key === "enter" || e.key === "space") add(e, cx); });
      return v_flex().id(`party-worktree-${path}`).flex_none().w(groupWidth).min_w(0).gap(3).px(4)
        .border(1).border_color(COLORS.dark)
        .child(groupHeader(`worktree:${path}`, heading, group, h_flex()
          .child(addButton)
          .when(canAdd, el => el.child(this.worktreeRename(source)))
          .when(canAdd, el => el.child(div().id(`worktree-nuke-${path}`).flex_none().w(28).h(22).items_center().justify_center().flex().text_size(18).text_color(path === source.project ? COLORS.dim : "#ff8b83")
            .when(Boolean(this.worktreeActionFocus.get(`nuke:${path}`)),el => el.track_focus(this.worktreeActionFocus.get(`nuke:${path}`)).tab_stop(true))
            .on_key_down((e,cx) => { if (e.key === "enter" || e.key === "space") { cx.stop_propagation(); this.editWorktree(source,"delete",cx); } })
            .role("button").accessibility_label(`Delete worktree ${name}`).tooltip(path === source.project ? "The main checkout is protected" : "Review removal of this worktree, branch and companions")
            .on_click((_e,cx) => { cx.stop_propagation(); this.editWorktree(source,"delete",cx); }).child("☢")))))
        .when(Boolean(addState.message), el => el.child(div().w_full().text_size(10).text_color(COLORS.light).child(addState.message)))
        .when(!collapsed(`worktree:${path}`), el => el.child(h_flex().w_full().min_w(0).flex_wrap().gap(4).children(group.map(card))));
    };
    const projects = new Map();
    for (const member of members) {
      if (!projects.has(member.project)) projects.set(member.project, []);
      projects.get(member.project).push(member);
    }
    let contentHeight = 0;
    const grouped = [...projects].map(([project, group]) => {
      const worktrees = [...new Set(group.map(m => m.worktree))];
      const shut = collapsed(`project:${project}`);
      const eligible = group.filter(m => !m.terminal.includes("/") && ["claude","codex"].includes(labelOf(terminalRows.find(t => t.address === m.terminal),"companion.agent")));
      const source = eligible.find(m => m.current) || eligible[0];
      const backend = source && labelOf(terminalRows.find(t => t.address === source.terminal),"companion.agent");
      const addState = shared(`companion.project-add:${project}`) || {};
      const focus = this.projectAddFocus.get(project);
      const add = (_e,cx) => { cx.stop_propagation(); if (source) cx.spawn(cx => this.addProjectWorktree(project,source,cx)); };
      const addButton = div().id(`project-add-${project}`).flex_none().w(26).h(22).text_size(15).text_color(source ? COLORS.light : COLORS.dim)
        .role("button").accessibility_label(`New worktree in ${project.split("/").pop()}`)
        .tooltip(source ? `New worktree + random companion · ${backend} · from the main checkout HEAD` : "Requires a local Claude or Codex companion")
        .when(Boolean(focus),el => el.track_focus(focus).tab_stop(true))
        .on_click(add).on_key_down((e,cx) => { if (e.key === "enter" || e.key === "space") add(e,cx); }).child(addState.busy ? "…" : "+");
      contentHeight += headerHeight + 4 + (addState.message ? 36 : 0);
      if (!shut) for (const path of worktrees) {
        const rows = Math.ceil(groups.get(path).length / columns);
        contentHeight += headerHeight + 11 + (collapsed(`worktree:${path}`) ? 0 : rows * cardHeight + (rows - 1) * 4);
      }
      return v_flex().id(`party-project-${project}`).flex_none().w(groupWidth).min_w(0).gap(4)
        .child(groupHeader(`project:${project}`, project.split("/").filter(Boolean).pop() || project, group, h_flex().child(addButton)).bg(COLORS.you).px(4))
        .when(Boolean(addState.message),el => el.child(div().text_size(11).text_color(COLORS.light).child(addState.message)))
        .when(!shut, el => el.children(worktrees.map(path => worktreeView(path, groups.get(path)))));
    });
    if(expanded)return v_flex().id("party-hud").w_full().min_w(0).flex_none().gap(6).when(Boolean(notice),el=>el.child(notice)).children(grouped);
    const viewportHeight = Math.min(contentHeight, Math.max(36, Math.min(180, (this.paneH || 600) * 0.25) - (shared("companion.quest-board")?.preferences?.board ? 0 : boardBudget(this))));
    // Herdr retains ordinary scroll offsets per pane. A shared pixel offset keeps
    // the same HUD position when agent.focus switches to another companion pane.
    const layoutKey = JSON.stringify([groupWidth,showChildren,[...projects.keys()],members.map(m => [m.terminal,m.worktree]),[...projects.keys()].map(p => collapsed(`project:${p}`)),[...groups.keys()].map(p => collapsed(`worktree:${p}`))]);
    const measured = this.partyMeasure?.key === layoutKey ? this.partyMeasure.height : contentHeight;
    const maxScroll = Math.max(0, measured - viewportHeight);
    const offset = Math.min(maxScroll, Math.max(0, shared("companion.party.scroll") || 0));
    const move = (value,cx) => {
      const next = Math.min(maxScroll,Math.max(0,value));
      if (next !== shared("companion.party.scroll")) setShared("companion.party.scroll",next);
      cx.notify();
    };
    const thumbHeight = Math.min(viewportHeight,Math.max(18,viewportHeight * viewportHeight / Math.max(1,measured)));
    const trackTravel = viewportHeight - thumbHeight;
    const thumbTop = maxScroll ? offset / maxScroll * trackTravel : 0;
    const track = div().id("party-scrollbar").absolute().right(0).top(0).w(10).h(viewportHeight).bg(COLORS.fill)
      .role("scroll_bar").accessibility_label("Scroll party").track_focus(this.partyScrollFocus).tab_stop(true)
      .on_key_down((e,cx) => {
        const delta = {up:-32,down:32,pageup:-viewportHeight,pagedown:viewportHeight,home:-maxScroll,end:maxScroll}[e.key];
        if (delta !== undefined) {cx.stop_propagation();move(offset+delta,cx);}
      })
      .on_mouse_down("left",(e,cx) => {
        cx.stop_propagation();
        const y = (e.local_position?.y || 0) / this.zoom();
        this.partyDrag = {grab:y >= thumbTop && y <= thumbTop+thumbHeight ? y-thumbTop : thumbHeight/2};
        move((y-this.partyDrag.grab)/Math.max(1,trackTravel)*maxScroll,cx);
      })
      .on_mouse_move((e,cx) => {
        if (!this.partyDrag) return;
        cx.stop_propagation();move((e.local_position.y/this.zoom()-this.partyDrag.grab)/Math.max(1,trackTravel)*maxScroll,cx);
      })
      .on_mouse_up("left",(_e,cx) => {this.partyDrag=null;cx.stop_propagation();})
      .on_mouse_down_out(() => {this.partyDrag=null;})
      .on_hover((hovered) => {if(!hovered)this.partyDrag=null;})
      .child(div().absolute().top(thumbTop).left(2).w(6).h(thumbHeight).bg(COLORS.dim));
    const viewport = div().id("party-members").relative().w_full().min_w(0).flex_none().h(viewportHeight).overflow_hidden()
      .on_scroll_wheel((e,cx) => {cx.stop_propagation();move(offset-(e.delta?.y || 0)/this.zoom(),cx);})
      .child(v_flex().id("party-content").absolute().top(offset ? -offset : 0).left(0).w(groupWidth).flex_none().gap(6)
        .on_size_change((size,cx) => {
          const height=size.height/this.zoom();
          if(this.partyMeasure?.key!==layoutKey || Math.abs(this.partyMeasure.height-height)>1){this.partyMeasure={key:layoutKey,height};cx.notify();}
        }).children(grouped))
      .when(maxScroll>0,el => el.child(track));
    return v_flex().id("party-hud").w_full().min_w(0).flex_none().gap(3)
      .child(header).when(Boolean(notice),el => el.child(notice)).child(viewport);
  },
};
