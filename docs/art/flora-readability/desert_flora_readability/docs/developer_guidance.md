# Integration guidance

## Files and anchors

Load only assets/*.png for runtime use. Each file contains one sprite. PNGs have binary alpha, exact palette colors and tight bounds on all four sides. The last image row contains opaque pixels; do not add an implicit bottom offset. Source-resolution generated images and review montages are not runtime assets.

| Asset | Native pixels | Ground anchor [x,y] | Prior family/slot |
|---|---|---|---|
| silver_agave_compact | 39×36 | [18, 35] | silver_agave_young |
| silver_agave_spread | 82×50 | [37, 49] | silver_agave_developing |
| sunbaked_grass_compact | 29×28 | [14, 27] | sunbaked_grass |
| sunbaked_grass_windswept | 41×32 | [10, 31] | sunbaked_grass |
| dry_brush_forked | 47×48 | [18, 47] | dry_brush |
| dry_brush_windswept | 73×52 | [52, 51] | dry_brush |
| barrel_cactus_round | 56×56 | [27, 55] | barrel_cactus |
| barrel_cactus_leaning | 46×64 | [19, 63] | barrel_cactus |

Draw at `screen_ground - anchor_px × scale`. Preserve the existing instance's world-space ground anchor when changing art; replace its sprite pivot metadata with the new values. Do not retain the old pivot or center the new bounding box. The bottom-row horizontal pivot follows the foot/contact area, which matters for the windswept shrub and grass. Sorting should continue to use ground position, not sprite top or bounding-box center.

Native scale is 1.0. Use nearest filtering and the existing camera/DPR pipeline. At camera zoom 2, each native texel occupies 2 logical screen pixels before device-pixel scaling. Do not mix source-image resolution, asset texels, CSS/logical pixels and physical display pixels. Snap the final projected origin consistently with existing pixel-art rendering, not the world anchor itself.

## Mapping and growth

silver_agave_compact replaces the young agave slot, with a revised 36px native height. silver_agave_spread replaces the developing slot at 50px. These are not interchangeable random variants of the same growth stage. Keep the mature agave slot unchanged until its own revision; do not stretch the 50px sprite into an 80px plant. Existing growth scheduling remains authoritative.

The two grass, brush and barrel sprites are deterministic shape alternatives within their respective families. Select with stable instance IDs, not fresh randomness every frame, zoom change or island resize. Avoid immediate neighbors with identical silhouettes where existing placement capacity allows it. Preserve overall density and clustering rules. Avoid mirrored variants because directional material lighting is baked into the drawing.

This handoff does not change gameplay collision, ecological growth curves, worker scale or landmark placement. Footprint radii in the manifest are proposed decorative support reservations; validate them against the actual ground contact and existing biome placement contract. Retain established landmark anchors and support floors.

## Placement

Grass: low peripheral clumps beside sheltered edges and rock bases; keep readable empty sand between clusters.

Agave: individual low shrubs or sparse groups; reserve enough lateral clearance for the 82px spreading form. Do not stack several wide rosettes on the same anchor.

Dry brush: use the forked form for vertical punctuation and the windswept form near exposed rims. Keep their trunks visible; do not bury them behind groundcover.

Barrel cactus: occasional specimen accents. The 64px leaning form needs its own clearance but is not a landmark. Do not increase cactus frequency because the new silhouette is easier to read.

Keep all foreground flora out of encounter and label readability zones. Apply full-support tests when islands grow or contract; never slide a plant to compensate for an unsupported footprint.

## Lighting and shadows

These are non-emissive base-color sprites with neutral upper-left material shading. Apply the existing day/night lighting once. No bloom, halo, outline glow or additional light source is included. Preserve the rest of the desert illumination system. Ground/contact shadows should come from the renderer at the ground anchor; the PNGs contain no shadow disk or soil patch. Avoid double-darkening dark plum interiors.

## Before/after methodology

references/terrain_swatch.png is a crop of an empty region in the supplied screenshot, resized once for the fixed 640×226 review stage. The crop coordinates and source dimensions are saved in references/composition.json. No old plants were painted out of a screenshot. Before uses actual previous handoff PNGs; after uses these PNGs. All eight anchors and the terrain pixels are identical between versions.

The standard comparison uses native old/new dimensions. Size-matched versions resize only the old sprites to the new heights, using nearest filtering. This is a diagnostic comparison, not a proposed old-asset runtime transform. 200% panels double the entire corresponding 100% image exactly.

## Acceptance

1. Inspect native 100% and exact 200% at bright sand, dark sediment, dusk and night. No filtering blur or alpha fringe.
2. Confirm bottom-row occupancy, transparent exterior and palette membership using tools/validate.py.
3. Swap an existing instance in place: its world anchor and sort order must not change.
4. Confirm new support clearance, especially the wide agave and windswept brush, against actors, rocks and labels.
5. Zoom in/out repeatedly: no variant reselection, texture swimming or size snapping beyond the shared pixel policy.
6. Check agave young/developing transitions without silently replacing the untouched mature slot.
7. Check that increased silhouette mass has not increased population density or obscured large characters.

Offline alpha, palette, dimensions, anchor and exact-zoom checks are included. Final application rendering and runtime integration still require developer verification.
