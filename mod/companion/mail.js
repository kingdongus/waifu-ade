// Confirmed companion deliveries become short-lived, world-space letter flights.
// One tiny watched feed; no transcript scans, helper processes or idle FX redraws.
import {View,div,image} from "gpui-kit";
import {readTextFile,watchFolder,shared} from "herdr";
import {CHARACTERS} from "./sprites.js";
import {WALK_BOUNDS} from "./walk-bounds.js";
import {viewWatched} from "./news.js";

export const MAIL={fresh:8000,launch:140,glow:420,minimum:900,maximum:1400,active:6,queued:24};
const session=e=>`${e.terminal}:${e.spawn||''}`;
const clamp=(v,a,b)=>Math.min(b,Math.max(a,v));
const owners=new Map(),layers=new Map();let next=0;

export function mailState(now=Date.now()){return {since:now,seen:new Map(),pending:[],active:[]};}
export function receiveMail(state,events,members,now=Date.now()){
  if(!Array.isArray(events))return;
  const live=new Map(members.map(m=>[session(m),m]));
  for(const [id,ts] of state.seen)if(ts<now-MAIL.fresh)state.seen.delete(id);
  for(const e of events){
    if(!e||typeof e.id!=='string'||!Number.isFinite(e.ts)||e.ts<state.since||e.ts<now-MAIL.fresh||e.ts>now+1000||state.seen.has(e.id))continue;
    if(!e.from||!e.to||typeof e.from.spawn!=='string'||!e.from.spawn||typeof e.to.spawn!=='string'||!e.to.spawn)continue;
    const from=live.get(session(e.from)),to=live.get(session(e.to));
    if(!from||!to||from.character!==e.from.character||to.character!==e.to.character||session(from)===session(to))continue;
    state.seen.set(e.id,e.ts);state.pending.push(e);
  }
  state.pending=state.pending.slice(-MAIL.queued);
  while(state.seen.size>256)state.seen.delete(state.seen.keys().next().value);
}

/** Match exact sessions; fallback positions are only for never-visible, offscreen sprites. */
export function mailAnchor(owner,endpoint){
  const member=owner.battleMailMembers?.get(session(endpoint));
  if(!member||member.character!==endpoint.character)return null;
  const island=owner.battleLayout?.projects.find(p=>p.project===member.project);
  const camp=island?.camps.find(c=>c.path===member.worktree);
  if(!camp)return null;
  const w=owner.battleWalkers.get(session(endpoint))||{x:camp.r-56,y:camp.r-56,direction:'down',elapsed:0};
  const [bx,by,bw,bh]=WALK_BOUNDS[member.character]?.[`${w.direction}-${Math.floor(w.elapsed/155)%4}`]||[20,20,32,40];
  const lift=owner.battleSpriteDrag?.key===session(endpoint)&&owner.battleSpriteDrag.moved?8:0;
  return {x:island.x-island.r+camp.x-camp.r+w.x+20+bx+bw/2,
    y:island.y-island.r+camp.y-camp.r+w.y+by+bh/2-lift,w:bw,h:bh,color:CHARACTERS[member.character].plate};
}

export function advanceMail(state,anchor,now=Date.now()){
  state.active=state.active.filter(f=>now<f.at+MAIL.launch+f.duration+MAIL.glow&&anchor(f.event.from)&&anchor(f.event.to));
  let stagger=0;
  for(let remaining=state.pending.length;remaining>0&&state.active.length<MAIL.active;remaining--){
    const event=state.pending.shift();
    if(now-event.ts>MAIL.fresh)continue;
    const from=anchor(event.from),to=anchor(event.to);if(!from||!to){state.pending.push(event);continue;}
    const distance=Math.hypot(to.x-from.x,to.y-from.y);
    state.active.push({event,from,at:now+stagger,duration:clamp(850+distance*.35,MAIL.minimum,MAIL.maximum),arc:clamp(distance*.18,32,130)});
    stagger+=70;
  }
  return Boolean(state.active.length||state.pending.length);
}

export function mailFrame(state,anchor,now=Date.now(),reduced=false){
  const letters=[],glows=new Map();
  const glow=(endpoint,point,strength)=>{
    const key=session(endpoint),old=glows.get(key);
    if(point&&strength>0&&(!old||old.strength<strength))glows.set(key,{...point,key,strength});
  };
  for(const f of state.active){
    const age=now-f.at,from=anchor(f.event.from),to=anchor(f.event.to);
    if(age<0||!from||!to)continue;
    const arrival=MAIL.launch+f.duration;
    glow(f.event.from,from,clamp(1-age/MAIL.glow,0,1));
    if(age>=arrival)glow(f.event.to,to,clamp(1-(age-arrival)/MAIL.glow,0,1));
    if(age>=arrival)continue;
    const p=clamp((age-MAIL.launch)/f.duration,0,1),t=p*p*(3-2*p);
    // Reduced motion retains the delivery cue, without traversing the screen.
    const point=reduced?(p<.5?from:to):{x:f.from.x+(to.x-f.from.x)*t,y:f.from.y+(to.y-f.from.y)*t-4*f.arc*t*(1-t)};
    letters.push({id:f.event.id,...point,p,opacity:reduced?Math.abs(p-.5)*1.6+.2:1});
  }
  return {letters,glows:[...glows.values()]};
}

function glowArt(g,s){
  const alpha=n=>Math.round(n*g.strength).toString(16).padStart(2,'0');
  const w=(g.w+22)*s,h=(g.h+20)*s;
  const art=div().id(`mail-glow-${g.key}`).absolute().left(g.x*s-w/2).top(g.y*s-h/2).w(w).h(h);
  for(const [spread,opacity] of [[8,18],[4,30],[0,48]])art.child(div().absolute().left(-spread*s).top(-spread*s)
    .w(w+spread*s*2).h(h+spread*s*2).rounded_full().bg(g.color+alpha(opacity)));
  return art;
}

export function mailArt(state,owner,now=Date.now(),reduced=false){
  const root=div().id('mail-layer').absolute().left(0).top(0).w_full().h_full();
  const s=owner.battleCamera.zoom,frame=mailFrame(state,e=>mailAnchor(owner,e),now,reduced);
  const size=16*clamp(Math.round(s*2),1,3);
  for(const g of frame.glows)root.child(glowArt(g,s));
  for(const l of frame.letters)root.child(image('mods/companion/icons/mail.png').id(`mail-letter-${l.id}`)
    .absolute().left(Math.round(l.x*s-size/2)).top(Math.round(l.y*s-size/2)).w(size).h(size).opacity(l.opacity));
  return root;
}

class MailLayer extends View {
  init(props,cx){
    this.owner=owners.get(props.key);this.key=props.key;layers.set(this.key,this);
    this.state=mailState();this.closed=false;this.lastText=null;this.reading=false;
    this.watched=viewWatched(this.owner.contextProps?.());
    if(typeof this.owner.stateDir==='function'){
      this.backstop=cx.timer.every(1000,cx=>cx.spawn(cx=>this.refresh(cx)));
      cx.spawn(async cx=>{
        await this.refresh(cx);
        while(!this.closed){
          const dir=`${this.owner.stateDir()}/relays`;
          try{const changed=await watchFolder(dir);if(this.closed)return;
            if(changed.some(p=>[dir,`${dir}/events.json`].includes(p.replace(/\/$/,''))))await this.refresh(cx);
          }catch{return;}// Missing directory: the lightweight backup read still works.
        }
      });
    }
  }
  watching(cx){
    const watched=viewWatched(this.owner.contextProps?.());
    if(watched!==this.watched){
      this.watched=watched;this.state=mailState();this.lastText=null;
      this.animation?.cancel();this.animation=null;cx.notify();
    }
    return watched;
  }
  async refresh(cx){
    if(this.closed||this.reading||!this.watching(cx))return;this.reading=true;
    try{
      const text=await readTextFile(`${this.owner.stateDir()}/relays/events.json`);
      if(this.closed||!this.watching(cx)||text===this.lastText)return;
      let events;try{events=JSON.parse(text||'[]');}catch{return;}
      this.lastText=text;
      receiveMail(this.state,events,this.owner.partyMembers());
      if(!this.animation&&(this.state.pending.length||this.state.active.length)){
        this.pulse(cx);
        if(this.state.active.length||this.state.pending.length)this.animation=cx.timer.every(33,cx=>this.pulse(cx));
      }
    }catch{/* Cosmetic feed failures never affect the Hub or message delivery. */}
    finally{this.reading=false;}
  }
  pulse(cx){
    if(this.closed||!this.watching(cx))return;
    const alive=advanceMail(this.state,e=>mailAnchor(this.owner,e));
    cx.notify();
    if(!alive){this.animation?.cancel();this.animation=null;}
  }
  render(){
    return mailArt(this.state,this.owner,Date.now(),shared('companion.interstice.reduced-motion')===true);
  }
  close(){if(this.closed)return;this.closed=true;this.backstop?.cancel();this.animation?.cancel();this.state.pending=[];this.state.active=[];layers.delete(this.key);}
}

export function initMail(owner,cx){owner.battleMailKey=++next;owners.set(next,owner);owner.battleMailView=cx.new(MailLayer,{key:next});}
export function closeMail(owner){layers.get(owner.battleMailKey)?.close();owners.delete(owner.battleMailKey);owner.battleMailView?.release();}
