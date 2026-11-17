# Flesh Garden terrain acceptance

Review this profile after the shared satellite projection and safe-growth pass. File-level asset checks are not proof of live navigation or runtime performance.

## Identity gate

The terrain should read as: A surreal living substrate: leathery membranes stretched between pale cartilage shelves, with branching vascular traces.

Required silhouette: lobed asymmetrical organic shelf with broad folds and one pinched recess; clear stable central membrane. Required underside: blunt cartilage ribs and dark fibrous tissue layers, no graphic wounds or detached body parts.

Hide all props, actors, spire and effects; compare against Poison Swamp. It must remain structurally distinct rather than relying on recoloring. Reject gore; animated floor displacement; every surface glossy; red swamp with blood pools.

## Biome-specific checks

- Confirm: Use a persistent branching support graph with broad membrane lobes between branches. Avoid radial symmetry or heartbeat-driven geometry.
- Confirm: Define cartilage near load-bearing graph branches and fibrous membrane between them; vascular traces are a thinner separate graph.
- Confirm: Reserve broad stable worker pads before adding peripheral folds; keep deep creases cosmetic unless explicitly cut out.

- Enforce the navigation distinction: Living ground is stable and walkable. No collision deformation, damage, swallowing or new mechanics. Keep anatomy abstract and botanical; no graphic gore.
- Check growth against: Reveal peripheral membrane lobes and cartilage buttresses without stretching settled props. Ambient pulse is color-only, optional and disabled with reduced motion.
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
