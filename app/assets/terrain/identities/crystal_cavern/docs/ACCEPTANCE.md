# Crystal Cavern terrain acceptance

Review this profile after the shared satellite projection and safe-growth pass. File-level asset checks are not proof of live navigation or runtime performance.

## Identity gate

The terrain should read as: A fractured mineral plate whose crystals grow from a directional seam network.

Required silhouette: angular offset plates with two unequal stepped shoulders and a broad diagonal cleft. Required underside: interlocking blunt amethyst and indigo facets with occasional short prism terminations.

Hide all props, actors, spire and effects; compare against Cave. It must remain structurally distinct rather than relying on recoloring. Reject uniform glitter; every crystal glowing equally; same rounded silhouette as forest.

## Biome-specific checks

- Confirm: Seed a sparse planar fracture graph with two dominant orientations; protect a connected host-rock corridor before opening clefts.
- Confirm: Assign stable plates from fracture cells, bevel only selected edges, and classify mineral seams by graph distance.
- Confirm: Bias crystals toward seam junctions and outward-facing plate margins. Keep broad quiet host-rock zones between growth clusters.

- Enforce the navigation distinction: Fine mineral seams are walkable texture. Only explicitly opened clefts are void obstacles. Never infer collision from bright cyan pixels.
- Check growth against: Reveal peripheral plate cells in parent-connected order; seam coordinates never rotate or shift. Cleft repairs are fixed across extents.
- Confirm each habitat group in the handover uses the existing manifest anchors and has supported, reachable placement where required.

## Required captures

| Capture | Evidence |
|---|---|
| Same seed at small, medium, large; fixed camera zoom | Stable inner features and growing peripheral support, original actor/spire scale |
| Three medium-extent seeds | Related identity with meaningful landform variation |
| Terrain only and grayscale overview | Clear material masses and geology without decorative rescue |
| Side by side with Hearth | Same ground projection and consistent upright scale |
| Support, feature and habitat masks | Visible terrain and navigation agree |
| Busy scene at minimum allowed extent | Clear actors, reachable encounters and enough core capacity |
| Edge sprites on dark/light backgrounds | Correct alpha, no matte rectangles, no clipped hanging details |

Record a grow-shrink-regrow cycle, including a reversal while workers move inward. Missing telemetry must not be interpreted as zero. Test stationary workers, active encounters and waiting workers near all relevant boundary types. Preserve work transfers and central Beacon accounting while visual shrink is delayed.

## Automated geometry checks

Use at least 20 representative seeds, the real maximum ground-actor radius and encounter footprints. Sample the full extent interval densely and every topology event.

1. Earlier land is contained in later land before transient occupancy overlays. Every revealed playable branch connects to the core.
2. Eroded walkable space connects the core to every enabled encounter region. Cosmetic seams and actual holes remain distinct classifications.
3. Feature IDs, repairs, material coordinates and candidates are deterministic after reload and unaffected by unrelated asset additions.
4. Material masks cover supported top terrain consistently. Decoration uses conservative support footprints and declared attachment types.
5. No occupied terrain or required escape corridor disappears early; regrown candidates retain ID, variant and location.
6. Picking, shadows and sprite anchors agree across camera pan and supported zoom levels. No texture swimming or repeated patch seams.

## Runtime review and return

Test overview and normal working zoom, plus integer zooms supported by the app. Reduced motion should remove ambient drift without hiding work state. Compare CPU/GPU time, memory, geometry rebuilds and navigation updates against the same busy-archipelago baseline; this package does not invent a universal frame-time budget.

Return generator/profile versions, selected values, representative seeds, matched captures, the growth recording, geometry results, measured performance difference and unresolved issues. Any new gameplay behavior must be identified separately from the art integration.
