# The Hearth — Ambient Life V1

**Six original, noninteractive, animated overworld critters** for the floating-island agentic development environment.

Each species includes **3 animations × 4 frames**: idle, move, signature. All sprites were authored directly in native pixel grids, not downscaled from concept images. They use RGBA transparency with no baked shadows, scenery, frames, labels or halos.

## Contents

| Biome | Creature | Frame | Signature | Behavior |
|---|---|---:|---|---|
| Hearth | Hearth Cat | 32×32 | Stretch | Wanderer |
| Hearth | Hearth Sparrow | 16×16 | Takeoff | Percher |
| Crystal Cavern | Crystal Beetle | 16×16 | Crystal shimmer | Wanderer |
| Crystal Cavern | Luminous Moth | 16×16 | Land / fold wings | Drifter |
| Desert | Desert Lizard | 16×16 | Tongue flick | Wanderer |
| Desert | Dung Beetle | 16×16 | Roll / strain | Wanderer |

## Standard atlas format

Each `sprites/<id>/sheet_4x3.png` contains **4 columns × 3 rows**, with no padding or gutters. Rows in order:

1. `idle`
2. `move`
3. `signature`

Frames go left to right; 4 per row. All sheet pixels are actual RGBA pixels (alpha 0 is transparent).

At 16×16 the atlas is **64×48**; for the Hearth Cat it's **128×96**.

There are also individual strips (`idle_strip.png`, `move_strip.png`, `signature_strip.png`) and individual frames in `frames/<animation>/00.png` through `03.png`.

A JSON manifest describes native size, frame durations, anchors, preferred environmental tags and suggested limits. No species requires a combat system, quest, agent-harness state or additional game rules.

## Developer resources

- `docs/DEVELOPER_HANDOFF.md`: runtime behaviour requirements, visual density, integration contract, QA criteria.
- `docs/STATE_MACHINE.md`: three behaviour types and state transitions.
- `examples/ambientLife.ts`: TypeScript implementation example for deterministic autonomous movement and rendering.
- `examples/spawn_points.json`: illustrative placement tags and seeded spawn configuration.
- `QA_REPORT.json`: validation of native frames/strips/atlases.
- `previews/SIX_CREATURES_OVERVIEW.png`: enlarged preview (not a runtime asset).
- `previews/*_animation.gif`: animation demonstrations (not runtime assets).

## Rendering essentials

- Nearest-neighbor sampling; never independently stretch X and Y.
- Use the species-defined ground or hover anchor, not the image center or bounding-box bottom.
- Do not collide with or intercept clicking the agents, buildings, quests or combat enemies.
- No baked shadow: draw any ground shadow under the sprite at runtime.
- Critters exist **independently** of quests, harness/agent state, communication, combat and work-completion wisps.

**QA:** 6 atlases, 18 strips and 72 individual PNGs; atlas-to-frame pixel equivalence and alpha checked. Creature footprints are inside the frame bounds at native resolution.
