import { exec, shared, setShared } from "herdr";
import { helper, waifuHome } from "./waifu-home.js";

// Herdr has one JS context per window, but a separate module generation for
// every mod copy. A namespaced global shares plain caches across those copies.
// setShared wakes every mod, so it is reserved for actual changed display data.
const namespace=Symbol.for('herdr-companions.live-data.v1');
const polls=globalThis[namespace]??=new Map();
export async function pollData(key, interval, load, {force=false, revision} = {}) {
  let entry = polls.get(key);
  if (!entry) { entry = {checked:0,success:0,revision,generation:0}; polls.set(key,entry); }
  if (entry.revision !== revision) { entry.revision=revision; force=true; }
  const now=Date.now();
  // Never await another view's task: closing that view cancels its continuation.
  // Cached data is usable meanwhile; a dead owner's lease expires in 30 seconds.
  if (entry.pending && now-entry.checked<30000 && !force) return entry;
  if (!force && !entry.pending && now-entry.checked<=interval) return entry;
  const generation=++entry.generation;
  entry.checked=now;
  entry.pending=true;
  // The published shared snapshot remains visible, but must not be overwritten
  // by an older cached result while a rename, deletion or forced action reloads.
  entry.value=undefined;
  try {
    const value=await load();
    if(entry.generation===generation){entry.value=value;entry.success=Date.now();entry.error=null;}
  } catch(error) { if(entry.generation===generation)entry.error=error; }
  finally { if(entry.generation===generation)entry.pending=false; }
  return entry;
}

export const observeKey=()=>`${waifuHome()}:observe`;
const childrenAt=globalThis[Symbol.for('herdr-companions.children-at.v1')]??=new Map(); // when children rows last arrived, per app home
const publishedAt=globalThis[Symbol.for('herdr-companions.published-at.v1')]??=new Map(); // which observe load was last published
/** Children rows count as fresh for 45 s after they last arrived or were published: two slow polls. */
export function childrenFresh(snapshot,maxAge=45000) {
  return Boolean(snapshot && Date.now()-Math.max(snapshot.ts||0,childrenAt.get(waifuHome())||0)<maxAge);
}
/**
 * One helper process for the quest board, the workspace rows and the
 * companions' children and vitals: every 5 s while a companion works or a
 * quest runs, every 20 s otherwise. Actions and workspace changes force it.
 */
export async function observe(owner,{force=false}={}) {
  const board=shared("companion.quest-board");
  let busy=(board?.quests||[]).some(q=>q.state==="starting"||q.state==="active");
  try { busy||=Boolean(owner?.partyMembers?.().some(m=>m.state==="working"||m.state==="blocked")); } catch { /* a view still setting up: poll at the slow pace */ }
  const r=await pollData(observeKey(),busy?5000:20000,async()=>{
    const result=await exec(helper("companion-observe"),[]);
    if(result.code!==0)throw new Error(result.stderr||"Could not observe companions.");
    return JSON.parse(result.stdout);
  },{force,revision:shared("companion.workspaces.poll")});
  const v=r.value;
  // Publish once per completed load, not on every tick that returns the cached entry.
  if(v&&publishedAt.get(observeKey())!==r.generation){
    publishedAt.set(observeKey(),r.generation);
    if(v.quests&&Array.isArray(v.quests.quests))publishChanged("companion.quest-board",v.quests);
    const trouble=[v.errors?.quests,v.errors?.terminals&&`Herdr listing: ${v.errors.terminals}`,v.errors?.workspaces&&`Workspaces: ${v.errors.workspaces}`].filter(Boolean).join(" · ");
    publishChanged("companion.quest-board.error",trouble);
    if(Array.isArray(v.workspaces))publishChanged("companion.workspaces",v.workspaces);
    if(Array.isArray(v.children)){
      childrenAt.set(waifuHome(),r.success);
      if(JSON.stringify(shared("companion.children")?.rows)!==JSON.stringify(v.children))publishChanged("companion.children",{ts:r.success,rows:v.children});
    }
  } else if(r.error)publishChanged("companion.quest-board.error",String(r.error.message||r.error));
  return r;
}

export function publishChanged(key,value) {
  if (JSON.stringify(shared(key))===JSON.stringify(value)) return false;
  setShared(key,value); return true;
}

export function dataFresh(key,snapshot,maxAge=15000) {
  return Boolean(snapshot && Date.now()-Math.max(snapshot.ts||0,polls.get(key)?.success||0)<maxAge);
}

/** Atomic rename may report a parent directory, or the watch root on overflow. */
export function transcriptChanged(changed,dir,terminal) {
  const key=String(terminal||'').replaceAll('/','__');
  if(!key)return false;
  const paths=new Set([dir,`${dir}/messages`,`${dir}/status`,`${dir}/asks`,
    `${dir}/messages/${key}.jsonl`,`${dir}/status/${key}.json`,`${dir}/asks/${key}.json`]);
  return changed.some(path=>paths.has(path.replace(/\/$/,'')));
}
