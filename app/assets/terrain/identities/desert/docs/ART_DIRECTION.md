# Desert terrain art direction

An eroded mesa with wind-carved shoulders, quiet sand pockets and readable sediment bands.

## Landform and material identity

Use broad asymmetric mesa with a long windward shoulder, lee recess and one generous eroded notch. Below the playing surface, use blunt layered sandstone terraces with offset undercuts and unequal lower terminations. Large silhouettes and material regions must communicate the biome with all plants, actors and effects hidden.

1. Choose one stable wind direction per island; use exposure and lee shelter to classify sand pockets.
2. Build broad mesa lobes, erode a few large notches, and keep continuous sandstone under core and encounters.
3. Align sparse sand streaks with wind; use a persistent stratigraphic coordinate for cliff bands. Sand does not migrate with workload.

The four material roles are:

| Prototype | Material role |
|---|---|
| `sandstone_pavement_128.png` | quiet warm sandstone slabs with broad low contrast grain |
| `lee_sand_128.png` | soft ochre sand with sparse parallel wind streaks |
| `desert_gravel_128.png` | muted brown gravel with sparse grouped stones |
| `exposed_sediment_128.png` | warm umber sediment bands, very low contrast top-down strata |

Use broad quiet material masses before medium-scale cracks, banks and ledges. Tiny grains and highlights come last and should disappear harmlessly at overview zoom. Do not distribute decorative flecks evenly over the entire floor.

## Palette and lighting

Terrain target swatches, dark-to-light and accent mix: `#2D2630`, `#624B40`, `#967049`, `#BD9662`, `#D6BA82`, `#816649`, `#A58E68`, `#697052`.

These extend the existing biome identity; they are not a replacement palette for the flora or a claim that the generated images use an exact indexed palette. Keep surface material contrast lower than actors and the existing spire. Use the shared upper-left scene lighting, darker side faces and a few readable upper lips. Avoid a heavy whole-island dark overlay to create mood.

The existing biome spire color is `#E9BB72`. Retain its authored sprite, emission mask and event behavior. Any spire in the concept is illustrative. Terrain accents and ambient light must not imitate work-completion transfers or wash out worker status.

## Ecology and composition

| Existing asset identifiers | Placement |
|---|---|
| `01_date_palm.png`, `02_young_oasis_palm.png`, `10_scarlet_desert_reeds.png`, `19_oasis_wildflowers.png` | rare sheltered moisture pockets with supported ground; no invented oasis lake |
| `04_flowering_saguaro.png`, `05_flowering_barrel_cactus.png`, `06_prickly_pear.png`, `07_silver_agave.png`, `08_dune_flower.png`, `11_sunbaked_grass.png`, `20_dune_blossom_bush.png` | stable sand/rock interfaces; clustered, not uniform cactus grids |
| `03_dry_desert_tree.png`, `09_tumbleweed.png`, `12_sandstone_boulders.png`, `13_small_sandstone_arch.png`, `14_stone_cairns.png`, `15_wind_eroded_hoodoo.png`, `16_desert_rock.png`, `17_desert_dead_tree.png`, `18_dry_tumblebrush.png` | exposed dry shoulders and gravel pockets, preserve actor clearance |

Keep an irregular open clearing at the fixed local spire origin, connected to generous worker and encounter space. Place large silhouettes behind or beside the action. Use a few habitat clusters separated by open ground, rather than one uniform scatter. Preserve the existing fauna's behavior and species-specific support rules.

## Growth composition

Expose new mesa shoulders and fixed lee pockets; do not make dunes drift or change the wind direction as extent changes.

- Small: one readable characteristic landform and a compact material contrast; omit oversized decoration when it cannot fit.
- Medium: reveal the primary feature sequence and two or three habitat neighborhoods around the core.
- Large: add peripheral structure and secondary habitat pockets; retain the same inner landmarks and material coordinates.

The [concept](../art/identity_concept.png) is an art reference. Its three studies may change object scale or proportion; do not derive a growth algorithm or asset scale from them. Runtime growth reveals fixed coordinates and keeps the original spire size.

## Distinction and exclusions

Compare against Volcano in a neutral silhouette view and with decoration hidden. Desert should be identifiable through its own large forms and material organization before palette is considered.

Avoid orange everywhere; concentric dunes; a pointed sand cone; generic oasis scene. Existing ruin or mechanism props remain scenery; they do not authorize new functional buildings. Use the geometry and habitat rules, rather than simply tinting the swamp recipe.
