import { shared, setShared } from "herdr";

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
