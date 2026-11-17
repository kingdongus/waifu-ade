# Clockwork Garden terrain acceptance

Review this profile after the shared satellite projection and safe-growth pass. File-level asset checks are not proof of live navigation or runtime performance.

## Identity gate

The terrain should read as: An oxidized mechanical garden growing through broken sector plates, where soil and verdigris interrupt old precision.

Required silhouette: offset incomplete sector shelves linked by broad straight plates; visibly broken symmetry, never a whole gear. Required underside: stacked dark iron ribs and tarnished brass ledges with a few fixed mechanical supports.

Hide all props, actors, spire and effects; compare against Cyberpunk City. It must remain structurally distinct rather than relying on recoloring. Reject a circular cog island; golden floor everywhere; moving machinery under workers; cyberpunk neon.

## Biome-specific checks

- Confirm: Choose two offset historical mechanism centers; construct incomplete sector plates and straight joining supports around a protected core.
- Confirm: Remove contiguous peripheral sectors to break symmetry; never rotate supported terrain at runtime.
- Confirm: Place loam in stable gaps and verdigris along damp seams; botanical mechanical growth follows substrate islands rather than every gear tooth.

- Enforce the navigation distinction: All supported plates and soil are stable walkable ground. Gear holes are void exclusions only if visibly open. No rotating navigation surfaces or worker conveyor behavior.
- Check growth against: Expose additional incomplete sectors through fixed supports. Centers, plate angles and plant anchors do not move during growth.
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
