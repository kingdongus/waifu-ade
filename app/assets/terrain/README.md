# Floating Island Terrain — Core Materials V1

Pixel tile materials for the shared floating-island renderer: **14 authored
themes**, including the Hearth and 13 project biomes. The first three packs are
joined by Cave, Ancient Ruins, Cyberpunk City, Abyssal Seafloor, Ashen Cathedral,
Clockwork Garden, Crypt, Dreamscape, Flesh Garden, Poison Swamp and Volcano.

## Rust integration

`materials.json` maps biome IDs to folders and defines the shared terrain pixel
size (2 world units). The app composes these tiles into deterministic cached
rasters, keeping world geometry and hit testing independent. Forest currently
uses the Hearth-derived fallback with its existing forest palette.

The Hearth's radial path masks use `paving/full` textures on the same pixel grid,
with irregular shoulders and the supplied ring plaza. Textures never rotate with
the paths. The adjacency road set is retained for future authored tile layouts.
Detailed buildings, foliage and characters are drawn separately above terrain.

`cargo run --manifest-path app/Cargo.toml -p companion-hub --example terrain-preview -- /tmp/terrain-preview`
exports ground-only images from the actual compositor. Native app validation is
available through `scripts/smoke-hearth.py terrain-overview` after building the
app with its `selftest` feature. See `app/PROGRESS.md` for the rendering/cache design.

## Runtime assets

- **Tile unit:** exactly 16 × 16 pixels for every individual tile.
- **Individual tile PNGs:** straight-alpha RGBA. Ground and cliff materials are opaque by design; edges, transitions, roads and decals may contain transparent pixels.
- **Atlases:** tightly packed on a 16-pixel grid, with no decorative labels or internal gutters. Atlases and individual PNGs are pixel-identical.
- **Interpolation:** nearest-neighbor only. Scale uniformly; never independently squeeze X/Y.
- **World coordinates:** use integer pixel positions in the logical render buffer, and keep UI labels in their own high-resolution layer.
- **Art direction:** deliberately low-contrast terrain under higher-detail character/building/foliage sprites. Tiny ground textures should not compete with the workspaces.

## Directory layout

- `Hearth`, `Desert`, `Crystal_Cavern` each contain five material groups:
  - `ground/`: 8 base ground tiles, fully opaque. These can be mixed with deterministic noise for a gentle repeating texture.
  - `island_outline/`: 16 four-corner marching-square **surface-to-void** tiles, indexed 00–15.
  - `transition/`: 15 transparent overlays from ground to a secondary material, including directional sides, inside/outside corners, a solid fill, flecks and cracks.
  - `cliff/`: 4 repeatable face tiles plus lip/base/crack/detail. Use the island's **side wall geometry** as a clip mask for these materials.
  - `decals/`: 8 small transparent ground details; scatter sparingly and deterministically.
- `Hearth/paving/`:
  - `roads/adj_00..15.png`: four-neighbor connected path overlays.
  - `full/full_00..03.png`: general stone plaza paving textures.
  - `plaza_prefab_7x7.png`: ready-made **112 × 112** ringed Beacon plaza, with an exact 7×7 individual-tile decomposition in `plaza_7x7/`.
  - `paving_atlas.png` and `manifest.json`.
- The eleven additional biome folders use the same five material groups, plus
  optional `paths/adj_00..15.png` overlays. These path tiles are retained for
  future layouts; importing them does not add paths between workspaces.
- `batches/02` and `batches/03` retain the art team's import notes and QA reports.

The source pack's validation boards, preview images and generation scripts are
not bundled. Runtime PNGs were imported unchanged.

## Island outline: corner mask selection

Use the same four corner occupancy bits across all biomes:

```
       N
    1-----2
 W  |     |  E
    8-----4
       S
```

`mask = (topLeft?1:0) | (topRight?2:0) | (bottomRight?4:0) | (bottomLeft?8:0)`.

For a tile entirely inside an island, draw a `ground/ground_XX.png` variation (or `island_outline/corners_15.png`). For a tile entirely outside, draw nothing. For a partial cell, draw `island_outline/corners_${mask:02d}.png`. Generate occupancy samples from the **same** raster island top mask so adjacent cells agree on shared corners.

These tiles encode top-surface alpha boundaries. They are **not** full island undersides; draw the underside as a separate geometry layer using the cliff materials.

## Hearth roads: 4-connected adjacency bits

```
       N = 1
         |
 W = 8 --+-- E = 2
         |
       S = 4
```

For every road tile, select the sprite with exactly the adjacent road cells marked in the bitmask. Example: `adj_05.png` connects north and south; `adj_10.png` connects west and east; `adj_15.png` is a four-way intersection. Road overlays are transparent over the base ground. Only use `adj_00` for a standalone center tile. Do **not** rotate tiles at arbitrary non-right angles; the adjacency atlas already includes the required orientations.

The supplied 7×7 Beacon plaza is **a prefab**, not a general path tile. Place it at tile-aligned coordinates and use the connected road tiles as approaches.

## Transition tiles

The `transition/` PNGs represent **secondary ground material overlaid on the default ground**. N/E/S/W denote which side contains the secondary material. NW/NE/SW/SE are outer corner pieces; `inner_*` tiles provide inverse corner shapes. For large patches, combine the supplied `secondary_full` tile with edge/corner overlays.

This is a small practical transition kit, not a full 47-tile Wang-set. Nonrectangular large material patches should be assembled with consistent neighbor rules, or generated with an equivalent pixel-art edge mask. QA should specifically check junctions and T-intersections rather than assuming the included small kit covers every possible topology.

## Suggested render order

1. Interstice/background and distant silhouettes
2. Island underside geometry filled with `cliff/` materials
3. Island top using ground + `island_outline` mask
4. Transition tiles + paving overlays
5. Ground decals and baked terrain details
6. Ground contact shadows
7. Existing foliage, buildings, companions and NPCs (ground-anchor sorted)
8. Foreground occlusion/particles
9. UI labels, click zones and overlays (do not pixelate text)

## Integration / acceptance checks

Validate three contrasting biomes **in the same running viewport**:

- **Hearth:** radial paving + ring plaza; correct path connections and no rotated/resampled roads.
- **Desert:** a sand surface with ochre rock cliff; texture varies without grid seams or a smooth vector outline.
- **Crystal Cavern:** purple surface, cyan mineral flecks, and violet cracked cliff face.
- Pan and zoom at 1×, 2× and 3×, verifying nearest-neighbor pixel edges and no shimmering.
- Use island masks that allow tall foliage to extend beyond the logical terrain boundary when appropriate; only clip the terrain, not all children.
- Verify terrain cliff geometry and ground-contact anchors independently. Never infer contact anchors from transparent margins.
- Preserve workspace collision, layout and UI interaction semantics.

## Scope limitations

The sample renders are **offline validation mockups**, not a screenshot of the application's own renderer. They establish artwork and assembly contracts, not proof that the app has integrated them correctly.

These terrain tiles are purpose-built, compact prototypes, so the base ground variation is intentionally subtle and the transition kit is limited. After the Hearth/Desert/Crystal integration passes, it is safer to add biome-specific embellishments and a broader autotile system than to preemptively make all remaining materials.
