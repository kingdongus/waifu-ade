# Developer guidance

## Separate size from presence

Maintain two independent inputs: normalized shell demand and explicit island presence. Zero work means zero optional shell, not zero island. Do not infer disappearance from an idle worker count. Presence comes from the existing satellite lifecycle (for example removal, archival or eligibility), with application semantics remaining authoritative.

Suggested states: Absent → Emerging → Present → Retiring → Absent. Present may grow or contract without restarting emergence. If presence returns during retirement, reverse from current coverage/opacity; do not respawn props, reset the seed or restart from black. If demand reverses during size motion, retarget from the current displayed extent. The Rust reference covers size stabilization only; presence and reversible coverage are engine integration work.

## Protected support core

Build the minimum island from the union of central beacon/encounter reservations and all persistent landmark support footprints, plus a margin for contact shadows, root feet and edge readability. An arch may require multiple separated support islands connected by safe terrain; do not reduce it to one anchor dot. Read the existing prop footprint metadata and validate it against production art/collision needs. These are decorative support reservations, not automatic navigation colliders.

The example samples landmark footprints and uses a convex hull for a conservative supported core. This is deliberately simple: production may preserve concavities with an SDF union or constrained mesh. Ensure the full support footprint lies inside every intermediate surface, not just the start and end. The normal island generator's biome shape, height field and projection remain authoritative.

If requested size falls below the protected floor, clamp the terrain extent. Do not move or scale a landmark to satisfy demand. Do not delete an established landmark as an incidental consequence of low activity. Retiring the whole island may fade the landmark at its original anchor, with terrain support retained until it is gone.

Reservations from combat actors, paths, interactive props and encounters may temporarily enlarge the core or block contraction. Reuse the authoritative gameplay system. If safe shrinking is impossible, hold the current footprint until it is safe; weather and ecological detail must not make that decision.

## Stable world coordinates

Store each instance's stable ID, absolute island-local ground anchor, native scale and sprite pivot. Project that anchor using the existing camera transform and draw the sprite from anchor minus pivot. Never multiply the anchor or sprite size by an island-radius factor. Island translation in the world is a separate transform; a moving island carries the whole frame without changing internal anchors.

Key terrain samples, biome noise, material masks, texture coordinates and potential prop candidates to a persistent maximum-domain seed. Changing size reveals or conceals portions of that domain; it does not reroll a smaller island. Freeze already occupied core topology. Boundary resampling must preserve identity or interpolate corresponding vertices; do not triangulate to unrelated random vertices every frame.

The preview contains 96 corresponding boundary samples. Its full extent includes support margin for all displayed mature props, and its core explicitly protects landmarks. Outer-shell interpolation is monotonic at every sample. Existing radius-to-projection logic must not tilt the top plane as the island changes.

## Suppress visual churn

The reference controller uses an 8-second demand filter, 0.1 target bands, a 0.06 target deadband, 4-second candidate dwell, and an additional 20-second shrink grace. Accepted growth moves over 8 seconds; contraction over 12 seconds. These are starting values, not universal gameplay constants. Map actual workload into normalized shell demand using the app's established semantics; do not hardcode one enemy or worker per band.

The Rust controller caps individual simulation steps at 0.25s. Advance with bounded substeps and pause with the world. Do not pass a long background wall-clock gap and expect it to simulate all missed activity. It retargets from the displayed size for positional continuity; velocity continuity is not guaranteed. Use a critically damped or velocity-preserving controller if the final engine needs smoother repeated retargets.

Keep accepted target, current extent and active transition separate. Freeze or postpone contraction while an encounter reservation says it is unsafe. On growth, keep the terrain seed and existing instances, then activate only newly supported peripheral candidates.

## Terrain and ecology ordering

Growth: reserve/support the new domain → resolve terrain coverage → enable noninteractive peripheral detail → reveal eligible ecology at its stable anchor. Fade each instance from zero only when its entire support footprint plus margin is valid. The preview uses a delayed support envelope of 1 second and a 0.10 growth band to soften appearance. Existing landmark opacity does not pulse during growth.

Contraction: choose eligible peripheral retirements → fade those props → release their decorative support → recede terrain. The preview looks 1 second ahead in the contraction curve and fades props before the future surface would no longer support them. Production must recompute support under retargets and interruptions; a time offset alone is not a correctness guarantee.

Gameplay collision and navigation need an explicit policy: never remove traversable support under a live actor because a visual opacity crossed a threshold. Hold shrink, reserve occupied regions, or complete an existing gameplay-approved relocation first. This handoff does not redesign workers or enemies.

## Materialization and retirement

Use stable object/world-space coverage noise or small spatial bands to avoid uniform whole-scene flashing. Keep noise seed and phase stable across reversals. Do not use screen-space random alpha that shimmers when the camera moves. The supplied offline preview uses a gentle terrain fade and perimeter traces, not a production dissolve shader; finer material-specific breakup is optional.

On emergence, resolve enough ground to support each landmark before its visible fade begins. On retirement, fade props before the ground beneath them and retain a small beacon trace last. In the preview the beacon stone opacity is bounded by terrain opacity; only its tiny core/ground glow persists as the final trace. Once absent, release draw resources as appropriate but persist stable identity/seed for reappearance. If the existing island owner already supplies visibility alpha, apply it exactly once; avoid multiplying two full lifecycle fades unintentionally.

## Effects and masks

There are 12 PNGs: for each biome, three registered edge-binding frames and three fragment variants. edge_bind_00–02 share a 49×17 canvas and center pivot; playback in the preview cycles slowly over 3 seconds, gated by transition strength. No continuous binding effect remains when settled. Fragments use 7×7, 9×9 and 11×11 fixed pivot canvases and drift no more than about 10 preview pixels. Their paths turn inward for emergence/growth and outward for contraction/retirement.

Textures contain white RGB with coverage alpha. Tint once from the biome profile and use ordinary alpha blending; no additive glow. Premultiply exactly once if the renderer expects premultiplied textures. Sample the small masks with nearest filtering. Registration borders are intentional for these FX, unlike bottom-anchored cropped scenery sprites. Pivot coordinates live in asset_manifest.json.

Place traces on boundary segments that are actually changing, not all edges. Protect beacon, actor and UI readable regions. Use the shared foreground atmospheric budget and avoid overlapping resonance paths. Cap edge fragments at 12 per island and 48 for the visible world. The preview uses 10 per island. Turn effects off for tiny/offscreen islands; geometry and gameplay state still update correctly.

## Existing systems

Keep base idle illumination present whenever the island exists. Lifecycle does not invent a new light source. Retain biome ecology growth profiles and source sprite pivots. Keep weather, resonance and lifecycle seeds/clocks separate. On disappearance, stop new outbound resonance through the existing transport system and drain or gracefully retire in-flight particles; do not delete committed work events or pulse the hearth twice. The previews do not simulate that transport behavior.

## Accessibility and performance

Reduced motion disables fragment travel and cycling edge traces. Use a slow static opacity transition with fixed anchors, or reveal larger perimeter bands without traveling effects. Never teleport the landmark. Provide an effects-off option that preserves all support and lifecycle semantics. No flashes, camera shake or synchronized full-island breathing.

Batch the tiny masks, pool fragments, share textures and recompute expensive topology only for accepted size changes. Geometry blending and support checks can run independently of particle LOD. At far zoom, prefer a quiet silhouette transition with no tiny traces.

## Acceptance criteria

1. Track landmark world coordinates and native scale through every frame: no change during size transitions.
2. Test full support footprints at intermediate extents, not only anchor inclusion. Include multi-foot arches and giant landmarks.
3. Oscillate demand around thresholds for minutes: no repeated prop respawn, reseeding or beacon pulses.
4. Reverse growth and contraction halfway; no positional jump or unsupported visible prop. Reserve occupied terrain.
5. Reach zero activity: keep the protected core and idle beacon. Only explicit absence retires the island.
6. Interrupt retirement with renewed presence; coverage reverses from its current state and stable IDs survive.
7. Test smallest/largest islands, day/night, camera zoom/pan, hidden islands and giant actors. No UV swimming, projection tilt or double alpha.
8. Check reduced motion/effects off, many-island budgets, weather overlap and resonance drain behavior.

The reference Rust tests and offline geometry/asset checks accompany this package. Live-engine integration and the acceptance scenarios above still require developer verification.
