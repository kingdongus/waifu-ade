# Uber mode visuals

The native Hub uses `app/assets/uber`, imported from the November 14 `ui/uber_mode/hearth_uber` handoff. Its manifest and effect profile are retained alongside the runtime artwork. Reference islands, characters, browser controls and concept images are not shipped as game content.

Uber ownership remains per live companion session (`terminal:spawn`), including multiple sessions using the same character. `Awake` still owns the existing caffeinate process. The visual layer never starts or stops power assertions. A disconnected telemetry stream retains the last authoritative membership; rendering visibility and camera culling do not change ownership. The plaque reports held, pending or unavailable from the power manager and disappears immediately when the last source is removed.

`companion_hub::uber::State` supplies monotonic local and global envelopes: 1.4 seconds in, 2 seconds out, retargeted from current strength. Global strength is a Boolean union, never a sum. Lightning is suppressed immediately on release, runs a smooth 1.2-second envelope at six-second intervals, and has at most two placements behind the terrain. Suspended rendering does not advance the animation clock or replay missed events.

Ground spill, sigil and core share one clipped texture. Coverage follows the currently displayed terrain's projected polygon, including concave edges and pending terrain generations. The effect uses each rendered frame's actual feet; its reference dimensions scale with character canvas size (128px reference). Arcs sit behind the character; a cached alpha-derived crimson rim preserves the original sprite interior. Rising particles precede labels. Screen-space bottom light stays in the bottom 18% above the toolbar, with menus, controls and the Awake plaque above it. These effects are unlit so world exposure cannot obscure the HUD or turn coverage masks white.

There are at most eight visible aura groups, prioritized by current Awake target and stable session order, with 18 particles maximum per source and 48 overall including twelve edge embers. Particle positions are deterministic functions of source ID and time. Clipped ground images are cached by source/coverage, evicted offscreen and explicitly released from the GPU atlas when replaced; rim images use the existing bounded sprite cache. Scanline polygon intersections avoid testing every polygon edge for every effect pixel.

The Awake plaque uses the supplied panel/seam with 16px source and 8 logical-pixel destination slices, live wrapping text and a 40px icon. It remains above the toolbar, beside camera controls when space allows and stacked at narrow widths. Click, Enter and Space center the retained source; repeated activation cycles in stable order. It has an accessible destination name and ivory keyboard focus border. OS/app reduced motion gives immediate, static sigils, arcs, plaque and bottom light, with no lightning or traveling particles.

## Validation

Pure tests cover multiple-source aggregation, interrupted release/re-entry, immediate reduced-motion state, long resume gaps and clipping of concave ground/void. `scripts/smoke-hearth.py uber-*` captures actual native frames and checks source count, gain, aura/particle caps, truthful assertion status, release, target cycling, offscreen persistence and disconnected telemetry. Native fixtures are isolated from live companion sessions; pending/unavailable UI fixtures are selftest-only and leave power policy unchanged.

Remaining manual platform checks: an actual physical sleep/wake cycle, screen-reader narration, high-contrast accessibility appearance and 200% OS text scaling. Native render preparation timing is not a GPU frame-time measurement.

Verified November 14: three pure tests and sixteen final native scenarios passed (single/Cthuga, 600px/430px/long name, keyboard, re-entry, pending/unavailable, remove one, disconnect, offscreen, pan, reduced, crowded and release). Native screenshots and frame records: `/tmp/uber-final`. The 18-source case stayed within the eight-aura / 48-particle budgets. Prior final-capture Hub preparation averaged 0.16ms in the initial crowded run; this excludes retained child rendering and GPU work and is not a full-frame performance claim.

While anyone is in Ubermode, the sky beam over the Beacon (see `RUST-HEARTH-V2.md`, "Sky beam") and the light it casts on the Hearth are red instead of teal.
