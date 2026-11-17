# Ancient Ruins terrain art direction

A broken archaeological terrace where buried geometry interrupts soil and encroaching vegetation.

## Landform and material identity

Use offset rectilinear terrace fragments softened by erosion, with one missing corner and a broad soil connection. Below the playing surface, use weathered limestone foundation courses broken into unequal masses with roots in seams. Large silhouettes and material regions must communicate the biome with all plants, actors and effects hidden.

1. Lay down a persistent rotated coarse terrace grid, then remove contiguous block groups; do not make a checkerboard.
2. Union terrace fragments with broad soil connections around the core; use erosion distance to soften outer grid boundaries.
3. Assign buried soil, exposed slabs and rubble from burial depth and block-break masks. Plants follow cracks and accumulated soil.

The four material roles are:

| Prototype | Material role |
|---|---|
| `weathered_limestone_128.png` | broad worn pale gray limestone paving fragments with sparse joints |
| `buried_earth_128.png` | quiet brown archaeological soil |
| `moss_infill_128.png` | muted moss filling broad stone gaps |
| `rubble_bed_128.png` | low contrast gray limestone chips clustered in soil |

Use broad quiet material masses before medium-scale cracks, banks and ledges. Tiny grains and highlights come last and should disappear harmlessly at overview zoom. Do not distribute decorative flecks evenly over the entire floor.

## Palette and lighting

Terrain target swatches, dark-to-light and accent mix: `#242832`, `#4D5352`, `#7B8174`, `#ACAB92`, `#5B654B`, `#374B43`, `#6E5D4D`, `#88A395`.

These extend the existing biome identity; they are not a replacement palette for the flora or a claim that the generated images use an exact indexed palette. Keep surface material contrast lower than actors and the existing spire. Use the shared upper-left scene lighting, darker side faces and a few readable upper lips. Avoid a heavy whole-island dark overlay to create mood.

The existing biome spire color is `#7FC9BC`. Retain its authored sprite, emission mask and event behavior. Any spire in the concept is illustrative. Terrain accents and ambient light must not imitate work-completion transfers or wash out worker status.

## Ecology and composition

| Existing asset identifiers | Placement |
|---|---|
| `01_ancient_column.png`, `02_ivy_ruined_wall.png`, `03_mossy_stone_arch.png`, `04_broken_limestone_pillar.png`, `06_buried_stone_face.png`, `07_ivy_slab.png`, `08_stone_block_cluster.png`, `12_fallen_masonry.png`, `13_ruined_mossy_pedestal.png`, `15_carved_stone_disc.png`, `16_mossy_rubble.png`, `17_ivy_pillar.png`, `18_marble_statue_head.png`, `20_crumbling_altar.png` | existing ruin props on supported terrace margins; reserve wide sightlines |
| `05_rocky_fern.png`, `09_white_ruin_wildflowers.png`, `10_purple_ruin_heather.png`, `11_ancient_fern.png`, `14_old_tree_roots.png`, `19_temple_daisies.png` | soil pockets and masonry cracks, not uniformly on intact slabs |

Keep an irregular open clearing at the fixed local spire origin, connected to generous worker and encounter space. Place large silhouettes behind or beside the action. Use a few habitat clusters separated by open ground, rather than one uniform scatter. Preserve the existing fauna's behavior and species-specific support rules.

## Growth composition

Reveal peripheral terrace fragments via rooted soil connections; never slide the grid or rerandomize missing blocks.

- Small: one readable characteristic landform and a compact material contrast; omit oversized decoration when it cannot fit.
- Medium: reveal the primary feature sequence and two or three habitat neighborhoods around the core.
- Large: add peripheral structure and secondary habitat pockets; retain the same inner landmarks and material coordinates.

The [concept](../art/identity_concept.png) is an art reference. Its three studies may change object scale or proportion; do not derive a growth algorithm or asset scale from them. Runtime growth reveals fixed coordinates and keeps the original spire size.

## Distinction and exclusions

Compare against Crypt in a neutral silhouette view and with decoration hidden. Ancient Ruins should be identifiable through its own large forms and material organization before palette is considered.

Avoid new intact temples; regular chessboard tiles; crypt tomb rows; ornate central plaza. Existing ruin or mechanism props remain scenery; they do not authorize new functional buildings. Use the geometry and habitat rules, rather than simply tinting the swamp recipe.
