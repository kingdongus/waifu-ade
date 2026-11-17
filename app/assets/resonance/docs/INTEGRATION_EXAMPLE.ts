/** Renderer-agnostic placement and event logic for Resonance Spires. */
export type Point = { x: number; y: number };
export type SpireAsset = {
  id: string;
  base: string;
  emission_mask: string;
  colour: string;
  size: [number, number];
  ground_anchor: [number, number];
  wisp_origin: [number, number];
};

/** `islandOrigin` is a stable logical origin; never use a newly computed polygon bounding-box midpoint. */
export function placeSpire(islandOrigin: Point, spire: SpireAsset) {
  const [anchorX, anchorY] = spire.ground_anchor;
  const topLeft = { x: islandOrigin.x - anchorX, y: islandOrigin.y - anchorY };
  const [emitX, emitY] = spire.wisp_origin;
  return {
    topLeft,
    ground: islandOrigin,
    wispOrigin: { x: topLeft.x + emitX, y: topLeft.y + emitY },
  };
}

export type SpireVisualState = 'idle' | 'active' | 'charging' | 'release' | 'cooldown';
export type AgentEpisodeEvent = {
  episodeId: string;
  islandId: string;
  type: 'work_started' | 'work_paused' | 'work_resumed' | 'success' | 'failure' | 'cancelled';
};

export class SpireVisualController {
  /** Deduplicate visual acknowledgments by episode, not quest. Server-side accounting remains authoritative. */
  private seenSuccess = new Set<string>();
  private activeEpisodesByIsland = new Map<string, Set<string>>();
  onEvent(e: AgentEpisodeEvent): { islandId: string; animation: SpireVisualState; emitWisp: boolean } | undefined {
    let active = this.activeEpisodesByIsland.get(e.islandId);
    if (!active) this.activeEpisodesByIsland.set(e.islandId, (active = new Set()));

    if (e.type === 'work_started' || e.type === 'work_resumed') {
      active.add(e.episodeId);
      return { islandId: e.islandId, animation: 'active', emitWisp: false };
    }
    if (e.type === 'work_paused') {
      active.delete(e.episodeId);
      return { islandId: e.islandId, animation: active.size ? 'active' : 'idle', emitWisp: false };
    }
    active.delete(e.episodeId);
    if (e.type === 'success') {
      if (this.seenSuccess.has(e.episodeId)) return;
      this.seenSuccess.add(e.episodeId);
      // Play charge -> release -> cooldown at runtime; emit the existing wisp at release.
      return { islandId: e.islandId, animation: 'charging', emitWisp: true };
    }
    return { islandId: e.islandId, animation: active.size ? 'active' : 'idle', emitWisp: false };
  }
}
