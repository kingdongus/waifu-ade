// Which companions have news for you. A companion's turn ends when its status
// file says "done" at a time; it counts as seen once a chat for it was open on
// the shown tab at or after that time. The record is shared by every mod copy
// in the window and kept in the app home, so it survives restarts.
import { focused, readTextFile, window, writeTextFile } from "herdr";
import { waifuHome } from "./waifu-home.js";

const namespace = Symbol.for("herdr-companions.news.v1");
const states = globalThis[namespace] ??= new Map();
function state() {
  const key = waifuHome();
  if (!states.has(key)) states.set(key, { seen: {}, loaded: null, text: null, saving: false, dirty: false });
  return states.get(key);
}
const file = () => `${waifuHome()}/seen.json`;

export function loadSeen() {
  const s = state();
  return s.loaded ??= (async () => {
    try {
      const text = await readTextFile(file());
      if (!text) return;
      // Marks made while the file was being read stay: keep the newer of each.
      for (const [t, r] of Object.entries(JSON.parse(text))) if (!s.seen[t] || s.seen[t].ts < r.ts) s.seen[t] = r;
      s.text = text;
      if (JSON.stringify(s.seen) !== text) { s.dirty = true; void save(s); }
    } catch { /* starts empty */ }
  })();
}

/** Only a companion that is not working or waiting on you can have news. */
export function canHaveNews(state) {
  return state !== "working" && state !== "blocked";
}

/** Writes marks that an earlier save could not; called from the views' ticks. */
export function flushSeen() {
  const s = state();
  if (s.dirty && !s.saving) void save(s);
}

/** When a chat for this companion session was last visibly open, as its status time then (0: never). */
export function seenAt(terminal, spawn) {
  const r = state().seen[terminal];
  return r && r.spawn === spawn ? r.ts : 0;
}

/** A turn that ended at `ts` or earlier counts as seen. */
export function markSeen(terminal, spawn, ts) {
  if (!terminal || !ts || seenAt(terminal, spawn) >= ts) return false;
  const s = state();
  s.seen[terminal] = { spawn, ts };
  s.dirty = true;
  void save(s);
  return true;
}

async function save(s) {
  if (s.saving) return;
  s.saving = true;
  try {
    for (let tries = 0; s.dirty && tries < 3; tries++) {
      s.dirty = false;
      const text = JSON.stringify(s.seen);
      try { await writeTextFile(file(), text, s.text); s.text = text; }
      catch {
        // Another window wrote first: take its entries, keep the newer of each, and write again.
        try {
          const other = await readTextFile(file());
          for (const [t, r] of Object.entries(JSON.parse(other || "{}"))) if (!s.seen[t] || s.seen[t].ts < r.ts) s.seen[t] = r;
          s.text = other;
        } catch { /* unreadable: write over it */ }
        s.dirty = true;
      }
    }
  } finally { s.saving = false; }
}

/** News: the companion's last turn ended (per its status record) after a chat for it was last visibly open. */
export function hasNews(status, terminal, spawn) {
  return Boolean(status && status.status === "done" && (!status.spawn || status.spawn === spawn) && status.ts > seenAt(terminal, spawn));
}

const folded = globalThis[Symbol.for("herdr-companions.folded.v1")] ??= new Set(); // floating chats folded to their title, by resource key
/** The Hub tells which floating chat is folded: a folded chat shows nothing, so it neither sees nor polls. */
export function setFolded(resourceKey, isFolded) {
  if (!resourceKey) return;
  if (isFolded) folded.add(resourceKey); else folded.delete(resourceKey);
}

/** Whether a chat with these props is in view: on the shown tab, and not folded to its title. Unknown counts as shown. */
export function chatShown(props) {
  if (props?.resourceKey && folded.has(props.resourceKey)) return false;
  const f = focused();
  return !f || !props?.tab || f.tab === props.tab;
}

/** Whether anyone can see a view with these props: on the shown tab, in the active window. Animation and polls for the eye pause otherwise. */
export function viewWatched(props) {
  let active = true;
  try { active = window()?.active !== false; } catch { /* no window info: assume watched */ }
  return active && chatShown(props);
}
