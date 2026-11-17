# Cave terrain acceptance

Review this profile after the shared satellite projection and safe-growth pass. File-level asset checks are not proof of live navigation or runtime performance.

## Identity gate

The terrain should read as: A severed limestone chamber floor: broad mineral benches, dry dust and a few sheltered damp hollows.

Required silhouette: elongated offset limestone benches with two large scalloped dissolution cuts. Required underside: heavy stratified limestone faces with recessed cavities; short broken shelves, no complete cave roof.

Hide all props, actors, spire and effects; compare against Crystal Cavern. It must remain structurally distinct rather than relying on recoloring. Reject crystal fields dominating the floor; generic green turf; a roof obscuring workers.

## Biome-specific checks

- Confirm: Use two or three persistent oblique fracture axes to organize limestone benches.
- Confirm: Subtract a few broad dissolution pockets from peripheral shoulders; exclude the core and connected worker shelf.
- Confirm: Classify damp calcite from sheltered pocket distance and mineral dust from exposed flat benches; limit sharp stalagmite fields to side neighborhoods.

- Enforce the navigation distinction: No invisible overhead roof. Respect manifest ground/ceiling attachment and avoid placing ceiling sprites upright on the floor. Dark damp material stays walkable; open dissolution cuts do not.
- Check growth against: Expose outer benches and pocket edges while preserving inner fracture axes. Recession retains the connected bench under actors.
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
