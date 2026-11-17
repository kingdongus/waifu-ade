# Developer Handoff — Ambient Life V1

## Purpose

Make the existing floating islands feel inhabited **even when every agent is idle**. This system is entirely cosmetic and independent of the agent harness, tasks, quest delegation, combat, reward logic and Beacon wisps.

The deliverable contains six original critters covering three environments: Hearth, Crystal Cavern and Desert. The same behaviour contracts can be reused for the other biomes without new movement code.

## P0 integration

1. Load `manifest.json` and each creature's `sheet_4x3.png` as ordinary RGBA atlases.
2. Each native frame is 16×16 or 32×32, as specified per species. The atlas has 4 columns and 3 rows; see `rowOrder` and `animations` in the manifest.
3. Place critters using **environmental spawn tags** (see examples). Use an island-ID-stable random seed. Critters should not teleport to different locations on every application render.
4. Implement the three behaviours: **wanderer, percher and drifter**. These may share a simple `idle → move / signature → idle` controller with different movement geometry.
5. Use frame durations in the manifest, and separate world translation from sprite frame animation. Subpixel motion is fine internally, but render pixel-aligned when zoom allows.
6. Place in an ambient world layer: above ground and shadows, behind character labels, quest markers, building buttons and combat VFX.
7. Do not create hit targets or collision bodies for critters. Make them pointer-transparent.
8. Suspend updates for offscreen islands and apply a reduced-motion mode where critters become nearly static.

## Spawn density and visual priority

Start with **at most 1–3 ambient critters per ordinary island**, of which at most two are actively moving. The Hearth may support a few more because it is larger. Do not spawn them simply because another agent starts work; population should be seeded from the island's environment, available space, and selected biome.

Avoid: workspace names, character nameplates, mini-map controls, menu interaction targets, combat zones, the Beacon, clickable buildings, and densely decorated foliage.

Combat and attention indicators win any visual-priority conflict. During busy encounters, reduce nearby ambient movement rather than trying to compete with it.

At distant overview zoom, remove tiny flying critters first and reduce animation updates for everything else. Do not scale tiny critters up to compensate; that would make them disproportionate to the characters.

## Anchor placement

Read `anchor` for each species. The position given to the render system represents that point in local sprite coordinates:

```
screenX = round((worldX - cameraX) * zoom - anchorX * zoom)
screenY = round((worldY - cameraY) * zoom - anchorY * zoom)
```

For grounded creatures, align the world position with terrain. For airborne moths, use a **hover-point anchor**, not a ground anchor; its vertical bob is part of the sprite frames. No ambient shadow is necessary beneath floating creatures. For the Sparrow, a perch point is at its feet.

Horizontal mirroring is permitted for a critter moving left. Keep the logical anchor aligned (if mirroring, mirror sprite around the anchor or adjust its drawing offset correctly). Do not use nonuniform scaling.

## Environmental interaction tags

A composition algorithm can add tags to existing foliage or scene geometry. Example:

- Hearth Cat: `warm_spot`, `bench`, `building_door`, `ground`.
- Hearth Sparrow: `perch`, `roof_edge`, `tree_branch`.
- Crystal Beetle: `crystal_base`, `rock`, `ground`.
- Luminous Moth: `crystal_tip`, `flower`, `hover`.
- Desert Lizard: `rock`, `shade`, `ground`.
- Dung Beetle: `sandy_path`, `ground`.

If none are available, use a safe, empty local position on the island. Do not break rendering if a preferred point is missing.

## Simple, authentic behavioural loops

**Wanderer:** rest 3–8 s; choose a point roughly 8–36 world pixels away; travel for a short period (typically 5–14 world pixels/s), pause, sometimes play its signature. Keep it inside the island's allowed area. Do not use straight-line trips across the whole island.

**Percher:** select a perch point; stay 8–24 s with idle frames. Occasionally take off and reappear/land at a nearby valid perch. Keep routes short and sparse.

**Drifter:** center on a hover point; gently oscillate within an 8–24 px local area. Occasionally land / fold wings. No high-frequency wandering.

Use separate per-species animation frame timing from the manifest. Randomized long pauses are important: constantly moving sprites look mechanical.

## Avoid false operational meaning

These critters must **never** be interpreted as:

- Agents currently doing work
- Quest progress indicators
- Combat enemies
- New-message notifications
- User attention requests
- Completion wisps headed to the Hearth

In particular, the luminous moth has a coloured body but no glowing halo or wisp trail, so its shape remains distinct from work-completion effects.

## MVP acceptance tests

- Hearth has a sleeping/stretching cat and a sparrow that hops/perches; both remain visible when there is zero active agent work.
- Crystal Cavern supports a crawling beetle and hovering moth without interfering with crystal foliage or character click targets.
- Desert shows a lizard darting briefly and a beetle pushing a ball; they do not leave the island mask.
- Switching camera or reopening the scene does not randomize every creature's starting position.
- At normal overview zoom, ambient motion is subtle enough that status indicators remain the primary attention cues.
- Frame animation remains crisp and correctly aligned at supported zoom levels.
- Reduced-motion option pauses translation and uses static frames or slow blink-like loops.
- 6 atlases, 18 strips, 72 individual frames are correctly imported with true transparency.

## Next-phase art opportunities (not required for V1)

After validating the movement system: leaf-fall particles, occasional flocks, seasonal critter variations, more species in the remaining biomes. Keep this scoped to ambience rather than new gameplay or agent-state semantics.
