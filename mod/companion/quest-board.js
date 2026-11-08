import { div, image } from "gpui-kit";
import { h_flex, v_flex } from "gpui-base";
import { appHome, exec, shared, setShared, openOverlay, closeOverlay, props, notify as toast } from "herdr";
import { CHARACTERS } from "./sprites.js";
import { portraitElement } from "./box.js";
import { pollData, publishChanged } from "./live-data.js";

const key = "companion.quest-board";
const snapshot = () => shared(key) || { quests: [], preferences: {} };
const helper = () => `${appHome()}/helpers/companion-quest`;
export function initBoard(owner, cx) {
  owner.questCharacter = "random"; owner.questPickerOpen = false;
  owner.questPage = 0; owner.questDonePage = 0;
  owner.questFocus = new Map(["board", "completed", "help", "previous", "next", "done-previous", "done-next", "close", "character", ...questStates.map(([state])=>`state-${state}`)].map(k => [k, cx.focus_handle()]));
}
function prepareFocus(owner, cx) {
  let changed=false;
  if (props()?.questId) for (const id of ["random",...Object.keys(CHARACTERS)]) {
    const key = `character:${id}`;
    if (!owner.questFocus.has(key)) { owner.questFocus.set(key,cx.focus_handle()); changed=true; }
  }
  for (const q of snapshot().quests) for (const action of ["open", "jump", "accept", "dismiss"]) {
    const id = `${q.id}:${action}`;
    if (!owner.questFocus.has(id)) { owner.questFocus.set(id, cx.focus_handle()); changed=true; }
  }
  return changed;
}
export async function refreshBoard(owner, cx, force = false) {
  if(owner.closing)return;
  const result=await pollData(`${appHome()}:quests`,5000,async()=>{
      const r = await exec(helper(), ["list"]);
      if (r.code !== 0) throw new Error(r.stderr || "Could not load quest board.");
      const data = JSON.parse(r.stdout);
      return Array.isArray(data.quests)?data:null;
  },{force});
  if(result.value)publishChanged(key,result.value);
  if(result.error)publishChanged(`${key}.error`,String(result.error.message||result.error));
  else if(shared(`${key}.error`))publishChanged(`${key}.error`,"");
  if(owner.closing)return;
  if(prepareFocus(owner,cx))cx.notify();
}
async function action(owner, id, args, cx) {
  if (shared(`${key}.busy:${id}`)) return false;
  setShared(`${key}.busy:${id}`, true); setShared(`${key}.error:${id}`, ""); cx.notify();
  try {
    const r = await exec(helper(), args);
    if (r.code !== 0) throw new Error(r.stderr || "Quest action failed.");
    await refreshBoard(owner, cx, true);
    return true;
  } catch (e) { setShared(`${key}.error:${id}`, String(e.message || e)); return false; }
  finally { setShared(`${key}.busy:${id}`, false); cx.notify(); }
}
/** Fixed sprites keep pixel art cheap to render and independent of emoji fonts. */
export function questEstimates(q, detail = false) {
  const metric = kind => {
    const value = Number.isInteger(q[kind]) && q[kind] >= 1 && q[kind] <= 5 ? q[kind] : "unknown";
    const label = kind === "impact" ? "Impact" : "Effort";
    const description = `${label}: ${value === "unknown" ? "unknown" : `${value} of 5`}`;
    return h_flex().id(`quest-${detail ? "detail" : "card"}-${kind}-${q.id}`).flex_none().gap(5).items_center()
      .tooltip(`${description}. ${kind === "impact" ? "Expected benefit" : "Work required"}.`).accessibility_label(description)
      .child(image(`mods/companion/icons/quest-${kind}-${value}.png`).w(detail ? 48 : 32).h(detail ? 60 : 40))
      .child(v_flex().gap(2).child(div().text_size(detail ? 14 : 11).text_color("#c6c6da").child(label))
        .child(div().text_size(detail ? 16 : 12).text_color(value === "unknown" ? "#9999a8" : kind === "impact" ? "#f0bc54" : "#f0dcd5").child(value === "unknown" ? "Unknown" : `${value}/5`)));
  };
  return h_flex().id(`quest-estimates-${detail ? "detail" : "card"}-${q.id}`).w_full().min_w(0).flex_none().flex_wrap().gap(detail ? 24 : 10).child(metric("impact")).child(metric("effort"));
}
/** A real fixed-height viewport: its rows must not shrink to fit the panel. */
export function boardBudget(owner) { return Math.floor(Math.max(90, Math.min(210, (owner.paneH || 600) * 0.28))); }
const stateLabel = q => q.state === "active" && q.needsYou ? "Needs you" : ({open:"Open",starting:"Starting…",active:"Working",failed:"Failed",completed:"Completed"}[q.state] || q.state);
const name = id => CHARACTERS[id]?.name || id;
const projectName = q => q.project.split("/").filter(Boolean).pop();
function button(owner, id, label, fn, tooltip = label, large = false) {
  const handle = owner.questFocus.get(id);
  const click = (_e, cx) => { cx.stop_propagation(); fn(cx); };
  return div().id(`quest-button-${id}`).flex_none().px(large ? 14 : 7).py(large ? 10 : 5).text_size(large ? 15 : 12).text_color("#dedeee")
    .border(1).border_color("#45455e").bg("#242436").hover(s => s.bg("#34344c"))
    .role("button").accessibility_label(tooltip).tooltip(tooltip)
    .when(Boolean(handle), el => el.track_focus(handle).tab_stop(true))
    .on_click(click).on_key_down((e, cx) => { if (e.key === "enter" || e.key === "space") click(e, cx); }).child(label);
}
function openQuest(q) { openOverlay({mod:"companion",kind:"dialog",width:760,height:650,props:{questId:q.id}}); }
const questStates = [["open","Open"],["starting","Starting"],["active","Working"],["failed","Failed"],["completed","Completed"]];
// Fixed-width preview lines keep the truncation marker visible, even when a
// description contains newlines or a single very long token. Full text is in details.
export function questPreview(value, columns=26, maxLines=5) {
  let rest=Array.from(String(value || "").replace(/\s+/g," ").trim());
  const lines=[];
  while(rest.length && lines.length<maxLines) {
    if(rest.length<=columns){lines.push(rest.join(""));break;}
    const last=lines.length===maxLines-1,limit=columns-(last?3:0);
    let end=rest.slice(0,limit+1).lastIndexOf(" ");
    if(end<limit/2)end=limit;
    lines.push(rest.slice(0,end).join("").trimEnd()+(last?"...":""));
    rest=rest.slice(end);while(rest[0]===" ")rest.shift();
  }
  return lines;
}
export function boardView(owner, cx, {expanded=false} = {}) {
  const data=snapshot(),quests=data.quests || [],prefs=data.preferences || {};
  const root=v_flex().id("quest-board").w_full().min_w(0).flex_none().gap(12).font_family("Helvetica Neue").text_size(12).text_color("#c6c6da");
  const overview=h_flex().id("quest-status-counts").w_full().flex_wrap().gap(12);
  for(const [state,label] of questStates)overview.child(div().flex_none().child(`${label} · ${quests.filter(q=>q.state===state).length}`));
  root.child(overview);
  const error=shared(`${key}.error`);
  if(error)root.child(div().text_color("#ff8b83").child(error));
  if(!quests.some(q=>q.state!=="completed"))root.child(div().id("quest-board-empty").child("No open quests"));
  const content=v_flex().w_full().min_w(0).flex_none().gap(12);
  if(data.warning)content.child(div().text_color("#f0bc75").child(data.warning));
  const cardWidth=220,cardHeight=308,columns=Math.max(1,Math.floor(((owner.listW||800)-14+10)/(cardWidth+10)));
  const card=q=>{
    const handle=owner.questFocus.get(`${q.id}:open`),character=q.attempt?.character||q.author,plate=CHARACTERS[character]?.plate||"#c6c6da";
    const click=(_e,cx)=>{cx.stop_propagation();openQuest(q);};
    return v_flex().id(`quest-item-${q.id}`).w(cardWidth).h(cardHeight).flex_none().p(10).gap(6).overflow_hidden().rounded(10)
      .bg("#202030").border(1).border_color(plate).hover(s=>s.bg("#2b2b40")).role("button").accessibility_label(`${q.title} · ${stateLabel(q)} · Open quest details`)
      .when(Boolean(handle),el=>el.track_focus(handle).tab_stop(true)).on_click(click)
      .on_key_down((e,cx)=>{if(e.key==="enter"||e.key==="space")click(e,cx);})
      .child(h_flex().w_full().h(36).flex_none().gap(8).items_center()
        .when(Boolean(CHARACTERS[character]),el=>el.child(div().w(34).h(34).flex_none().child(portraitElement(`quest-face-${q.id}`,character,q.state==="active"?"working":"idle",true,true))))
        .child(v_flex().min_w(0).flex_1().child(div().text_color(plate).truncate().child(stateLabel(q))).child(div().text_size(11).truncate().tooltip(q.project).child(projectName(q)))))
      .child(v_flex().h(36).flex_none().tooltip(q.title).text_size(13).text_color("#f2f2ff").children(questPreview(q.title,24,2).map(line=>div().truncate().child(line))))
      .child(v_flex().id(`quest-preview-${q.id}`).h(90).flex_none().font_family("Menlo").text_size(12).tooltip(q.summary).children(questPreview(q.summary).map(line=>div().h(18).flex_none().truncate().child(line))))
      .child(questEstimates(q))
      .child(div().flex_1())
      .child(div().text_size(11).flex_none().truncate().tooltip(`Posted by ${name(q.author)}`).child(`Posted by ${name(q.author)}`))
      .child(div().text_size(11).flex_none().truncate().child(q.attempt?`Assigned to ${name(q.attempt.character)}`:"Unassigned · Click to review"));
  };
  for(const [state,label] of questStates) {
    const pref=`state-${state}`,collapsed=prefs[pref]===true;
    const items=quests.filter(q=>q.state===state).sort((a,b)=>a.project.localeCompare(b.project)||(a.ts||0)-(b.ts||0)||a.id.localeCompare(b.id));
    const section=v_flex().id(`quest-section-${state}`).w_full().min_w(0).flex_none().gap(10)
      .child(button(owner,pref,`${collapsed?"▸":"▾"} ${label} · ${items.length}`,cx=>cx.spawn(cx=>action(owner,pref,["preference",pref,String(!collapsed)],cx)),`${collapsed?"Expand":"Collapse"} ${label} quests`));
    if(!collapsed) {
      if(!items.length)section.child(div().text_color("#88889a").child("No quests"));
      const groups=new Map();for(const q of items){if(!groups.has(q.project))groups.set(q.project,[]);groups.get(q.project).push(q);}
      for(const [project,group] of groups) {
        section.child(div().flex_none().tooltip(project).child(projectName(group[0])));
        for(let i=0;i<group.length;i+=columns)section.child(h_flex().id(`quest-row-${group[i].id}`).h(cardHeight).flex_none().gap(10).children(group.slice(i,i+columns).map(card)));
      }
    }
    content.child(section);
  }
  root.child(div().id("quest-board-items").w_full().min_w(0).flex_none().when(!expanded,el=>el.h(boardBudget(owner)).overflow_y_scrollbar()).child(content));
  return root;
}

/** Separate Herdr dialog, independent of the originating pane's width or lifetime. */
export function questDetail(owner, cx) {
  const q = snapshot().quests.find(q => q.id === props()?.questId);
  const close = () => closeOverlay(props().overlay);
  const root = v_flex().id("quest-detail").size_full().min_w(0).min_h(0).p(20).gap(16).bg("#181824").font_family("Helvetica Neue").text_color("#e0e0ee").text_size(15);
  root.child(h_flex().w_full().min_w(0).gap(12).items_center()
    .child(div().min_w(0).flex_1().text_size(22).child(q?.title || "Quest unavailable"))
    .child(button(owner,"close","Close",close,"Close quest details",true)));
  if (!q) return root.child(div().child("This quest was dismissed or is no longer available."));
  const a=q.attempt, character=a?.character || q.author, busy=shared(`${key}.busy:${q.id}`);
  const body=v_flex().id("quest-detail-body").w_full().min_w(0).min_h(0).flex_1().overflow_y_scrollbar().gap(16);
  const content=v_flex().w_full().min_w(0).flex_none().gap(16);
  content.child(h_flex().w_full().gap(12).items_center()
    .when(Boolean(CHARACTERS[character]),el => el.child(div().w(64).h(64).flex_none().child(portraitElement("quest-detail-face",character,q.state === "active" ? "working" : "idle",true,true))))
    .child(v_flex().min_w(0).gap(6).child(div().text_size(18).text_color(CHARACTERS[character]?.plate || "#ffffff").child(stateLabel(q)))
      .child(div().child(`Posted by ${name(q.author)}`)).when(Boolean(a),el => el.child(div().child(`Assigned to ${name(a.character)}`)))));
  content.child(questEstimates(q,true));
  content.child(div().child(`Project: ${q.project}`)).child(div().text_size(17).child(q.summary));
  if(q.details) content.child(div().child(q.details));
  if(q.reason) content.child(v_flex().gap(6).child(div().text_color(q.state === "failed" ? "#ff8b83" : "#ade076").child(q.state === "completed" ? "Outcome" : "Status details")).child(div().child(q.reason)));
  if(a?.worktree) content.child(div().text_size(13).child(`Worktree: ${a.worktree}`));
  if(q.state === "open" || q.state === "failed") {
    const selected = owner.questCharacter || "random";
    const label = selected === "random" ? "Random" : name(selected);
    const picker = v_flex().id("quest-character-selector").w_full().min_w(0).flex_none().gap(8)
      .child(div().child("Assign to"))
      .child(h_flex().child(button(owner,"character",`${label} ${owner.questPickerOpen ? "▴" : "▾"}`,cx => {if(!busy){owner.questPickerOpen=!owner.questPickerOpen;cx.notify();}},"Choose quest companion",true)));
    if(owner.questPickerOpen) picker.child(h_flex().w_full().min_w(0).flex_wrap().gap(8).children(["random",...Object.keys(CHARACTERS)].map(id =>
      button(owner,`character:${id}`,`${selected === id ? "✓ " : ""}${id === "random" ? "Random" : name(id)}`,cx => {
        if(busy)return;
        owner.questCharacter=id;owner.questPickerOpen=false;owner.questFocus.get("character").focus();cx.notify();
      },id === "random" ? "Assign a random companion" : `Assign ${name(id)}`,true)
        .border_color(selected === id ? "#c6a0ff" : "#45455e")
        .text_color(id === "random" ? "#dedeee" : CHARACTERS[id].plate))));
    content.child(picker);
  }
  body.child(content);root.child(body);
  const error=shared(`${key}.error:${q.id}`);if(error)root.child(div().text_color("#ff8b83").child(error));
  const controls=h_flex().w_full().flex_none().flex_wrap().gap(10);
  if(busy)controls.child(div().child("Working…"));
  else {
    if(q.state === "open" || q.state === "failed") controls.child(button(owner,`${q.id}:accept`,q.state === "failed" ? "Restart quest" : "Accept quest",cx => cx.spawn(async cx => {
      if (await action(owner,q.id,["accept",q.id,String(q.revision),owner.questCharacter || "random"],cx)) {
        toast({title:q.state === "failed" ? "Quest restarted" : "Quest accepted",body:`${q.title} · Starting a companion in a new worktree.`,level:"success",timeout:4000});
        close();
      }
    }),"Launch in a new worktree with the selected companion",true));
    if(q.canJump) controls.child(button(owner,`${q.id}:jump`,"Go to companion",cx => cx.spawn(async cx => {await action(owner,q.id,["jump",q.id],cx);if(!shared(`${key}.error:${q.id}`)){if(a?.terminal)setShared("companion.battlefield.jump",{terminal:a.terminal,spawn:a.spawn,ts:Date.now()});close();}}),"Go to assigned companion",true));
    controls.child(button(owner,`${q.id}:dismiss`,"Dismiss",cx => cx.spawn(async cx => {await action(owner,q.id,["dismiss",q.id,String(q.revision)],cx);if(!shared(`${key}.error:${q.id}`))close();}),"Remove from board; companion keeps working",true));
  }
  return root.child(controls);
}
