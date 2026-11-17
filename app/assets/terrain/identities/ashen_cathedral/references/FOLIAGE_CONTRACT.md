# Foliage asset remaster v2 — integration guide

## What changed
- **280 sprites, 14 biomes**, including forest. No image was resized. Original width and height retained; both divisible by 16.
- For ground objects, translated original non-transparent pixels down to meet the canvas bottom. **No transparent rows below the visible artwork** (alpha threshold >5). For ceiling fixtures, translated upward to top edge, with `attachment: ceiling`.
- Rebuilt atlases from corrected images. Individual PNG and atlas rectangles are consistent.
- Per-sprite `manifest.json` includes `anchor:[x,y]` and `shadow` size suggestions.

## Placement
Use **bottom-center-ish local anchor** from `manifest.json`, not geometrical center. If world contact point `(wx, wy)` is known, draw sprite at `(wx - anchorX, wy - anchorY)`. Render ellipse shadow *before* the sprite, centered at `(wx,wy)` using suggested `ellipse_width` and `ellipse_height`. For stalactites and ceiling-hanging assets use the top attachment coordinate and never draw a ground shadow.

## Important: island clipping
Inspection of all original PNGs found **no nontransparent pixels contacting the source canvas border**. If trees are cut off on floating islands, the likely culprits are rendering `clip-path`/mask on the island polygon, container `overflow:hidden`, scissor clipping, or allowing an object to be placed so its visual bbox crosses an island edge.

Keep *foot/collision anchor* inside the island, but render upper canopy and branches in an **unclipped scenery overlay**. If actual clipping is intentional, reject placement when full transformed visible bounds cross a safety inset. Child workspace circles should exclude a clearance zone.

## Stability
Keep placement seeds stable. Position integer pixels (or uniform integral scale) and set nearest-neighbor texture filtering for true pixel art.

## Limitations
Bottom alignment does not repair cut-off art inside earlier generated source sheets. Per-sprite shadow width is heuristic and should be tuned for large or oddly shaped objects.
