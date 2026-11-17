# Ambient Life V2 — Complete Roster / Developer Handoff

## Content

- **30 creatures** across **15 zone pools**: 14 environmental biomes plus the permanent Hearth hub.
- Two ambient inhabitants per zone. The original six V1 sprites (Hearth, Crystal Cavern, Desert) have been preserved **byte-for-byte at the pixel level**.
- Every creature has a **4×3 transparent RGBA atlas**, row order **idle, move, signature**, with **4 frames per row**.
- Frame size is **16×16** or **32×32** as specified in manifest.json. No gutters.
- A matching strip and 12 individual PNGs are included for each creature.
- No baked shadows, no quest/combat coupling, native pixel art / nearest-neighbor sampling.

## Renderer implementation

1. Load `manifest.json`. Group entries by `biome`; the Hearth uses `hearth`, the forest uses `forest`.
2. Use `sheet`, `frameSize`, `animations` and `anchor` directly. The atlas is four columns × three rows; `sx = frameIndex * frameSize[0]`, `sy = row * frameSize[1]`.
3. The anchor describes the visual attach position in the sprite's frame (ground or hover center). Do **not** infer foot position from opaque bounds.
4. Mirror a right-facing sprite horizontally for left movement, using transform-level mirroring (no redrawing).
5. Position creatures in island-local coordinates. Use seeded random placement and keep habitat types grounded (`preferred`).
6. Wanderers move small distances, rest for longer than they move. Perchers use attachment points; drifters hover slowly in bounded motion.
7. Trigger signature animations at low, seeded frequencies, unrelated to terminal/harness, work, quests, encounters, and completion wisps.
8. All ambient sprite layers should have `pointer-events: none`, no collision, and remain below the character/nameplate/UI layers.
9. Hide or simplify critters below the readable zoom threshold, pause offscreen animation, support reduced motion, and decrease activity near active combat.
10. Never use an ambient creature as an agent's task-status indicator; status and work events have a separate visual vocabulary.

## Starting density

For islands at ordinary zoom, start with **1–3 visible critters total** (not all permitted instances). Choose species based on habitat availability and deterministic seed. The Hearth can support somewhat more as its area grows. Do not spawn both species repeatedly by default. Suggestion: roughly 55% idle, 35% short movement, 10% occasional signature/rare activity, modulated per species.

## Performance + lifecycle

- Do not run full pathfinding. Wanderers sample a few nearby points respecting island/collision clearance.
- Do not recreate creatures on every React render or live agent update. Stable critter IDs and stable seeds preserve continuity.
- A habitat removed by island resize should safely release or re-home its creatures.
- Avoid animation phase synchronization by assigning stable phase offsets per instance.
- When combat starts, critters may pause, move to shelter, or be culled from the local combat region; critters do not react to individual attacks.
- Do not call completion-wisp effects from this system.

## QA notes

`QA_REPORT.json` validates sprite/frame dimensions and confirms that every atlas crop exactly matches the standalone PNG and strip crop. This guarantees import integrity, **not** that each critter's visual behaviour is perfect for every application zoom. Please test a forest, a cyberpunk island, the Hearth, and an abyssal island at real default zoom.

## All environment keys

The 15 supported zone keys are `hearth`, `forest`, `cave`, `crystal_cavern`, `desert`, `ancient_ruins`, `cyberpunk_city`, `volcano`, `crypt`, `poison_swamp`, `flesh_garden`, `clockwork_garden`, `abyssal_seafloor`, `dreamscape`, `ashen_cathedral`. The Hearth is a special zone pool, not a terrain biome. Do not map both Hearth and Forest to the same species list unless desired explicitly.

## Included code

`examples/ambientLife.ts` is the approved V1 reference controller and renderer, intentionally unchanged; it reads the same atlas format in V2. `examples/biome_spawn_config.json` expands the habitat table to all zone keys.
