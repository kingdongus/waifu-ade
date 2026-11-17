// Cosmetic activity episodes. Never derive successful work from idle, tool
// results, or elapsed time. The harness must explicitly report a turn outcome.
export type EpisodeState = "working" | "waiting" | "needs_input" | "blocked" | "succeeded" | "failed" | "cancelled" | "unknown";
export interface EpisodeSignal {
  id?: string;
  state: EpisodeState;
  at?: number;
  cue?: { id: string; kind: "tool_error" };
}
export interface Episode {
  id: string;
  started: number;
  updated: number;
  state: EpisodeState;
  cue?: { id: string; kind: "tool_error"; ts: number };
}
export interface EpisodeFeed {
  spawn: string;
  episodes: Episode[];
}
export const finalEpisode = (state: EpisodeState) => ["succeeded", "failed", "cancelled", "unknown"].includes(state);

/** Pure reducer, serialized by the store. A prompt's ID is the stable episode
 * ID; queued messages never start an episode. Terminal/spawn scope lives in
 * the containing file. Repeated hooks cannot reopen or re-award an episode. */
export function reduceEpisode(feed: EpisodeFeed | null, spawn: string, signal: EpisodeSignal, now: number, started = now): EpisodeFeed {
  const episodes = feed?.spawn === spawn ? feed.episodes.map((e) => ({ ...e })) : [];
  const id = signal.id ?? episodes.at(-1)?.id;
  if (!id) return { spawn, episodes };
  let ep = episodes.find((e) => e.id === id);
  if (ep && finalEpisode(ep.state)) return { spawn, episodes };
  if (!ep) {
    // A delayed callback for an older prompt must not replace the running one.
    if (episodes.at(-1) && started < episodes.at(-1)!.started) return { spawn, episodes };
    const previous = episodes.at(-1);
    if (previous && !finalEpisode(previous.state)) {
      previous.state = "unknown";
      previous.updated = now;
    }
    ep = { id, started, updated: now, state: signal.state };
    episodes.push(ep);
  } else if (now >= ep.updated && ep.state !== signal.state) {
    ep.state = signal.state;
    ep.updated = now;
  }
  if (signal.cue && signal.cue.id !== ep.cue?.id) ep.cue = { ...signal.cue, ts: now };
  return { spawn, episodes: episodes.slice(-16) };
}
