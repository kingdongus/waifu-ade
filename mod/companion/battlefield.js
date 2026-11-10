import { View, div, image } from "gpui-kit";
import { h_flex, v_flex, Popover, Textarea, TextareaState } from "gpui-base";
import { shared, setShared, run, panes, terminals, hc, notify as toast } from "herdr";
import { WALK_BOUNDS } from "./walk-bounds.js";
import { CHARACTERS } from "./sprites.js";
import { labelOf, portraitElement, releaseChatResources, focusChatResources, describeSendFailure } from "./box.js";
import { boardView } from "./quest-board.js";
import { leaderboardView } from "./leaderboard.js";
import {BIOMES,biomeFor,hashSeed,islandDepth,islandBase,islandPlanSteps,islandArt,islandForeground,clearingArt} from "./islands.js";
import {abyss,intersticeFrame,intersticeArt} from './interstice.js';
import {zoomCamera,fitCamera,constrainCamera,islandVisible} from './camera.js';
import { setFolded, viewWatched } from './news.js';
import {initMail,closeMail} from './mail.js';
const C = {bg:"#101415", panel:"#191f20", edge:"#63583d", gold:"#d9bd7a", text:"#eee5d3", dim:"#aaa999", main:"#5fcf85", mainBg:"#17352a", mainText:"#a9f0c1", news:"#8fe3b8"};
const basename = path => path.split('/').filter(Boolean).at(-1) || path;
/** A worktree's display name. A quest's folder, "quest-<title words>-<hash>", reads as its title words. */
export function worktreeLabel(name) {
  const quest = String(name).match(/^quest-(.+?)(?:-[0-9a-f]{8})?$/);
  return quest ? quest[1].replace(/-/g, ' ') : String(name);
}
export const sessionKey = m => `${m.terminal}:${m.spawn || ''}`;
/** A companion's state as a word and a colour: news first, then what the agent reports. */
/** A companion's state as a word and colour: a pending prompt outranks an unseen reply. Shared by the field, the title bars and the Party HUD. */
export function stateLabel(m) {
  if (m.state === 'blocked') return ['! Needs you', C.gold];
  if (m.news) return ['✦ New reply', C.news];
  return ({ working: ['Working', C.text], done: ['Finished', C.dim], idle: ['Resting', C.dim], error: ['Error', '#ff8b83'] })[m.state] || ['Unknown', C.dim];
}
export function groupBattlefields(members) {
  const projects = new Map();
  for (const m of [...members].sort((a,b)=>a.project.localeCompare(b.project)||a.worktree.localeCompare(b.worktree)||a.terminal.localeCompare(b.terminal))) {
    if (!projects.has(m.project)) projects.set(m.project,new Map());
    const camps=projects.get(m.project);
    if (!camps.has(m.worktree)) camps.set(m.worktree,[]);
    camps.get(m.worktree).push(m);
  }
  return [...projects].map(([project,camps])=>({project,camps:[...camps].map(([path,members])=>({path,members,name:members[0].name || worktreeLabel(basename(path))}))}));
}
/**
 * A worktree's clearing has its own size, spacing and packing, drawn from its path: the field looks grown
 * rather than gridded, and the same worktree always gets the same shape. The size is a little under the room
 * its companions need (15 %), then ±12 %; the gap to its neighbours 24–64; the directions tried are turned by
 * any angle, and each spot gets a seeded bonus of up to 80 px, so the packer stops preferring aligned spots.
 */
export function campShape(path, members) {
  const seed=hashSeed(path),f=k=>((seed>>>(k*8))&255)/255;
  return {r:.85*Math.sqrt(90*90+members*70*70)*(.88+.24*f(0)),gap:24+40*f(1),phase:f(2)*Math.PI*2,seed,jitter:80};
}
/**
 * An island's place in the archipelago, like a clearing's in its island: its own gap (64–128), a turn of
 * the directions tried, and a seeded bonus per spot of up to a third of its footprint.
 */
export function islandShape(project, footprint) {
  const seed=hashSeed('island:'+project),f=k=>((seed>>>(k*8))&255)/255;
  return {r:footprint,gap:64+64*f(1),phase:f(2)*Math.PI*2,seed,jitter:footprint/3};
}
/** A spot's seeded share of the packing score (0–`jitter` px): the same for the same circle and spot. */
const spotNoise=(seed,k,jitter)=>jitter*(Math.imul((seed^k)>>>0,2654435761)>>>0)/4294967296;
/**
 * Islands grown as an archipelago, not packed in rows. Each takes the free spot (touching one already
 * placed, at its gap) nearest the middle of those placed, distances across counting 1/aspect of distances
 * down, so the cluster takes the view's proportions; plus its seeded bonus. Centres relative to the first.
 */
function scatterIslands(shapes, aspect) {
  const placed=[];
  for(const s of shapes){
    const r=s.r;
    if(!placed.length){placed.push({x:0,y:0,r});continue;}
    const mx=(Math.min(...placed.map(p=>p.x-p.r))+Math.max(...placed.map(p=>p.x+p.r)))/2;
    const my=(Math.min(...placed.map(p=>p.y-p.r))+Math.max(...placed.map(p=>p.y+p.r)))/2;
    let best={x:NaN,y:NaN},score=Infinity;
    const candidates=placed.flatMap(p=>Array.from({length:72},(_,i)=>{
      const a=i*Math.PI/36+s.phase,d=p.r+r+s.gap;return {x:p.x+Math.cos(a)*d,y:p.y+Math.sin(a)*d};
    }));
    for(const [k,c] of candidates.entries()){
      if(placed.some(p=>Math.hypot(c.x-p.x,c.y-p.y)<r+p.r+s.gap-.01))continue;
      const value=Math.hypot((c.x-mx)/aspect,c.y-my)+spotNoise(s.seed,k,s.jitter);
      if(value<score){best=c;score=value;}
    }
    placed.push({...best,r});
  }
  return placed;
}
// Deterministic circle packing: status updates and sprite animation never move terrain.
// `shapes` (optional, per circle): its own gap to the others and a turn of the directions tried.
function packCircles(radii, width=Infinity, gap=24, shapes=null) {
  const placed=[];
  for(const [n,r] of radii.entries()){
    let best=null,score=Infinity;
    const g=shapes?.[n]?.gap??gap,phase=shapes?.[n]?.phase??0;
    const candidates=placed.length?placed.flatMap(p=>Array.from({length:72},(_,i)=>{
      const a=i*Math.PI/36+phase,d=p.r+r+g;return {x:p.x+Math.cos(a)*d,y:p.y+Math.sin(a)*d};
    })):[{x:r,y:r}];
    // Always provide a valid fallback below the existing cluster.
    candidates.push({x:r,y:Math.max(0,...placed.map(p=>p.y+p.r))+g+r});
    const seed=shapes?.[n]?.seed;
    for(const [k,c] of candidates.entries()){
      if(c.x<r-.01||c.y<r-.01||c.x+r>width+.01||placed.some(p=>Math.hypot(c.x-p.x,c.y-p.y)<r+p.r+g-.01))continue;
      const value=(Number.isFinite(width)?Math.max(c.y+r,...placed.map(p=>p.y+p.r))+.18*(c.x+r):Math.hypot(c.x,c.y)+r)+(seed===undefined?0:spotNoise(seed,k,shapes[n].jitter));
      if(value<score){best=c;score=value;}
    }
    placed.push({...best,r});
  }
  return placed;
}
/** `viewportWidth`/`viewportHeight`: the field's size in world units; only their proportions matter. */
export function battlefieldLayout(groups, viewportWidth, viewportHeight=650) {
  const projects=groups.map(group=>{
    const shapes=group.camps.map(c=>campShape(c.path,c.members.length));
    const packed=packCircles(shapes.map(s=>s.r),Infinity,24,shapes);
    const left=Math.min(...packed.map(c=>c.x-c.r)),right=Math.max(...packed.map(c=>c.x+c.r));
    const top=Math.min(...packed.map(c=>c.y-c.r)),bottom=Math.max(...packed.map(c=>c.y+c.r));
    const cx=(left+right)/2,cy=(top+bottom)/2;
    const radius=Math.max(...packed.map(c=>Math.hypot(c.x-cx,c.y-cy)+c.r))+128;
    return {...group,r:radius,camps:group.camps.map((c,i)=>({...c,...packed[i],x:packed[i].x-cx+radius,y:packed[i].y-cy+radius}))};
  });
  const footprints=projects.map(p=>p.r+islandDepth(p.r)/2+20);
  const shapes=projects.map((p,i)=>islandShape(p.project,footprints[i]));
  const placed=scatterIslands(shapes,Math.min(3,Math.max(.5,viewportWidth/Math.max(1,viewportHeight))));
  const left=Math.min(...placed.map(p=>p.x-p.r)),top=Math.min(...placed.map(p=>p.y-p.r));
  const right=Math.max(...placed.map(p=>p.x+p.r)),bottom=Math.max(...placed.map(p=>p.y+p.r));
  const width=Math.max(320,right-left),offset=(width-(right-left))/2-left;
  return {width,height:Math.max(240,bottom-top)+24,projects:projects.map((p,i)=>({...p,x:placed[i].x+offset,y:placed[i].y-top-islandDepth(p.r)/2}))};
}
/** `shownH`: the height the window takes on screen when that differs from its stored size (folded to its title). */
export function clampWindow(w,width,height,shownH) {
  const maxW=Math.max(240,width-12),maxH=Math.max(240,height-68);
  const size={w:Math.min(maxW,Math.max(360,w.w)),h:Math.min(maxH,Math.max(300,w.h))};
  return {...w,...size,x:Math.max(0,Math.min(w.x,width-size.w)),y:Math.max(0,Math.min(w.y,height-60-(shownH??size.h)))};
}
const TITLE_H=42; // a floating window's title bar; folded, the window is this and its border
const SCENES=new Map();let nextScene=0,nextChatResource=0;
function prepareBattlefield(owner,groups){
  const signature=JSON.stringify([owner.battleW,owner.battleH,groups.map(g=>[g.project,g.camps.map(c=>[c.path,c.members.length])])]);
  if(owner.battleLayoutKey!==signature){owner.battleLayout=battlefieldLayout(groups,owner.battleW,owner.battleH);owner.battleLayoutKey=signature;}
  const layout=owner.battleLayout;
  owner.battleIslandPlans ||= new Map();
  for(const project of owner.battleIslandPlans.keys())if(!groups.some(g=>g.project===project))owner.battleIslandPlans.delete(project);
  for(const terrain of layout.projects){
    const biome=biomeFor(terrain.project,shared('companion.biomes')?.[terrain.project]);
    const planKey=JSON.stringify([terrain.r,terrain.camps.map(c=>[c.path,c.x,c.y,c.r]),biome.id]);
    if(owner.battleIslandPlans.get(terrain.project)?.key!==planKey)owner.battleIslandPlans.set(terrain.project,{key:planKey,plan:islandBase(terrain),job:islandPlanSteps(terrain,biome)});
  }
  return layout;
}
export function initBattlefield(owner,cx,Companion) { owner.battleChats=[];owner.battleW=900;owner.battleH=650;owner.battlePanels=[];owner.battleZ=0;owner.battleWalkers=new Map();owner.battleHoverKey=null;owner.broadcastEveryone=false;owner.broadcastShowList=false;owner.battleContext=cx;
  // Field state is made here, never in render (the kit refuses). Textarea inserts Shift+Enter itself before emitting submit: a new line, not a send.
  owner.broadcastText=TextareaState.new({placeholder:'A message for every companion · ⏎ sends, ⇧⏎ for a new line',rows:3});
  owner.broadcastText.on('submit',(e,cx)=>{if(e?.shift)return;cx.spawn(cx=>sendBroadcast(owner,owner.broadcastText.value(),cx));});
  if(owner.battlefieldMode){
    owner.battleCamera={x:-16,y:-16,zoom:1};owner.battleViewport={width:900,height:570};owner.battleAmbient=0;
    owner.battleSceneKey=++nextScene;SCENES.set(owner.battleSceneKey,{owner,Companion});
    prepareBattlefield(owner,groupBattlefields(owner.partyMembers()));
    owner.battleIslandViews=new Map();
    owner.battleAbyss=cx.new(BattlefieldAbyss,{key:owner.battleSceneKey});
    owner.battleBackdrop=cx.new(BattlefieldBackdrop,{key:owner.battleSceneKey});
    owner.battleScene=cx.new(BattlefieldScene,{key:owner.battleSceneKey});
    initMail(owner,cx);
    syncIslandViews(owner,cx);
    owner.battleSceneTimer=cx.timer.every(100,cx=>{if(owner.battleDirty){owner.battleDirty=false;cx.notify();}});
    // Ambient drift is independent of character animation. Integer-pixel motion
    // updates only the background, at most once a second; reduced motion freezes it.
    owner.battleAmbientTimer=cx.timer.every(1000,cx=>{
      if(shared('companion.interstice.reduced-motion')===true||!viewWatched(owner.contextProps?.()))return;
      owner.battleAmbient++;
      const frame=intersticeFrame(owner.battleCamera,owner.battleViewport,owner.battleAmbient);
      const key=JSON.stringify(frame.map(l=>l.features.map(f=>[f.id,Math.round(f.x),Math.round(f.y)])));
      if(owner.battleAmbientKey!==key){owner.battleAmbientKey=key;cx.notify(owner.battleBackdrop);}
    });
  }
}
export function closeBattlefield(owner){
  closeMail(owner);
  owner.broadcastText=null;owner.broadcastResults=null; // the field's listener closes over the owner
  owner.battleSceneTimer?.cancel();
  owner.battleAmbientTimer?.cancel();
  for(const views of owner.battleIslandViews?.values()||[]){views.back.release();views.front.release();}
  owner.battleIslandViews?.clear();owner.battleScene?.release();owner.battleBackdrop?.release();owner.battleAbyss?.release();SCENES.delete(owner.battleSceneKey);
}
// rounded_full() paints a capsule, not a mathematical ellipse. Match that outline.
export function insideArena(x,y,width,height){
  const radius=Math.min(width,height)/2;
  const dx=Math.max(0,Math.abs(x-width/2)-(width/2-radius)),dy=Math.max(0,Math.abs(y-height/2)-(height/2-radius));
  return dx*dx+dy*dy<=radius*radius+1e-7;
}
export function fitWalker(w,width,height,x=w.x,y=w.y){
  const [bx,by,bw,bh]=WALK_BOUNDS[w.character]?.[`${w.direction}-${Math.floor(w.elapsed/155)%4}`]||[20,20,32,32];
  const ox=20+bx+bw/2,oy=by+bh/2,centerX=width/2-ox,centerY=height/2-oy;
  const fits=(px,py)=>[-1,1].every(sx=>[-1,1].every(sy=>insideArena(px+ox+sx*bw/2,py+oy+sy*bh/2,width,height)));
  if(fits(x,y))return {x,y};
  let lo=0,hi=1;
  for(let i=0;i<24;i++){const t=(lo+hi)/2;if(fits(centerX+(x-centerX)*t,centerY+(y-centerY)*t))lo=t;else hi=t;}
  return {x:centerX+(x-centerX)*lo,y:centerY+(y-centerY)*lo};
}
export function walkStep(w,width,height,dt,paused=false){
  Object.assign(w,fitWalker(w,width,height));
  if(paused)return w;
  if(!w.target || Math.hypot(w.target.x-w.x,w.target.y-w.y)<2){
    w.seed=(Math.imul(w.seed,1664525)+1013904223)>>>0;const x=w.seed/4294967296*width-56;
    w.seed=(Math.imul(w.seed,1664525)+1013904223)>>>0;const y=w.seed/4294967296*height-36;
    w.target=fitWalker(w,width,height,x,y);
  }
  w.target=fitWalker(w,width,height,w.target.x,w.target.y);
  const dx=w.target.x-w.x,dy=w.target.y-w.y,distance=Math.hypot(dx,dy),step=Math.min(distance,14*Math.min(dt,0.2));
  if(distance>0){w.x+=dx/distance*step;w.y+=dy/distance*step;w.direction=Math.abs(dx)>Math.abs(dy)?(dx>0?'right':'left'):(dy>0?'down':'up');w.elapsed+=dt*1000;Object.assign(w,fitWalker(w,width,height));}
  return w;
}
export function dropWalker(owner){
  const d=owner.battleSpriteDrag;if(!d)return;
  const w=owner.battleWalkers.get(d.key);
  if(w){w.target=null;if(d.moved)owner.battleSuppressClick=d.key;}
  owner.battleSpriteDrag=null;
}
export function dragWalker(owner,position){
  const d=owner.battleSpriteDrag;if(!d)return;
  const w=owner.battleWalkers.get(d.key);if(!w){dropWalker(owner);return;}
  const scale=owner.zoom()*(owner.battleCamera?.zoom||1),dx=(position.x-d.pointer.x)/scale,dy=(position.y-d.pointer.y)/scale;
  if(Math.hypot(dx,dy)*(owner.battleCamera?.zoom||1)>4)d.moved=true;
  if(!d.moved)return;
  const desired={x:d.x+dx,y:d.y+dy},fitted=fitWalker(w,w.width,w.height,desired.x,desired.y);
  Object.assign(w,fitted);
  if(Math.hypot(fitted.x-desired.x,fitted.y-desired.y)>.01)dropWalker(owner);
}
// Scenery search is resumable and runs outside render, in bounded timer slices.
export function advanceIslandPlans(owner){
  const pending=[...(owner.battleIslandPlans?.values()||[])].filter(entry=>entry.job);
  if(!pending.length)return;
  owner.battlePlanCursor=(owner.battlePlanCursor||0)%pending.length;
  for(let i=0;i<Math.min(2,pending.length);i++){
    const entry=pending[(owner.battlePlanCursor+i)%pending.length],step=entry.job.next();
    if(step.done){entry.plan=step.value;entry.job=null;}
  }
  owner.battlePlanCursor++;
}
// Static scenery is a retained child, never rebuilt by the walking timer.
// Native elements belong to one render; retain views rather than element builders.
function syncIslandViews(owner,cx){
  const layout=owner.battleLayout;if(!layout)return;
  const viewport=owner.battleViewport,backdropKey=JSON.stringify([viewport,owner.battleCamera,owner.battleLayoutKey,shared('companion.interstice.reduced-motion')]);
  if(owner.battleBackdropKey!==backdropKey){owner.battleBackdropKey=backdropKey;cx.notify(owner.battleBackdrop);}
  const abyssKey=`${viewport.width}:${viewport.height}`;
  if(owner.battleAbyssKey!==abyssKey){owner.battleAbyssKey=abyssKey;cx.notify(owner.battleAbyss);}
  const live=new Set(layout.projects.map(p=>p.project));
  for(const [project,views] of owner.battleIslandViews)if(!live.has(project)){views.back.release();views.front.release();owner.battleIslandViews.delete(project);}
  for(const terrain of layout.projects){
    const plan=owner.battleIslandPlans.get(terrain.project)?.plan;
    let views=owner.battleIslandViews.get(terrain.project);
    if(!views){
      const props={key:owner.battleSceneKey,project:terrain.project};
      views={back:cx.new(BattlefieldIsland,props),front:cx.new(BattlefieldIsland,{...props,foreground:true}),terrain,plan,zoom:owner.battleCamera.zoom};
      owner.battleIslandViews.set(terrain.project,views);
    }else if(views.terrain!==terrain||views.plan!==plan||views.zoom!==owner.battleCamera.zoom){
      views.terrain=terrain;views.plan=plan;views.zoom=owner.battleCamera.zoom;cx.notify(views.back);cx.notify(views.front);
    }
  }
}
function staticIsland(owner,project,foreground=false){
  const terrain=owner.battleLayout?.projects.find(p=>p.project===project),entry=owner.battleIslandPlans?.get(project);
  if(!terrain||!entry)return div();
  const s=owner.battleCamera.zoom;
  if(foreground)return islandForeground(terrain,entry.plan,s);
  const biome=biomeFor(project,shared('companion.biomes')?.[project]);
  const art=div().absolute().left(0).top(0).w(terrain.r*2*s).h((terrain.r*2+entry.plan.depth)*s).child(islandArt(terrain,biome,entry.plan,s));
  for(const c of terrain.camps)art.child(div().absolute().left((c.x-c.r)*s).top((c.y-c.r)*s).w(c.r*2*s).h(c.r*2*s).child(clearingArt(c,biome,s)));
  return art;
}
class BattlefieldAbyss extends View {
  init(props){this.key=props.key;}
  render(){const viewport=SCENES.get(this.key)?.owner.battleViewport;return viewport?abyss(viewport.width,viewport.height):div();}
}
class BattlefieldBackdrop extends View {
  init(props){this.key=props.key;}
  render(){const owner=SCENES.get(this.key)?.owner;if(!owner)return div();
    const frame=intersticeFrame(owner.battleCamera,owner.battleViewport,owner.battleAmbient,shared('companion.interstice.reduced-motion')===true);
    return intersticeArt(frame,owner.battleViewport,owner.battleLayout.projects,owner.battleCamera);}
}
class BattlefieldIsland extends View {
  init(props){this.key=props.key;this.project=props.project;this.foreground=props.foreground;}
  render(){const owner=SCENES.get(this.key)?.owner;return owner?staticIsland(owner,this.project,this.foreground):div();}
}
class BattlefieldScene extends View {
  init(props,cx){this.key=props.key;this.last=Date.now();this.timer=cx.timer.every(80,cx=>{const input=SCENES.get(this.key);if(!input)return;const now=Date.now(),dt=Math.min(.2,(now-this.last)/1000);this.last=now;
    // Nobody watching (another tab, or Herdr in the background): the islands still finish building; nothing walks or redraws.
    if(!viewWatched(input.owner.contextProps?.())){advanceIslandPlans(input.owner);syncIslandViews(input.owner,cx);return;}
    for(const [key,w] of input.owner.battleWalkers){walkStep(w,w.width,w.height,dt,w.blocked || input.owner.battleMenuKey===key || input.owner.battleSpriteDrag?.key===key);if(w.blocked)w.bounce=((w.bounce||0)+dt*1000)%900;else w.bounce=0;}
    advanceIslandPlans(input.owner);
    syncIslandViews(input.owner,cx);
    cx.notify();
  });}
  render(cx){const input=SCENES.get(this.key);return input?battlefieldFields(input.owner,cx,input.Companion):div();}
  close(){this.timer?.cancel();}
}
export function openBattleChat(owner,member,cx,Companion) {
  const key=sessionKey(member),existing=owner.battleChats.find(w=>w.key===key);
  let chat=existing;
  if(chat) { chat.z=++owner.battleZ;owner.battleChats=owner.battleChats.filter(w=>w!==chat).concat(chat); }
  else {
    const n=owner.battleChats.length,resourceKey=`floating-chat-${++nextChatResource}`;
    const view=cx.new(Companion,{terminal:member.terminal,spawn:member.spawn,character:member.character,resourceKey,floating:true,mode:'chat',terminalLayout:'collapsed',tab:owner.contextProps()?.tab});
    chat={key,member,view,resourceKey,z:++owner.battleZ,x:24+n%5*32,y:24+n%5*24,w:620,h:520};owner.battleChats.push(chat);
  }
  owner.battleDirty=true;cx.notify();owner.battleContext.notify();
  // Wait until the new/raised panel is mounted; never steal focus from a later click.
  const z=chat.z;
  cx.timer.after(16,()=>{if(!owner.closing&&owner.battleZ===z&&owner.battleChats.includes(chat))focusChatResources(chat.resourceKey);});
}
export function moveBattleCamera(owner,camera,cx){
  owner.battleCamera=constrainCamera(camera,owner.battleLayout,owner.battleViewport);
  owner.battlePan=null;dropWalker(owner);owner.battleMenuKey=null;
  syncIslandViews(owner,cx);cx.notify(owner.battleScene);
}
function panBattleCamera(owner,position,cx){
  const pan=owner.battlePan;if(!pan)return;
  const dx=(position.x-pan.pointer.x)/owner.zoom(),dy=(position.y-pan.pointer.y)/owner.zoom();
  if(Math.hypot(dx,dy)<3&&!pan.moved)return;pan.moved=true;
  owner.battleCamera=constrainCamera({...pan.camera,x:pan.camera.x-dx,y:pan.camera.y-dy},owner.battleLayout,owner.battleViewport);
  syncIslandViews(owner,cx);cx.notify(owner.battleScene);
}
function button(id,label,fn) {
  return div().id(id).flex_none().px(12).py(9).border(1).border_color(C.edge).bg(C.panel).text_color(C.gold).cursor_pointer().role("button").accessibility_label(label)
    .hover(s=>s.bg('#303029')).on_click((_e,cx)=>{cx.stop_propagation();fn(cx);}).child(label);
}
export function battlefieldView(owner,cx,Companion) {
  owner.listW=Math.max(1,Math.min(736,owner.battleW-48));owner.paneH=owner.battleH;
  const members=owner.partyMembers(),needsYou=members.filter(m=>m.state==='blocked'),blocked=needsYou.length;
  const root=v_flex().id('battlefield').relative().size_full().min_w(0).min_h(0).overflow_hidden().bg('#090f19').font_family('Helvetica Neue').text_color(C.text)
    .on_size_change((s,cx)=>{owner.battleW=s.width/owner.zoom();owner.battleH=s.height/owner.zoom();cx.notify();});
  root.child(owner.battleScene);
  const board=shared('companion.quest-board'),quests=board?.quests||[],openQuests=quests.filter(q=>q.state!=='completed').length;
  const togglePanel=(kind,cx)=>{
    const existing=owner.battlePanels.find(w=>w.kind===kind);
    if(existing) { owner.battlePanels=owner.battlePanels.filter(w=>w!==existing);cx.notify();return; }
    const n=owner.battlePanels.length;
    const panel={key:`panel-${kind}`,kind,x:36+n*28,y:36+n*24,...(kind==='broadcast'?{w:460,h:320}:{w:760,h:560})}; // broadcast is a small pop-up
    owner.battlePanels.push(panel);
    panel.z=++owner.battleZ;
    if(kind==='rules')cx.spawn(cx=>owner.openInstructions(cx));
    cx.notify();
  };
  const menuButton=(kind,label,file,count)=>{
    const active=owner.battlePanels.some(w=>w.kind===kind),name=count===null?label:`${label} · ${count}`;
    return h_flex().id(`battle-${kind}`).h(52).flex_none().items_center().gap(6).px(10)
      .border(1).border_color(active?C.gold:C.edge).bg(active?'#303029':C.panel).cursor_pointer()
      .role('button').accessibility_label(name).tooltip(name).hover(s=>s.bg('#303029'))
      .on_click((_e,cx)=>{cx.stop_propagation();togglePanel(kind,cx);})
      .child(image(`mods/companion/icons/menu/${file}`).w(32).h(32).flex_none())
      .when(count!==null,el=>el.child(div().id(`battle-count-${kind}`).min_w(22).h(22).px(5).flex().items_center().justify_center()
        .rounded_full().bg(C.gold).text_color('#171b1b').text_size(12).child(String(count))));
  };
  root.child(h_flex().id('battlefield-bar').flex_none().flex_wrap().p(8).gap(8).border_t(2).border_color(C.edge).bg('#141716')
    .child(menuButton('quests','Quest journal','02_quest_journal_32.png',openQuests))
    .child(menuButton('leaderboard','Leaderboard','06_leaderboard_32.png',null))
    .child(menuButton('party','Party','03_party_32.png',members.length))
    .child(menuButton('broadcast','Broadcast','07_broadcast_32.png',null))
    .child(menuButton('needs-you','Needs you','01_quest_badge_16.png',blocked))
    .child(menuButton('rules','Shared instructions','04_instruction_manual_32.png',null))
    .child(menuButton('settings','Settings','05_settings_32.png',null))
    .when(!owner.contextProps()?.hub,el=>el.child(button('make-hub',owner.viewBusy?'Consolidating…':'Make this a hub',cx=>cx.spawn(cx=>owner.openView(['migrate',JSON.stringify(panes())],cx))))));
  if(!owner.worktreeEditor||owner.worktreeEditor.inline)owner.battlePanels=owner.battlePanels.filter(w=>w.kind!=='worktree');
  else if(!owner.battlePanels.some(w=>w.kind==='worktree'))owner.battlePanels.push({key:'panel-worktree',kind:'worktree',x:48,y:48,w:640,h:420,z:++owner.battleZ});
  for(const original of [...owner.battleChats,...owner.battlePanels].sort((a,b)=>(a.z||0)-(b.z||0))) {
    const collapsed=Boolean(original.collapsed),foldedH=TITLE_H+4;
    const w=clampWindow(original,owner.battleW,owner.battleH,collapsed?foldedH:undefined),ch=w.member?CHARACTERS[w.member.character]:{plate:C.gold,name:({quests:"Quest journal",leaderboard:"Leaderboard",party:"Party",broadcast:"Broadcast","needs-you":"Needs you",rules:"Shared instructions",settings:"Settings",worktree:"Worktree"})[w.kind]};
    const title=w.member?`${ch.name} · ${basename(w.member.project)} · ${w.member.name||worktreeLabel(basename(w.member.worktree))} · ${w.member.terminal}`:ch.name;
    const live=w.member?members.find(m=>sessionKey(m)===sessionKey(w.member)):null; // the companion's state now, for the title bar
    let body=null;
    if(collapsed) { /* folded: nothing to build */ }
    else if(w.kind) {
      owner.listW=Math.max(1,w.w-32);
      body=v_flex().id(`battle-body-${w.kind}`).size_full().min_w(0).min_h(0).overflow_y_scrollbar().p(12).gap(12);
      if(w.kind==='quests')body.child(boardView(owner,cx,{expanded:true}));
      if(w.kind==='leaderboard')body.child(leaderboardView(owner));
      if(w.kind==='broadcast')body.child(broadcastPanel(owner,members,cx));
      if(w.kind==='party') {
        body.child(owner.partyHud(cx,{expanded:true})||div().child("No companions"));

      }
      if(w.kind==='needs-you') {
        if(!needsYou.length)body.child(div().text_color(C.dim).child('No companions need you right now.'));
        for(const member of needsYou){
          const open=(_e,cx)=>{cx.stop_propagation();openBattleChat(owner,member,cx,Companion);};
          body.child(h_flex().id(`needs-you-${sessionKey(member)}`).w_full().flex_none().min_w(0).gap(12).p(12).bg(C.panel).cursor_pointer()
            .role('button').accessibility_label(`Open ${CHARACTERS[member.character].name}, ${basename(member.project)}, ${member.name||worktreeLabel(basename(member.worktree))}`)
            .on_click(open).on_key_down((e,cx)=>{if(e.key==='enter'||e.key==='space')open(e,cx);})
            .child(div().relative().flex_none().w(48).h(48).child(portraitElement(`needs-face-${member.terminal}`,member.character,'idle',true,true)))
            .child(v_flex().flex_1().min_w(0).gap(4)
              .child(div().text_color(CHARACTERS[member.character].plate).child(CHARACTERS[member.character].name))
              .child(div().text_size(12).text_color(C.dim).child(`${basename(member.project)} · ${member.name||worktreeLabel(basename(member.worktree))} · ${member.terminal}`))
              .child(div().text_size(13).child(member.reason||'Waiting for your input'))));
        }
      }
      if(w.kind==='worktree')body.child(owner.worktreePanel());
      if(w.kind==='rules')body.child(owner.instructionsPanel({height:w.h-88,overlay:true})||div().child("Loading…"));
      if(w.kind==='settings')body.child(div().child("Drag any window by its title to move it, the corner mark to resize it; − folds it to its title and + unfolds it. Windows can stay open together."))
        .child(div().child("Chat tabs are available through Open in tab in each chat window."))
        .child(h_flex().flex_wrap().gap(8).child(button('battle-zoom-out','Smaller UI',()=>run('app.zoom_out',{}))).child(button('battle-zoom-reset','Reset UI size',()=>run('app.zoom_reset',{}))).child(button('battle-zoom-in','Larger UI',()=>run('app.zoom_in',{}))))
        .child(button('battle-app-settings','Herdr settings',()=>run('app.settings',{})));
      if(w.kind==='settings'){
        const reduced=shared('companion.interstice.reduced-motion')===true;
        body.child(button('battle-reduced-motion',`Scene motion: ${reduced?'reduced':'full'}`,cx=>{
          setShared('companion.interstice.reduced-motion',!reduced);cx.notify(owner.battleBackdrop);cx.notify(owner.battleMailView);cx.notify();
        }).tooltip('Reduced motion keeps distant scenery still and shows message letters at their endpoints. Saved across restarts.'));
        body.child(div().text_size(16).text_color(C.gold).child('Island biomes'));
        for(const project of [...new Set(members.map(m=>m.project))]){
          const current=biomeFor(project,shared('companion.biomes')?.[project]);
          body.child(v_flex().gap(8).flex_none().child(div().tooltip(project).child(basename(project)))
            .child(h_flex().flex_wrap().gap(6).children(BIOMES.map(b=>button(`biome-${project}-${b.id}`,`${b.id===current.id?'✓ ':''}${b.name}`,cx=>{
              setShared('companion.biomes',{...(shared('companion.biomes')||{}),[project]:b.id});cx.notify(owner.battleScene);cx.notify();
            }).text_color(b.accent).bg(b.id===current.id?b.ground:C.panel)))));
        }
      }

    } else body=div().size_full().min_h(0).min_w(0).child(w.view);
    const raise=()=>{original.z=++owner.battleZ;if(!w.kind)owner.battleChats=owner.battleChats.filter(x=>x!==original).concat(original);};
    const start=(kind,e,cx)=>{cx.stop_propagation();raise();owner.battleDrag={kind,original,x:e.position.x,y:e.position.y,start:w};cx.notify();};
    // Folded: the title bar alone; the stored size waits for the unfold.
    root.child(v_flex().id(`battle-chat-${w.key}`).absolute().left(w.x).top(w.y).w(w.w).h(collapsed?foldedH:w.h).min_w(0).overflow_hidden().bg(C.bg).border(2).border_color(ch.plate)
      .on_mouse_down('left',(_e,cx)=>{cx.stop_propagation();raise();cx.notify();})
      .on_scroll_wheel((_e,cx)=>cx.stop_propagation())
      .child(h_flex().id(`battle-title-${w.key}`).h(TITLE_H).flex_none().items_center().justify_between().gap(6).px(10).bg('#292820')
        .on_mouse_down('left',(e,cx)=>start('move',e,cx))
        .when(Boolean(w.member),el=>el.child(div().id(`battle-face-${w.key}`).relative().flex_none().w(32).h(32)
          .child(portraitElement(`battle-portrait-${w.key}`,w.member.character,'idle',true,true))))
        .child(div().flex_1().min_w(0).whitespace_nowrap().overflow_hidden().tooltip(w.member?`${ch.name} · ${w.member.project} · ${w.member.worktree}`:title).text_size(13).text_color(ch.plate).child(title))
        .when(Boolean(live),el=>{const [word,color]=stateLabel(live);return el.child(div().id(`battle-status-${w.key}`).flex_none().px(6).py(1).rounded(4).border(1).border_color(color).text_size(11).text_color(color).child(word));})
        .when(Boolean(w.member),el=>el.child(button(`battle-tab-${w.key}`,'Open in tab',cx=>cx.spawn(cx=>owner.openView(['chat',w.member.terminal,w.member.spawn],cx))).on_mouse_down('left',(_e,cx)=>cx.stop_propagation())))
        .child(button(`battle-collapse-${w.key}`,collapsed?'+':'−',cx=>{original.collapsed=!original.collapsed;setFolded(w.resourceKey,original.collapsed);cx.notify();})
          .accessibility_label(collapsed?'Expand window':'Collapse window to its title').tooltip(collapsed?'Expand':'Collapse')
          .on_mouse_down('left',(_e,cx)=>cx.stop_propagation()))
        .child(button(`battle-close-${w.key}`,'×',cx=>{if(w.kind==='worktree'){if(owner.worktreeEditor?.busy)return;owner.worktreeEditor=null;}if(w.kind)owner.battlePanels=owner.battlePanels.filter(x=>x!==original);else {owner.battleChats=owner.battleChats.filter(x=>x!==original);setFolded(w.resourceKey,false);releaseChatResources(w.resourceKey);w.view.release();}cx.notify();})
          .on_mouse_down('left',(_e,cx)=>cx.stop_propagation())))
      .when(!collapsed,el=>el
        .child(div().flex_1().min_h(0).min_w(0).overflow_hidden().child(body))
        // The resize grip: a corner mark, no words.
        .child(h_flex().h(16).flex_none().justify_end().px(2).cursor_nwse_resize().on_mouse_down('left',(e,cx)=>start('resize',e,cx)) // the whole bottom strip drags
          .child(div().id(`battle-resize-${w.key}`).w(16).h(16).flex().items_center().justify_center().text_size(12).text_color(C.gold)
            .role('button').accessibility_label('Resize window').tooltip('Drag to resize')
            .on_mouse_down('left',(e,cx)=>start('resize',e,cx)).child('◢')))));
  }
  root
    .on_mouse_move((e,cx)=>{const d=owner.battleDrag;if(!d)return;const dx=(e.position.x-d.x)/owner.zoom(),dy=(e.position.y-d.y)/owner.zoom();Object.assign(d.original,clampWindow({...d.start,...(d.kind==='move'?{x:d.start.x+dx,y:d.start.y+dy}:{w:d.start.w+dx,h:d.start.h+dy})},owner.battleW,owner.battleH,d.original.collapsed?TITLE_H+4:undefined));cx.notify();})
    .on_mouse_up('left',(_e,cx)=>{owner.battlePan=null;if(owner.battleSpriteDrag){dropWalker(owner);cx.notify(owner.battleScene);cx.stop_propagation();}if(owner.battleDrag){owner.battleDrag=null;cx.stop_propagation();cx.notify();}})
    .on_hover((hovered,cx)=>{if(!hovered){owner.battlePan=null;if(owner.battleSpriteDrag){dropWalker(owner);cx.notify(owner.battleScene);}}})
    .on_mouse_down_out((_e,cx)=>{owner.battlePan=null;if(owner.battleSpriteDrag){dropWalker(owner);cx.notify(owner.battleScene);}owner.battleDrag=null;cx.notify();});
  return root;
}

/**
 * Who spawned whom: a dotted line from a companion to each companion it
 * spawned (or whose quest it posted), in the parent's colour, with a brighter
 * bead running parent → child about every 1.4 s. Both ends must stand in the
 * Hub; islands apart or not, the line runs straight across. Dots sit about
 * 12 screen pixels apart whatever the zoom, at most 160 per link.
 */
export function lineageLinks(members,anchors,u,now=Date.now(),scale=1){
  const links=[],phase=(now/1400)%1;
  for(const m of members){
    if(!m.parent)continue;
    const key=sessionKey(m),from=anchors.get(m.parent),to=anchors.get(key);
    if(!from||!to||m.parent===key)continue;
    const dx=to.x-from.x,dy=to.y-from.y,length=Math.hypot(dx,dy);
    const steps=Math.min(160,Math.max(3,Math.floor(length*scale/12))),beadAt=Math.min(steps-1,Math.max(1,Math.round(phase*steps)));
    const line=div().id(`link-${key}`).absolute().left(u(0)).top(u(0)).w(u(0)).h(u(0));
    for(let i=1;i<steps;i++){
      const t=i/steps,bead=i===beadAt;
      const size=bead?6:3;
      line.child(div().absolute().left(u(from.x+dx*t-size/2)).top(u(from.y+dy*t-size/2)).w(u(size)).h(u(size)).rounded_full().bg(from.plate).opacity(bead?1:.4));
    }
    links.push(line);
  }
  return links;
}
/**
 * Who a broadcast reaches: by default the top-level companions, those nobody
 * on the field spawned (a parent is expected to relay to its own). With
 * `everyone`, every companion, leaves included.
 */
export function broadcastReceivers(members,everyone=false){
  if(everyone)return members;
  const onField=new Set(members.map(sessionKey));
  return members.filter(m=>!m.parent||m.parent===sessionKey(m)||!onField.has(m.parent)); // a self-parent label is noise, as lineageLinks treats it
}
/**
 * One message to the receivers: one `hc send` per terminal, all at once. A
 * companion that is working queues it (Claude and Codex both take input
 * mid-turn); one that refuses does not stop the others, and each recipient's
 * outcome is listed under the field until the next broadcast.
 */
export async function sendBroadcast(owner,text,cx){
  const message=text.trim(),members=broadcastReceivers(owner.partyMembers(),owner.broadcastEveryone); // the field as it is now, whichever control sent
  if(!message||owner.broadcastBusy||!members.length)return;
  owner.broadcastBusy=true;owner.broadcastResults=null;cx.notify();
  const results=await Promise.all(members.map(async m=>{
    try{const r=await hc(['send',m.terminal,message]);
      return {terminal:m.terminal,character:m.character,ok:r.code===0,note:r.code===0?'sent':describeSendFailure(r,'in its terminal')};
    }catch(e){return {terminal:m.terminal,character:m.character,ok:false,note:String(e?.message??e)};}
  }));
  owner.broadcastBusy=false;owner.broadcastResults={ts:Date.now(),text:message,results};owner.broadcastShowList=false; // the outcome list takes the room
  const failed=results.filter(r=>!r.ok).length;
  if(!failed&&owner.broadcastText?.value().trim()===message)owner.broadcastText.set_value('');
  toast({title:failed?`Broadcast reached ${results.length-failed} of ${results.length}`:`Broadcast sent to ${results.length}`,body:message.length>80?`${message.slice(0,79)}…`:message,level:failed?'warning':'success',timeout:4000});
  cx.notify();
}
function broadcastPanel(owner,members,cx){
  const everyone=Boolean(owner.broadcastEveryone),top=broadcastReceivers(members,false),receivers=everyone?members:top,n=receivers.length,children=members.length-top.length;
  const press=(el,fn)=>el.on_click((_e,cx)=>{cx.stop_propagation();fn();cx.notify();}).on_key_down((e,cx)=>{if(e.key==='enter'||e.key==='space'){cx.stop_propagation();fn();cx.notify();}});
  const toggle=(id,label,fn)=>press(div().id(id).text_size(12).text_color(C.gold).cursor_pointer().role('button').accessibility_label(label).child(label),fn);
  const panel=v_flex().id('broadcast-panel').w_full().min_w(0).gap(8)
    .child(Textarea.new(owner.broadcastText).w_full().min_h(60).bg(C.bg).px(8).py(6))
    .child(h_flex().w_full().min_w(0).gap(10).items_center()
      .child(div().id('broadcast-count').text_size(12).text_color(C.dim).child(n?`Reaches ${n} companion${n===1?'':'s'}`:'No companions to reach'))
      .when(n>0,el=>el.child(toggle('broadcast-show',owner.broadcastShowList?'▾ hide who':'▸ show who',()=>{owner.broadcastShowList=!owner.broadcastShowList;})))
      .child(div().flex_1())
      .child(button('broadcast-send',owner.broadcastBusy?'Sending…':'Send',cx=>cx.spawn(cx=>sendBroadcast(owner,owner.broadcastText.value(),cx))).when(!n||owner.broadcastBusy,el=>el.text_color(C.dim))));
  if(owner.broadcastShowList){
    const list=v_flex().id('broadcast-receivers').w_full().min_w(0).gap(3).pl(4);
    for(const m of receivers)list.child(h_flex().id(`broadcast-receiver-${sessionKey(m)}`).gap(8).items_center().text_size(12)
      .child(div().text_color(CHARACTERS[m.character]?.plate||C.text).child(CHARACTERS[m.character]?.name||m.character))
      .child(div().text_color(C.dim).truncate().child(`${basename(m.project)} · ${m.name||worktreeLabel(basename(m.worktree))} · ${m.terminal}`)));
    panel.child(list);
  }
  panel.child(press(h_flex().id('broadcast-everyone').gap(8).items_center().cursor_pointer().role('check_box').checked(everyone)
    .accessibility_label('Everyone, including companions spawned by others'),()=>{owner.broadcastEveryone=!everyone;})
    .child(div().text_size(14).text_color(everyone?C.gold:C.dim).child(everyone?'☑':'☐'))
    .child(div().text_size(12).text_color(C.text).child(`Everyone, including the ${children} spawned by other companions`)));
  // results replace the receiver list: both would not fit the pop-up
  const last=owner.broadcastResults;
  if(last){
    const list=v_flex().id('broadcast-results').w_full().min_w(0).gap(3).pt(4)
      .child(div().text_size(11).text_color(C.dim).child(`Last broadcast · ${new Date(last.ts).toLocaleTimeString()} · “${last.text.length>60?last.text.slice(0,59)+'…':last.text}”`));
    for(const r of last.results)list.child(h_flex().id(`broadcast-result-${r.terminal}`).gap(8).items_center().text_size(12)
      .child(div().text_color(r.ok?C.main:'#ff8b83').child(r.ok?'✓':'✗'))
      .child(div().text_color(CHARACTERS[r.character]?.plate||C.text).child(CHARACTERS[r.character]?.name||r.character))
      .child(div().text_color(C.dim).child(`${r.terminal} · ${r.note}`)));
    panel.child(list);
  }
  return panel;
}
function battlefieldFields(owner,cx,Companion){
  const terminalRows=terminals(),terminalById=new Map(terminalRows.map(t=>[t.address,t]));
  const members=owner.partyMembers(terminalRows),groups=groupBattlefields(members),liveKeys=new Set(members.map(sessionKey));
  owner.battleMailMembers=new Map(members.map(m=>[sessionKey(m),m]));
  const layout=prepareBattlefield(owner,groups);
  const camera=owner.battleCamera,s=camera.zoom,u=n=>n*s,viewport=owner.battleViewport;
  const fields=div().id('battlefield-scroll').relative().flex_1().min_h(0).w_full().overflow_hidden().cursor_grab()
    .on_size_change((size,cx)=>{
      const next={width:size.width/owner.zoom(),height:size.height/owner.zoom()};
      if(Math.abs(next.width-viewport.width)<1&&Math.abs(next.height-viewport.height)<1)return;
      owner.battleViewport=next;syncIslandViews(owner,cx);cx.notify();
    });
  fields.on_mouse_down('left',(e,cx)=>{if(owner.battleSpriteDrag)return;owner.battlePan={pointer:e.position,camera:{...owner.battleCamera},moved:false};cx.stop_propagation();})
    .on_mouse_move((e,cx)=>{if(owner.battleSpriteDrag){dragWalker(owner,e.position);cx.stop_propagation();cx.notify();}else if(owner.battlePan){panBattleCamera(owner,e.position,cx);cx.stop_propagation();}})
    .on_mouse_up('left',(_e,cx)=>{owner.battlePan=null;if(owner.battleSpriteDrag){dropWalker(owner);cx.stop_propagation();cx.notify();}})
    .on_hover((hovered,cx)=>{if(!hovered){owner.battlePan=null;if(owner.battleSpriteDrag){dropWalker(owner);cx.notify();}}})
    .on_mouse_down_out((_e,cx)=>{owner.battlePan=null;if(owner.battleSpriteDrag){dropWalker(owner);cx.notify();}})
    .on_scroll_wheel((e,cx)=>{
      cx.stop_propagation();if(owner.battleSpriteDrag)return;
      const dx=(e.delta?.x||0)/owner.zoom(),dy=(e.delta?.y||0)/owner.zoom();
      if(e.modifiers?.control){
        const anchor=e.local_position?{x:e.local_position.x/owner.zoom(),y:e.local_position.y/owner.zoom()}:{x:viewport.width/2,y:viewport.height/2};
        moveBattleCamera(owner,zoomCamera(owner.battleCamera,owner.battleCamera.zoom*Math.exp(dy*.004),anchor),cx);
      }else moveBattleCamera(owner,{...owner.battleCamera,x:owner.battleCamera.x-(e.modifiers?.shift&&!dx?dy:dx),y:owner.battleCamera.y-(e.modifiers?.shift&&!dx?0:dy)},cx);
    });

  fields.child(owner.battleAbyss).child(owner.battleBackdrop);
  if(!members.length) fields.child(div().absolute().left(20).top(20).child('The camp is quiet. Launch a companion to begin.'));
  const labels=[];
  const map=div().id('battlefield-map').absolute().left(-camera.x).top(-camera.y).w(u(layout.width)).h(u(layout.height));
  const anchors=new Map(); // session key → where its sprite stands, in world units, for the lineage links
  for(const terrain of layout.projects) {
    if(!islandVisible(terrain,camera,viewport)){
      // Off screen, the island is not built, but a link to a companion on it still runs off the edge of the view.
      for(const camp of terrain.camps)for(const m of camp.members){
        const key=sessionKey(m),w=owner.battleWalkers.get(key);
        anchors.set(key,{x:terrain.x-terrain.r+camp.x-camp.r+(w?w.x+56:camp.r),y:terrain.y-terrain.r+camp.y-camp.r+(w?w.y+60:camp.r),plate:CHARACTERS[m.character]?.plate||C.gold});
      }
      continue;
    }
    const group=groups.find(g=>g.project===terrain.project);
    const biome=biomeFor(group.project,shared('companion.biomes')?.[group.project]);
    const field=div().id(`field-${group.project}`).absolute().left(u(terrain.x-terrain.r)).top(u(terrain.y-terrain.r))
      .w(u(terrain.r*2)).h(u(terrain.r*2))
      .child(owner.battleIslandViews?.get(group.project)?.back||div());
    const eligible=group.camps.flatMap(c=>c.members).filter(m=>!m.terminal.includes('/')&&['claude','codex'].includes(labelOf(terminalById.get(m.terminal),'companion.agent')));
    const projectSource=eligible.find(m=>m.current)||eligible[0],projectAdd=shared(`companion.project-add:${group.project}`)||{};
    const projectFocus=owner.projectAddFocus.get(group.project);
    const addWorkspace=(_e,cx)=>{cx.stop_propagation();if(projectSource&&!shared(`companion.project-add:${group.project}`)?.busy)owner.battleContext.spawn(cx=>owner.addProjectWorktree(group.project,projectSource,cx));};
    field.child(v_flex().absolute().left(u(terrain.r*.5)).top(u(20)).w(u(terrain.r)).items_center().gap(u(4))
      .child(h_flex().w_full().h(u(24)).items_center().gap(u(6)).on_mouse_down('left',(_e,cx)=>cx.stop_propagation())
        .child(div().min_w(u(0)).max_w(u(Math.max(1,terrain.r-48))).h(u(24)).line_height(`${u(24)}px`).text_size(u(18)).text_color(C.gold).truncate().tooltip(`${group.project} · ${biome.name}`).child(basename(group.project)))
        .child(div().flex_none().w(u(1)).h(u(16)).bg(C.edge))
        .child(div().id(`battle-project-add-${group.project}`).flex_none().w(u(28)).h(u(24)).flex().items_center().justify_center().text_size(u(20))
          .text_color(projectSource&&!projectAdd.busy?C.gold:C.dim).cursor_pointer().role('button').accessibility_label(`New workspace in ${basename(group.project)}`)
          .tooltip(projectAdd.message&&projectAdd.message!=='null'?projectAdd.message:projectSource?'New workspace with a random companion':'Requires a local Claude or Codex companion')
          .when(Boolean(projectFocus),el=>el.track_focus(projectFocus).tab_stop(true)).on_click(addWorkspace)
          .on_key_down((e,cx)=>{if(e.key==='enter'||e.key==='space')addWorkspace(e,cx);}).child(projectAdd.busy?'…':'+'))));
    for(const clearing of terrain.camps) {
      const camp=group.camps.find(c=>c.path===clearing.path);
      const source=camp.members.find(m=>!m.terminal.includes('/') && ['claude','codex'].includes(labelOf(terminalById.get(m.terminal),'companion.agent')));
      const main=camp.path===group.project; // the main checkout wears a green pill and cannot be nuked; worktrees take the ground colour
      const nuke=(_e,cx)=>{cx.stop_propagation();if(source && !main){owner.editWorktree(source,'delete',cx);owner.battleDirty=true;}};
      const nukeFocus=owner.worktreeActionFocus.get(`battle-nuke:${camp.path}`);
      const addState=shared(`companion.add:${camp.path}`)||{},addFocus=owner.worktreeActionFocus.get(`battle-add:${camp.path}`);
      const add=(_e,cx)=>{cx.stop_propagation();if(source&&!shared(`companion.add:${camp.path}`)?.busy)cx.spawn(cx=>owner.addCompanion(camp.path,source.terminal,cx));};
      // The pill hugs its contents and sits centred over the clearing; a long name truncates within the row's width.
      // The pill may run wider than the clearing: a quest's title should be readable.
      const pill=h_flex().id(`battle-heading-${camp.path}`).on_mouse_down('left',(_e,cx)=>cx.stop_propagation()).flex_none().min_w(u(0)).max_w(u(clearing.r*2.4)).gap(u(6)).items_center().px(u(8)).rounded_full()
        .bg(main?C.mainBg:biome.ground).when(main,el=>el.border(u(1)).border_color(C.main))
        .child(div().id(`battle-worktree-name-${camp.path}`).min_w(u(0)).max_w(u(Math.max(1,clearing.r*2.4-(source?127:59)-(main?2:0)))).text_size(u(12)).text_color(main?C.mainText:C.gold).truncate()
          .tooltip(main?`${camp.path} · main checkout`:camp.path)
          .child(`⌂ ${camp.name}`))
        .child(div().flex_none().w(u(1)).h(u(14)).bg(C.edge))
        .when(Boolean(source),el=>el.child(owner.worktreeRename(source,{prefix:'battle',scale:s})))
        .child(div().id(`battle-add-${camp.path}`).flex_none().w(u(28)).h(u(26)).flex().items_center().justify_center().text_size(u(20))
          .text_color(source&&!addState.busy?C.gold:C.dim).cursor_pointer().role('button').accessibility_label(`Add random companion to ${camp.name}`)
          .tooltip(source?'Add a random companion to this worktree':'Requires a local Claude or Codex companion')
          .when(Boolean(addFocus),el=>el.track_focus(addFocus).tab_stop(true)).on_click(add)
          .on_key_down((e,cx)=>{if(e.key==='enter'||e.key==='space')add(e,cx);}).child(addState.busy?'…':'+'))
        .when(Boolean(source),el=>el.child(div().id(`battle-nuke-${camp.path}`).flex_none().w(u(28)).h(u(26)).flex().items_center().justify_center().text_size(u(20))
          .text_color(main?C.dim:'#ff8b83').cursor_pointer().role('button').accessibility_label(`Delete worktree ${camp.name}`)
          .tooltip(main?'The main checkout is protected':'Delete this worktree, branch and companions…')
          .when(Boolean(nukeFocus),el=>el.track_focus(nukeFocus).tab_stop(true)).on_click(nuke)
          .on_key_down((e,cx)=>{if(e.key==='enter'||e.key==='space')nuke(e,cx);}).child('☢')));
      const heading=div().id(`battle-heading-row-${camp.path}`).absolute().left(u(0)).top(u(-14)).w(u(clearing.r*2)).flex().justify_center().child(pill);
      const arenaWidth=clearing.r*2,arenaHeight=arenaWidth;
      const actors=div().id(`walking-camp-${camp.path}`).relative().w(u(arenaWidth)).h(u(arenaHeight)).flex_none().rounded_full();
      for(const m of [...camp.members].sort((a,b)=>Number(sessionKey(a)===owner.battleSpriteDrag?.key)-Number(sessionKey(b)===owner.battleSpriteDrag?.key))) {
        const ch=CHARACTERS[m.character],[status,statusColor]=stateLabel(m);
        const focus=owner.partyFocus.get(m.terminal),key=sessionKey(m);liveKeys.add(key);
        if(!owner.battleWalkers.has(key)){
          let seed=1;for(const c of key)seed=(Math.imul(seed,31)+c.charCodeAt(0))>>>0;
          const angle=camp.members.indexOf(m)/camp.members.length*Math.PI*2,radius=camp.members.length>1?.7:0;
          owner.battleWalkers.set(key,{seed,x:(arenaWidth-112)/2*(1+Math.cos(angle)*radius),y:(arenaHeight-112)/2*(1+Math.sin(angle)*radius),direction:'down',elapsed:seed%620});
        }
        const w=owner.battleWalkers.get(key);w.character=m.character;w.width=arenaWidth;w.height=arenaHeight;w.blocked=m.state==='blocked';walkStep(w,arenaWidth,arenaHeight,0,true);
        // Blocked: no wandering; a hop in place every 0.9 s says "over here". Hovered or held: a glow in the character's colour; blocked: red.
        if(w.blocked)w.elapsed-=w.elapsed%620; // standing frame, so the fitted and the drawn silhouette agree
        const dragging=owner.battleSpriteDrag?.key===key,frame=Math.floor(w.elapsed/155)%4,hop=w.blocked?Math.abs(Math.sin((w.bounce||0)*Math.PI/900))*10:0;
        // The hop moves only what is drawn: the hit target, hover region and menu anchor stay on the ground.
        const [bx,by,bw,bh]=WALK_BOUNDS[m.character][`${w.direction}-${frame}`],held=dragging&&owner.battleSpriteDrag.moved?8:0,lift=held+hop;
        const outline=w.blocked?'#ff5c5c':owner.battleHoverKey===key||dragging?ch.plate:null;
        const actor=div().id(`actor-root-${key}`).absolute().left(u(w.x)).top(u(w.y)).w(u(112)).h(u(112));
        if(outline)actor.child(div().id(`actor-highlight-${key}`).absolute().left(u(20+bx-5)).top(u(by-lift-5)).w(u(bw+10)).h(u(bh+10)).rounded(u(8)).border(u(3)).border_color(outline).opacity(.35))
          .child(div().id(`actor-outline-${key}`).absolute().left(u(20+bx-2)).top(u(by-lift-2)).w(u(bw+4)).h(u(bh+4)).rounded(u(5)).border(u(2)).border_color(outline).opacity(w.blocked?.6+.4*(hop/10):.9));
        if(lift)actor.child(div().id(`actor-shadow-${key}`).absolute().left(u(20+bx+bw*.15)).top(u(by+bh-3)).w(u(bw*.7)).h(u(Math.max(5,bw*.18))).rounded_full().bg('#080c09').opacity(.65));
        const sprite=div().id(`actor-${key}`).relative().w(u(bw)).h(u(bh)).cursor_pointer()
          .when(Boolean(focus),el=>el.track_focus(focus).tab_stop(true)).accessibility_label(`${ch.name}, ${status}, ${camp.name}, open chat or drag`).role('button')
          .on_mouse_down('left',(e,cx)=>{
            cx.stop_propagation();owner.battlePan=null;owner.battleSuppressClick=null;
            owner.battleSpriteDrag={key,pointer:e.position,x:w.x,y:w.y,moved:false,
              local:{x:w.x+20+bx+(e.local_position?.x??bw*owner.zoom()*s/2)/(owner.zoom()*s),y:w.y+by+(e.local_position?.y??bh*owner.zoom()*s/2)/(owner.zoom()*s)}};
            cx.notify();
          })
          .on_hover((hovered,cx)=>{if(hovered)owner.battleHoverKey=key;else if(owner.battleHoverKey===key)owner.battleHoverKey=null;cx.notify();})
          .on_mouse_down('right',(_e,cx)=>{cx.stop_propagation();dropWalker(owner);owner.battleMenuKey=key;cx.notify();})
          .on_mouse_up('left',(_e,cx)=>{if(owner.battleSpriteDrag?.key===key){dropWalker(owner);cx.stop_propagation();cx.notify();}})
          .on_click((_e,cx)=>{cx.stop_propagation();if(owner.battleSpriteDrag?.key===key)dropWalker(owner);if(owner.battleSuppressClick===key)return;openBattleChat(owner,m,cx,Companion);owner.battleDirty=true;})
          .on_key_down((e,cx)=>{if(e.key==='escape'&&owner.battleSpriteDrag){dropWalker(owner);cx.stop_propagation();cx.notify();return;}if(e.key==='enter'||e.key==='space'){cx.stop_propagation();openBattleChat(owner,m,cx,Companion);owner.battleDirty=true;}})
          .child(image(`mods/companion/walks/${m.character}/${w.direction}-${frame}.png`).absolute().left(u(-bx)).top(u(-by-hop)).w(u(72)).h(u(72)));
        const closeMenu=()=>{if(owner.battleMenuKey===key)owner.battleMenuKey=null;};
        const menu=owner.battleMenuKey===key?v_flex().id(`actor-menu-${key}`).w(180).p(6).gap(4).bg(C.panel).border(1).border_color(C.edge).rounded(8)
          .child(button(`actor-menu-chat-${key}`,'Open chat',cx=>{closeMenu();openBattleChat(owner,m,owner.battleContext,Companion);owner.battleDirty=true;cx.notify();}))
          .child(button(`actor-menu-nuke-${key}`,'☢',cx=>{
            if(m.terminal.includes('/')||shared(`companion.dismiss:${m.terminal}:${m.spawn}`)?.busy)return;
            closeMenu();owner.battleContext.spawn(cx=>owner.dismissCompanion(m,cx));cx.notify();
          }).text_color(m.terminal.includes('/')?C.dim:'#ff8b83').accessibility_label(`Remove ${ch.name} from this worktree`)
            .tooltip(m.terminal.includes('/')?'Remote companions cannot be removed here':'Remove only this companion; keep the worktree')):div();

        actor.child(div().id(`actor-target-${key}`).absolute().left(u(20+bx)).top(u(by-held)).w(u(bw)).h(u(bh))
          .child(Popover.new(`actor-popover-${key}`).mouse_button('right').open(owner.battleMenuKey===key)
          .on_open_change((open,cx)=>{if(open){dropWalker(owner);owner.battleMenuKey=key;}else closeMenu();cx.notify();})
          .trigger(sprite).content(menu)));
        // World-space overlays paint after every island and actor, without hit handlers.
        const worldX=terrain.x-terrain.r+clearing.x-clearing.r+w.x;
        const worldY=terrain.y-terrain.r+clearing.y-clearing.r+w.y;
        anchors.set(key,{x:worldX+20+bx+bw/2,y:worldY+by+bh*.6,plate:ch.plate});
        labels.push(div().id(`actor-label-anchor-${key}`).absolute().left(u(worldX)).top(u(worldY)).w(u(112)).h(u(112))
          .child(v_flex().id(`actor-label-${key}`).absolute().left(u(0)).top(u(74)).w(u(112)).items_center().gap(u(2))
            .child(div().max_w(u(112)).text_size(u(11)).text_color(ch.plate).truncate().bg(C.bg).child(ch.name))
            .child(div().text_size(u(10)).bg(C.bg).text_color(statusColor).child(`${status} · ${m.terminal}`))));
        actors.child(actor);
      }
      field.child(div().id(`clearing-${camp.path}`).absolute().left(u(clearing.x-clearing.r)).top(u(clearing.y-clearing.r)).w(u(arenaWidth)).h(u(arenaHeight))
        .child(actors).child(heading)
        .when(Boolean(addState.message),el=>el.child(div().absolute().left(u(20)).top(u(arenaHeight-30)).w(u(arenaWidth-40)).text_size(u(12)).text_color(C.gold).bg(C.bg).child(addState.message))));
    }
    field.child(owner.battleIslandViews?.get(group.project)?.front||div());
    map.child(field);
  }
  // Lineage links, then letters, pass through the world above scenery, below labels and UI, with no hit handlers.
  map.children(lineageLinks(members,anchors,u,Date.now(),s)).child(owner.battleMailView).children(labels);
  fields.child(map);
  const zoomAtCentre=value=>zoomCamera(owner.battleCamera,value,{x:viewport.width/2,y:viewport.height/2});
  const control=(id,label,title,fn)=>button(id,label,fn).px(9).py(5).text_size(12).tooltip(title)
    .on_mouse_down('left',(_e,cx)=>cx.stop_propagation());
  fields.child(h_flex().id('battle-camera-controls').absolute().right(12).bottom(12).items_center().gap(4)
    .on_scroll_wheel((_e,cx)=>cx.stop_propagation())
    .child(control('battle-camera-out','−','Zoom out · Scroll to pan; Ctrl+scroll to zoom',cx=>moveBattleCamera(owner,zoomAtCentre(owner.battleCamera.zoom/1.2),cx)))
    .child(control('battle-camera-reset',`${Math.round(s*100)}%`,'Reset world zoom · Drag empty space to pan',cx=>moveBattleCamera(owner,zoomAtCentre(1),cx)))
    .child(control('battle-camera-in','+','Zoom in',cx=>moveBattleCamera(owner,zoomAtCentre(owner.battleCamera.zoom*1.2),cx)))
    .child(control('battle-camera-fit','Fit','Show all islands',cx=>moveBattleCamera(owner,fitCamera(owner.battleLayout,owner.battleViewport),cx))));

  for(const key of owner.battleWalkers.keys())if(!liveKeys.has(key)){owner.battleWalkers.delete(key);if(owner.battleHoverKey===key)owner.battleHoverKey=null;}
  return fields;
}
