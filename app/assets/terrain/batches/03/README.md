# Floating Island Terrain — Batch 03 (eight remaining biomes)

Native-resolution, importer-ready 16×16 pixel-art terrain materials for Volcano, Crypt, Poison Swamp, Flesh Garden, Clockwork Garden, Abyssal Seafloor, Dreamscape, and Ashen Cathedral.

This pack uses **exactly the same tile naming, masks, atlas convention and draw order as Terrain Batch 02**, which in turn is compatible with the initial Hearth / Desert / Crystal Cavern terrain pack.

## Inventory

Each biome contains **71 individual RGBA PNG tiles**:
- `ground/ground_00..07.png`: 8 opaque, repeatable textured ground tiles. All four boundary pixel rows/columns share the same base colour, intentionally minimizing tile seams.
- `island_outline/corners_00..15.png`: 16 four-corner occupancy shapes, mask bits TL=1, TR=2, BR=4, BL=8. These are top-surface tile masks only.
- `transition/`: 15 overlays — N/E/S/W, NW/NE/SW/SE, four inverse corners, `secondary_full`, `flecks`, `cracks`.
- `cliff/`: 4 side-wall variations, plus `lip`, `base`, `crack`, `detail`.
- `decals/detail_00..07.png`: 8 low-profile transparent details.
- `paths/adj_00..15.png`: 16 4-neighbour path overlays. Bits N=1, E=2, S=4, W=8.
- `atlases/*`: category atlases with exact pixel rectangles stored in each biome's `manifest.json`.

**Total: 568 individual 16×16 PNGs across eight biomes.**

## Renderer integration

Use the same shared renderer for all biomes. Do not rescale materials non-uniformly or apply bilinear filtering. Render on an integer logical pixel grid where possible.

**Draw order:** global abyss/parallax → clipped floating island cliff faces → island top material (ground + boundary masks) → terrain transitions and roads → low-contrast decals → decorations, shadows, buildings, characters, UI.

**Masking:** do not use the island's surface mask to clip the upper portions of trees, characters, foliage, or buildings. The island-outline 16-mask selection is for the island top only.

**Transition contract:** names indicate the patch where the secondary material is visible, laid over primary ground. `inner_*` are the inverse corners. This is a compact transition starter set, NOT a full Wang-47 terrain-blending system.

**Paths:** overlays have N/E/S/W bits (1/2/4/8); mask 5 = north-south, 10 = east-west, 15 = four-way. Paths sit above ground and below all objects.

**Placement anchors:** terrain cells use top-left anchor (0,0), cell size 16. Environmental prop sprites have their own bottom-centre anchors; terrain tiles do not replace or override those.

**Visual QA:** `PREVIEWS/VALIDATION_EIGHT_BIOMES_x2.png` applies the same tile compositor to all eight. It is a material validation, NOT a polished final island with foliage and buildings.

## Scope

Hearth terrain serves as the forest-like central environment in the existing six-biome renderer. This batch completes the remaining eight requested materials, covering 14 terrain themes in total including Hearth.
