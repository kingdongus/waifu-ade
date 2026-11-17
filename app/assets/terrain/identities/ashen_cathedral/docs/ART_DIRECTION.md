# Ashen Cathedral terrain art direction

A fractured ceremonial floor buried under pale ash, its linear ribs and dark stone suggesting a lost monumental structure.

## Landform and material identity

Use elongated broken axial slab with unequal side shelves, a missing corner and eroded ash shoulders. Below the playing surface, use dark buttressed stone masses with a thin pale ash cap and sparse pale root strands. Large silhouettes and material regions must communicate the biome with all plants, actors and effects hidden.

1. Choose a persistent ceremonial axis and two unequal lateral rib bands; reserve a broad central worker aisle without creating a paved road UI.
2. Break contiguous outer slab groups and soften them with ash accumulation on the lee side of a fixed drift direction.
3. Keep pale inlay sparse and subordinate to the spire. Root plants follow ash/stone boundaries; crimson accents remain rare.

The four material roles are:

| Prototype | Material role |
|---|---|
| `ash_drift_128.png` | quiet pale gray ash with restrained directional drift bands |
| `dark_ceremonial_stone_128.png` | muted charcoal ceremonial slabs with sparse linear joints |
| `pale_inlay_128.png` | gray stone with sparse worn pale linear inlays, mostly stone |
| `cinder_soil_128.png` | low contrast mauve gray cinder soil with a few dark fragments |

Use broad quiet material masses before medium-scale cracks, banks and ledges. Tiny grains and highlights come last and should disappear harmlessly at overview zoom. Do not distribute decorative flecks evenly over the entire floor.

## Palette and lighting

Terrain target swatches, dark-to-light and accent mix: `#20212D`, `#3D3D49`, `#62616A`, `#99958F`, `#C3BDB0`, `#807477`, `#644853`, `#9C7278`.

These extend the existing biome identity; they are not a replacement palette for the flora or a claim that the generated images use an exact indexed palette. Keep surface material contrast lower than actors and the existing spire. Use the shared upper-left scene lighting, darker side faces and a few readable upper lips. Avoid a heavy whole-island dark overlay to create mood.

The existing biome spire color is `#B7D5EA`. Retain its authored sprite, emission mask and event behavior. Any spire in the concept is illustrative. Terrain accents and ambient light must not imitate work-completion transfers or wash out worker status.

## Ecology and composition

| Existing asset identifiers | Placement |
|---|---|
| `01_ribbed_pale_tree.png`, `04_white_root_arch.png`, `05_briar_ash_tree.png`, `06_dark_brambles.png`, `09_obsidian_fronds.png`, `11_bone_rib_fern.png`, `15_briarjaw_fern.png` | side shelves and ash pockets with clear central sightline |
| `02_obsidian_bloom.png`, `03_ashberry_shrub.png`, `07_stone_lily.png`, `12_ash_buds.png`, `13_pale_flowers.png`, `14_stone_fungus.png`, `16_ossuary_spores.png`, `19_wilted_crimson_shrub.png`, `20_gothic_lily.png` | ash/stone transitions with sparse bloom clusters |
| `08_crimson_ruin_arch.png`, `10_shrine_ruin.png`, `17_collapsed_arch.png`, `18_ashen_arch.png` | existing ruin scenery only on broad supported margins; no new cathedral building or interaction |

Keep an irregular open clearing at the fixed local spire origin, connected to generous worker and encounter space. Place large silhouettes behind or beside the action. Use a few habitat clusters separated by open ground, rather than one uniform scatter. Preserve the existing fauna's behavior and species-specific support rules.

## Growth composition

Reveal broken lateral slabs and ash shoulders while preserving the axial field and existing plants; drift texture does not slide with workload.

- Small: one readable characteristic landform and a compact material contrast; omit oversized decoration when it cannot fit.
- Medium: reveal the primary feature sequence and two or three habitat neighborhoods around the core.
- Large: add peripheral structure and secondary habitat pockets; retain the same inner landmarks and material coordinates.

The [concept](../art/identity_concept.png) is an art reference. Its three studies may change object scale or proportion; do not derive a growth algorithm or asset scale from them. Runtime growth reveals fixed coordinates and keeps the original spire size.

## Distinction and exclusions

Compare against Crypt in a neutral silhouette view and with decoration hidden. Ashen Cathedral should be identifiable through its own large forms and material organization before palette is considered.

Avoid an intact cathedral; graveyard rows; pure white snow biome; black-and-red gothic saturation. Existing ruin or mechanism props remain scenery; they do not authorize new functional buildings. Use the geometry and habitat rules, rather than simply tinting the swamp recipe.
