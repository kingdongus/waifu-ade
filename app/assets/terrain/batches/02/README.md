# Floating Island Terrain — Batch 02 (Cave, Ancient Ruins, Cyberpunk City)

**Native 16×16 tiles, ready for import.** Follows the same categories, bit assignments, atlas layout, and draw-order conventions as `Floating Island Terrain Core V1` (Hearth/Desert/Crystal Cavern). This batch introduces **three new materials**, not a new rendering architecture.

## Contents

Each biome folder has **71 individual RGBA PNGs**:
- `ground/ground_00..07.png`: 8 seamless opaque base variants. Tile edges share a base colour; variation is deliberately low contrast.
- `island_outline/corners_00..15.png`: 16 four-corner *top surface* occupancy masks.
- `transition/`: 15 secondary-material overlays (N/E/S/W; NW/NE/SW/SE; four inverse corners; full; flecks; cracks).
- `cliff/`: 4 repeatable side-wall materials, plus lip, base, crack and detail tiles.
- `decals/`: 8 transparent ground details.
- `paths/adj_00..15.png`: **optional extra** 4-neighbor path overlays, using the same path mask convention as Hearth paving.

Every group includes a packed 16-pixel-grid atlas in `atlases/`; each biome has `manifest.json` mapping filenames to atlas coordinates and alpha classification.

## Renderer contract

**Marching-squares island top bits:** top-left=1, top-right=2, bottom-right=4, bottom-left=8. Sample the *same* island raster mask at grid corners and use `island_outline/corners_XX.png`; fully interior areas use ground tile variants. Do not apply the outline as a mask to trees/buildings.

**Path adjacency bits:** north=1, east=2, south=4, west=8. `adj_05.png` connects N+S; `adj_10.png` connects E+W; `adj_15.png` is a four-way intersection. `paths/` overlays sit above ground but below sprites. They are optional for the island material renderer and can be replaced with existing paving rules.

**Layer order:** void → textured island underside clipped to island side-wall polygon → ground/outline mask → material transitions/path overlays → decals → shadows → world sprites → particles → UI.

**Image pipeline:** Use nearest-neighbor, integer-pixel snapping at your logical render resolution, straight-alpha RGBA, and uniform scale. Avoid independently stretching width/height, and preserve ground/contact anchors. UI text should remain crisp at native UI resolution.

## What changes visually

- Cave: damp charcoal limestone, weathered slate faces, gray-green mineral deposits and understated cool glints.
- Ancient Ruins: aged mossy stone, earth and eroded marble, ancient masonry paths and scattered vegetal growth.
- Cyberpunk City: dark steel-gray urban tiles, reinforced cliff structure, faint cyan/magenta technology accents, modular industrial paths.

## Validation

The `PREVIEWS/VALIDATION_THREE_BIOMES_x2.png` file uses a single raster island renderer to demonstrate all three materials together. Existing foliage from previously generated packs appears **only in the preview**; it is not copied into the runtime terrain files. These previews are not a substitute for testing at actual app zoom and clipping.

## Known limitations

This kit offers small directional transition sets rather than a full Wang-47 autotile library, and does not include geometry-specific underside tip caps, full-sized detailed building-scale structures, or authored collision shapes. The app is responsible for island outline generation and side-wall clipping; sprites should not be clipped by the terrain's top mask.
