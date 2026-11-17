# Forest terrain art direction

An old woodland floor held together by roots, with broad open glades and irregular moss beds.

## Landform and material identity

Use branching root-bound shoulders around an off-center open glade; rounded erosion within an asymmetric branching overall form. Below the playing surface, use unequal earth shelves with thick exposed root buttresses over cool broken stone. Large silhouettes and material regions must communicate the biome with all plants, actors and effects hidden.

1. Seed a broad glade and a rooted branching corridor tree before assigning canopy neighborhoods.
2. Use distance to persistent root splines for worn earth and root exposure; cluster moss in sheltered cells rather than uniform grass noise.
3. Use a low-frequency soil-depth field to reveal stone on outer shoulders. Root splines terminate in supported banks, not across the void.

The four material roles are:

| Prototype | Material role |
|---|---|
| `leaf_litter_loam_128.png` | dark umber loam with a few broad decomposed leaf clusters |
| `moss_mat_128.png` | quiet deep green moss mats with open patches |
| `root_worn_earth_128.png` | packed brown earth with sparse short root fibers |
| `cool_woodland_stone_128.png` | muted gray green stone plates with low contrast fissures |

Use broad quiet material masses before medium-scale cracks, banks and ledges. Tiny grains and highlights come last and should disappear harmlessly at overview zoom. Do not distribute decorative flecks evenly over the entire floor.

## Palette and lighting

Terrain target swatches, dark-to-light and accent mix: `#15201F`, `#293C30`, `#4B6041`, `#849060`, `#594638`, `#7F6750`, `#4E5460`, `#AAC09A`.

These extend the existing biome identity; they are not a replacement palette for the flora or a claim that the generated images use an exact indexed palette. Keep surface material contrast lower than actors and the existing spire. Use the shared upper-left scene lighting, darker side faces and a few readable upper lips. Avoid a heavy whole-island dark overlay to create mood.

The existing biome spire color is `#71C49A`. Retain its authored sprite, emission mask and event behavior. Any spire in the concept is illustrative. Terrain accents and ambient light must not imitate work-completion transfers or wash out worker status.

## Ecology and composition

| Existing asset identifiers | Placement |
|---|---|
| `01_cherry_blossom_tree.png`, `02_golden_autumn_tree.png`, `03_ancient_oak_tree.png`, `04_weeping_willow_tree.png`, `05_dark_pine_tree.png`, `06_silver_birch_tree.png`, `07_mossy_deadwood_tree.png` | outer canopy neighborhoods; full root support, no canopy over the core |
| `08_white_blossom_bush.png`, `09_red_rose_bush.png`, `10_purple_hydrangea_bush.png`, `11_fern_cluster.png`, `12_variegated_leaf_plant.png`, `13_tall_meadow_grass.png`, `15_white_daisy_patch.png` | glade margins with open gaps; keep central encounter footprints clear |
| `14_cattail_reeds.png` | damp pockets only; no water required |
| `16_red_toadstools.png`, `17_glowing_blue_mushrooms.png`, `18_mushroom_covered_stump.png`, `19_mossy_fallen_log.png`, `20_moss_covered_boulders.png` | shaded root neighborhoods and stone margins |

Keep an irregular open clearing at the fixed local spire origin, connected to generous worker and encounter space. Place large silhouettes behind or beside the action. Use a few habitat clusters separated by open ground, rather than one uniform scatter. Preserve the existing fauna's behavior and species-specific support rules.

## Growth composition

Reveal new branch shoulders and glade-margin pockets. The inner root graph, clearings and tree IDs remain fixed.

- Small: one readable characteristic landform and a compact material contrast; omit oversized decoration when it cannot fit.
- Medium: reveal the primary feature sequence and two or three habitat neighborhoods around the core.
- Large: add peripheral structure and secondary habitat pockets; retain the same inner landmarks and material coordinates.

The [concept](../art/identity_concept.png) is an art reference. Its three studies may change object scale or proportion; do not derive a growth algorithm or asset scale from them. Runtime growth reveals fixed coordinates and keeps the original spire size.

## Distinction and exclusions

Compare against Poison Swamp in a neutral silhouette view and with decoration hidden. Forest should be identifiable through its own large forms and material organization before palette is considered.

Avoid a swamp with pools removed; continuous canopy wall; radial paths or perfect central meadow. Existing ruin or mechanism props remain scenery; they do not authorize new functional buildings. Use the geometry and habitat rules, rather than simply tinting the swamp recipe.
