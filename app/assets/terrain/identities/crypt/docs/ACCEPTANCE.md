# Crypt terrain acceptance

Review this profile after the shared satellite projection and safe-growth pass. File-level asset checks are not proof of live navigation or runtime performance.

## Identity gate

The terrain should read as: A subsided funerary ground of dark grave soil and broken stone lanes, with pale life gathering in sheltered seams.

Required silhouette: low elongated burial shelves with irregular subsidence bays and a broad central stone-soil spine. Required underside: dark earth above fractured funerary stone courses with uneven recessed ledges.

Hide all props, actors, spire and effects; compare against Ashen Cathedral. It must remain structurally distinct rather than relying on recoloring. Reject new mausoleums; checkerboard cemetery; bright cyan floor; cathedral-like pale ribbing.

## Biome-specific checks

- Confirm: Place two or three broken burial bands on a persistent oblique axis; leave generous irregular soil connectors, not regular tomb rows.
- Confirm: Reserve the central spine and encounters, then place bounded subsidence hollows in peripheral bands.
- Confirm: Assign lichen to shaded stone and spectral undergrowth to sheltered soil; fine grave textures remain quiet.

- Enforce the navigation distinction: Filled subsidence is walkable shaded ground. Any open burial void must be explicitly masked nonwalkable; default this pass uses filled hollows. No undead spawns or new rituals implied.
- Check growth against: Reveal outer burial bands around stable central soil connections. Existing markers never slide into evenly spaced rows.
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
