# Developer handoff — Overworld combat visualizer (MVP)

## Intent
The application is an **agentic development environment**. A companion represents a terminal running an agent harness. The overworld presents visual candy; it must not become a separate combat game or interrupt the development workflow. All encounters remain on existing floating islands and continue while the user interacts with normal menus.

## Key decision
**Agent activity, not a quest, owns an encounter.** The optional `questId` only attaches contextual navigation. One agent work episode creates at most one encounter. When a work episode closes, resolve that encounter. Never require a quest wrapper for a direct terminal/harness prompt.

## State machine
`idle → starting → working ↔ waiting/needs_input/blocked → succeeded | failed | cancelled | unknown`

Harness output may only expose partial signals. Normalize the reliable signals; show generic active choreography if details are missing. Do not interpret terminal silence or transition to idle as automatic success.

### Data model
```ts
type AgentEpisode = {
  id: string;
  terminalId: string;
  harnessId: string;
  questId?: string; // optional!
  worktreeId?: string;
  state: 'starting'|'working'|'waiting'|'needs_input'|'blocked'|'succeeded'|'failed'|'cancelled'|'unknown';
  startedAt: number;
};
```

The visualization controller should ingest both **state snapshots** and **idempotent events**. Store encounter identity by `(terminalId, episodeId)`. If the harness supplies no episode ID, the app must establish a stable local episode key when work explicitly begins, not for every tool call.

## Visual mapping
Full event table lives in `event_mapping.json`. In short:
- `episode_started`: enemy spawn with `spawn_rift`, approach/turn toward enemy.
- active reasoning: gentle `charge_glyph` + slow idle bob.
- tool start: optionally queue melee/caster recipe, respecting cooldown. Reading/search can be a quiet inspection with no impact.
- tool result: localized spark (success) or error marker (failure), not an episode win/loss.
- waiting for user: pause attacks, `needs_user_input` above head. Click companion opens that terminal.
- activity resumed: clear waiting/blocked attention marker, keep original episode/enemy and resume animation.
- agent-to-agent message: short `agent_signal`, no chat content over the world.
- succeeded: `enemy_defeat` and `victory_sparkle`; fire existing completion-wisp pipeline **exactly once**, deduped by episode completion ID.
- failed: character stagger/retreat; enemy winner or neutral cleanup. **No Beacon contribution from a failure.**
- cancelled/unknown: `neutral_dissolve`, no victory.

## Overworld positioning
- Render relative to the current island's local plane. Recompute anchors when islands grow/shrink.
- Keep encounter center clear of workspace headers, buttons, nameplates and major foliage.
- Position using pixel anchors (manifest); status icons are above companion head, not at the feet.
- Maintain a bounded safe combat box. Never move an agent sprite outside their workspace/click target.
- Use existing 32×32 character sprites and static enemies. Generic animation recipes are motion transformations, not replacement character art.
- Faces left/right by flipping when appropriate. Do not flip any sprite containing asymmetric labels/text.
- Draw order: island ground → contact shadow → enemy → companion → vfx/world interaction → nameplates → UI.
- Limit enemy footprint to available island space; select smaller compatible enemies rather than distorting pixel art.
- Effects should have `pointer-events: none` (DOM) or be excluded from scene hit-testing (Canvas/WebGL).

## Rendering
- All VFX are 8 horizontal frames, 32×32 or 64×64, in RGBA with no gutters. The atlas has one complete row per effect.
- Sprite frame = `floor((elapsedMs / frame_ms) % 8)` for loops, clamped to 7 for one-shots.
- Anchor origin is in `manifest.json`. For above-head markers, place their specified bottom-center anchor at the character's head point with padding.
- Use nearest-neighbor sampling and avoid nonuniform scaling.
- For background UI or zoomed-out overview: reduce visual density, omit detailed hit overlays, keep just small battle cues and attention markers. Avoid heavy flicker.
- Cap concurrent visual effects per island (e.g., 3 normal/1 strong); merge high-frequency tool calls into a readable action every ~1.0–1.5 sec, never one VFX per token/event.
- Maintain stable deterministic enemy assignment by episode ID + biome. Reconnect should restore the same encounter instead of spawning another.
- Respect reduced-motion. Alternative: one static action icon, enemy static, and unanimated status indicator.

## Enemy 'health' semantics
Do **not** assign visually declining HP based on elapsed time. The battle can loop indefinitely while the agent works. If the harness exposes a credible intermediate milestone, use `milestone_pulse` or a temporary strong hit. The definitive defeat happens only on explicitly confirmed success. A completed *tool call* is not a completed *task*.

## Wisp / Beacon accounting
Use the application's existing completion-wisp event. The combat renderer may request a wisp on success but must not separately mint Beacon progress or double count a quest's completion. A successful direct terminal episode without any quest association should still be eligible under the app's progress-accounting policy.

## MVP acceptance checks
1. A terminal starts working without `questId`; one enemy appears on its current island.
2. Generic ambient combat continues for 20 seconds or 20 minutes without prematurely defeating the enemy.
3. Tool events do not spawn new enemies or spam VFX.
4. An agent requests input; combat pauses and the attention badge opens the terminal when the character is clicked.
5. Tool failure shows a local error but does not end the episode by itself.
6. Explicit success triggers one defeat + exactly one existing completion-wisp emission.
7. Failure/cancel/unknown never emits a success wisp.
8. Two terminals on one island have independent episodes, with effects capped for readability.
9. No battle screen, camera steal, accessibility regression, or clicks blocked by VFX.
10. At 1× and 2× zoom, effects remain crisp and all assets preserve aspect ratios.

## Suggested integration path
1. Implement episode state normalization and a stable terminal→episode mapping.
2. Create a lightweight per-island `EncounterVisualController` consuming snapshots/events.
3. Import `manifest.json` and one 32px or 64px effect; validate anchor placement and frame timing.
4. Add `animation_recipes.json` to drive short moves on existing walking sprites.
5. Add attention markers and success/failure resolution.
6. Confirm concurrent islands, app idle, reconnection and reduced-motion behaviour.
