# Satellite island shape and projection handover

Implement one shared terrain and projection improvement across all 14 satellite biomes. Satellites should sit on the same apparent ground plane as the v2 Hearth, have recognizable natural silhouettes, and retain their identity while growing and shrinking with workload. Preserve the current biome artwork and application behavior during this pass.

This is an implementation brief. The proposed parameters and algorithms below are starting points for a live renderer trial, not measurements of the current Rust code or a validated terrain implementation. Compare results using [the acceptance brief](SATELLITE_TERRAIN_ACCEPTANCE.md).

## Intended visual change

The current satellite reference reads as a nearly upright oval with a regular tapered underside. Its surface appears more top-down than the Hearth, while the vegetation and spire show front faces. The result feels like objects distributed over a generic platform.

The revised islands should read as uneven fragments of land: shallow projected ground, unequal shoulders, sheltered indentations, occasional strong cuts, and broad fractured rock masses beneath. Large shapes should remain convincing with all texture, color and decoration removed.

## Scope and existing contracts

This pass includes ground projection, top outlines, cliff geometry, stable growth, terrain-aware object placement, picking and depth-order corrections needed by those changes. It does not add buildings, redesign all biome art, change workload accounting, or expand combat mechanics. Each satellite retains exactly one existing spire at its stable local origin.

Apply the shared system to all identities in `resonance_spires/manifest.json`: forest, cave, crystal cavern, desert, ancient ruins, cyberpunk city, volcano, crypt, poison swamp, flesh garden, clockwork garden, abyssal seafloor, dreamscape and ashen cathedral. Resolve asset paths through their manifests rather than assuming uniform directory capitalization.

Existing assets remain useful:

- Satellite spires are 48 × 64 RGBA sprites with ground anchor (24, 63), matching emission masks and per-biome `wisp_origin`. Preserve those sprite-local coordinates. The Hearth's five-stage central Beacon is a separate system.
- The foliage remaster provides explicit anchors, shadow suggestions and ground/ceiling attachment types. Preserve those distinctions.
- Existing terrain tiles are 16 × 16 material assets. The grid is a sampling unit; it must not dictate a visibly regular island outline.

Relevant earlier contracts are [the spire handoff](../../resonance_spires/docs/DEVELOPER_HANDOFF.md), [foliage placement guide](../../static/biomes/All_14_Biomes_Foliage_Anchor_Fixed_v2/DEVELOPER_GUIDE.md), and [terrain material guide](../../static/biomes/tiles/README.md). This brief supersedes simple unprojected placement formulas where necessary. Event semantics, sprite anchors and emission-mask alignment remain authoritative.

## Establish one ground projection

First inspect the renderer's current coordinate transforms. Identify whether the top-down appearance comes from terrain geometry, the camera transform, or compression being applied differently to terrain and objects. Do not stack a new compression over an existing one without accounting for it.

Use explicit coordinate spaces: island-local ground coordinates, optional elevation, projected scene pixels, then viewport/UI coordinates. A simple orthographic model with no camera yaw is:

```text
ground = (x, y, z)                  // x right, y toward viewer, z upward
screen_x = island_screen_x + zoom * x
screen_y = island_screen_y + zoom * (depth_scale * y - z)
sprite_top_left = projected_ground_anchor - zoom * sprite_pixel_anchor
```

Apply `depth_scale` to ground positions and terrain geometry, not to upright sprite pixels. Characters, trees, spires and their masks retain their aspect ratios. Camera zoom is uniform. An activity ring representing a ground footprint projects with the ground; an interface button or nameplate does not.

Start by comparing depth-scale probes of 0.55, 0.60 and 0.65 beside the Hearth at equal camera zoom. Select one shared value after review. These are visual calibration probes, not a claim that the supplied Hearth illustration uses an exact physical camera angle. A temporary ground grid and circle are better calibration aids than comparing whole-island bounding boxes, which include cliffs and tall scenery.

Movement, ground shadows, terrain clipping, encounter placement and hit testing must agree about this projection. For flat ground at known `z`, invert the transform as:

```text
x = (screen_x - island_screen_x) / zoom
y = ((screen_y - island_screen_y) / zoom + z) / depth_scale
```

Account for the viewport/camera transform before this inverse. Future height-aware picking needs a surface hit query; do not assume `z = 0` on raised terrain. Keep this iteration's traversable top planar if actual elevation would expand the work substantially. A new projection alone does not require adding elevation gameplay.

Sort upright world objects by their projected ground-contact depth, with explicit rear/foreground layers where necessary. Never sort by sprite center, top edge or current opaque bounds. Apply final pixel snapping consistently at render time; navigation stays in ground coordinates.

## Generate large landforms before edge texture

Use a persistent terrain description per island. A practical starting construction is a protected central land area joined to two to four unequal, offset land lobes, with one or two deliberate inward cuts. Use different lobe lengths and orientations. Avoid mirrored lobes and evenly distributed protrusions.

Support at least three silhouette families in the initial trial:

| Family | Large-scale structure |
|---|---|
| Offset shoulder | Broad main landmass with one projecting shoulder and an opposite recess |
| Bent ridge | An elongated landmass with a change in direction and unequal ends |
| Split shelf | Two connected unequal masses with a pronounced reentrant cut; a generous connecting neck |

These are generator families, not three fixed PNGs. Each must produce varied seeds and support the same gameplay requirements. A circle may be part of the central safety area, but should not dominate the visible final outline.

Unioned signed-distance primitives, a sampled field or a constrained polygon construction are all reasonable implementations. The required result is a coherent connected footprint with a protected center. A single ellipse with high-frequency radial noise is insufficient for the target silhouettes.

Add edge breakup only after the large structure reads clearly. Prefer a few chipped steps and short broken shelves. Avoid sawtooth noise around every vertex. Sample/rasterize on the logical pixel grid, remove duplicate/degenerate vertices, and verify polygon winding and triangulation. Treat pixelated edge appearance separately from the navigable boundary.

Derive the final surface mask, underside boundary and decoration eligibility from the same terrain description. Do not create independent noisy outlines for each layer.

## Give the underside geological structure

Build the underside from a small number of unequal rock masses beneath the top footprint. Begin with roughly three to six masses on ordinary islands, fewer on very small ones. This is a tuning range, not an allocation requirement.

Use broad front/side faces, deep recessed faults and staggered bottom terminations. Some masses end in blunt ledges; others narrow into hanging fragments. Avoid a uniform vertical skirt, a single smooth cone, or two symmetrical points. Large islands can reveal additional peripheral masses without rebuilding the central ones.

The upper rim must connect to the surface above it. Vary hanging depth independently from top-surface depth, within bounds suitable for the graph layout. Do not make the top look more overhead just to expose more playing area. Preserve a readable upper lip and a darker underside, with light direction consistent with the Hearth.

Retain existing biome materials for this pass. Validate geometry in flat neutral values first, then restore the materials. Texture should describe faces rather than hide weak structure.

## Growth must preserve identity

Keep the existing workload-to-size semantics. Adapt that signal to the new terrain representation; do not silently substitute active-worker count, lifetime completions, or a new cumulative progression model. An island may translate as a complete graph node, but its spire remains fixed relative to its local origin.

Store a stable seed, generator version and terrain parameters for each island identity. Use independent deterministic random streams for shape, geology, vegetation and wildlife. Adding a plant variant must not change the island outline. Do not depend on iteration order or an unspecified default hash for persistent identity.

A useful growth model is a threshold over one persistent scalar terrain field: reveal increasingly large connected portions as extent rises. Protect the central safety area independently, and retain the connected component containing the spire. Within a fixed generation version, increasing extent should contain the earlier footprint, and shrinking should reverse that relationship. Validate connectivity and minimum neck width across the full extent range, not only at the smallest and largest samples.

Equivalent implementations are welcome if they preserve these properties. Do not regenerate a fresh random polygon on each size change, recenter the island by its new bounding box, or multiply all decoration coordinates by the current radius. Peripheral terrain should appear around stable inner land.

Smooth the displayed extent to avoid popping. Maintain a continuous extent value and rebuild cached geometry only when needed; optional rebuild thresholds must not cause visible size jumps. Keep the spire, settled plants and stationary workers fixed in island-local coordinates throughout a grow/shrink cycle.

## Stable procedural placement

Generate a persistent pool of candidate ground locations over the island's maximum supported extent. If extent is not bounded in advance, generate candidates lazily in stable spatial cells instead of allocating an unlimited pool. Give each candidate a stable ID, biome role and random priority. Eligibility depends on the current land field, attachment type, support footprint, path clearance and habitat mask. Select density through stable priorities rather than reshuffling accepted candidates.

Use the authored anchor for placement, but test a conservative support footprint for large objects. An anchored tree can still overhang the island with its canopy. Clip terrain to the terrain mask; render upright scenery in the appropriate unclipped object layer. Never clip every island child to the top-surface polygon.

Fade decoration in only after its support region has emerged. Fade it out before support disappears. Use separate appearance/disappearance margins or a short delay to avoid flicker at a moving edge. A faded object returning at the same extent should recover the same identity, location and variant. Animated wildlife may move, but their spawning and despawning should follow stable habitat and safety rules.

Preserve a modest clear area around the spire and connected worker/encounter space. The existing 40–60 ground-unit spire-clearance range is a starting reference; tune it to sprite scale and small-island capacity. The spire remains pass-through and noninteractive. Protect its visual footprint from decoration without turning the entire clearing into an invisible collider.

## Shrink safely around live workers

Terrain disappearance must not leave characters, active encounters or required interactions hanging over the void. Keep a minimum connected usable footprint that accommodates current occupants, including waiting workers. Separate cosmetic shrink timing from authoritative workload state.

Before removing occupied peripheral terrain, route agents inward over still-valid ground. Retain the necessary visible support and navigation until they arrive. If there is no valid route, retain the safe footprint and resolve placement through the application's existing relocation behavior; do not invent silent teleports or delete work entities. Validate at intermediate extents and under rapid growth reversal.

Keep generation deterministic, but allow this occupancy safety constraint to delay visual recession. Do not feed the visual delay back into work accounting or the Hearth Beacon's authoritative workload input. Missing telemetry should not be treated as confirmed zero workload. Preserve the application's existing island fade-in/fade-out lifecycle and attention behavior.

## Leave room for biome identity

The shared generator should accept a biome profile for lobe proportions, erosion/cut character, fault spacing, underside termination, surface material regions and habitat distribution. Avoid hard-coding every biome into one topology with a palette substitution.

For this iteration, exercise those controls with contrasting profiles in desert, crystal cavern and poison swamp. Existing artwork is sufficient. These are early geometry probes: broad eroded shoulders, sharper fractured masses and low irregular shelves respectively. Their final art direction will be developed in later biome-specific passes.

Do not spread the Hearth's violet palette across all satellites. The shared language in this pass is projection, landform quality, depth and placement stability. Each biome keeps its own material identity.

## Implementation sequence and review

1. Audit the existing terrain, camera, picking, navigation and placement transforms. Add debug views for the ground plane, support boundary, spire origin and object anchors.
2. Calibrate projection beside the Hearth with existing sprites. Resolve interaction and shadow alignment before adding more geometry detail.
3. Implement the persistent silhouette families and underside structure in neutral materials. Exercise small, medium and large extents plus a continuous cycle.
4. Apply stable candidate placement and occupancy-safe shrink behavior. Restore biome art and inspect worker readability.
5. Compare three contrasting biomes, then run the acceptance matrix across all 14. Tune the shared defaults before any individual biome repaint.

Cache shape/material work by island identity, generator version, profile and the chosen geometry-update extent. Bound cache storage; do not retain a new mesh for every floating-point extent sampled during animation. Treat navigation updates and ground picking as geometry-dependent work. Keep particles, lights and moving actors out of the static terrain cache. Profile a representative busy archipelago against the current renderer on the same machine; agree a performance budget from that baseline rather than inventing a universal frame-time target.

The return handoff should include the chosen projection value, shape/growth parameter definitions, implementation notes, representative seeds, comparative captures and remaining issues. No new building sprites are required for this iteration.
