# Volcano terrain art direction

A cooled basalt raft split by a few contained molten fissures and ash-filled hollows.

## Landform and material identity

Use angular broken lava raft with unequal lobes and one large cooled shoulder. Below the playing surface, use columnar basalt faces with staggered blunt ends, tiny hot seams deep inside faults. Large silhouettes and material regions must communicate the biome with all plants, actors and effects hidden.

1. Create a sparse persistent fissure graph through cooled host plates, excluding core and worker corridors.
2. Widen selected peripheral fissures into contained molten slots; leave most cracks closed and walkable.
3. Use exposure to fill sheltered hollows with ash and fixed flow direction to align cooled lava texture; emission only inside selected molten masks.

The four material roles are:

| Prototype | Material role |
|---|---|
| `cooled_basalt_128.png` | broad dark basalt plates with quiet cracks |
| `volcanic_ash_128.png` | muted charcoal brown ash with sparse streaks |
| `scoria_crust_128.png` | dark porous scoria in broad low contrast clusters |
| `contained_magma_128.png` | dark red brown molten crust with sparse muted amber openings, mostly dark |

Use broad quiet material masses before medium-scale cracks, banks and ledges. Tiny grains and highlights come last and should disappear harmlessly at overview zoom. Do not distribute decorative flecks evenly over the entire floor.

## Palette and lighting

Terrain target swatches, dark-to-light and accent mix: `#181820`, `#303039`, `#4C4650`, `#716566`, `#51443D`, `#8B5740`, `#C37B45`, `#E4B96D`.

These extend the existing biome identity; they are not a replacement palette for the flora or a claim that the generated images use an exact indexed palette. Keep surface material contrast lower than actors and the existing spire. Use the shared upper-left scene lighting, darker side faces and a few readable upper lips. Avoid a heavy whole-island dark overlay to create mood.

The existing biome spire color is `#F69A4D`. Retain its authored sprite, emission mask and event behavior. Any spire in the concept is illustrative. Terrain accents and ambient light must not imitate work-completion transfers or wash out worker status.

## Ecology and composition

| Existing asset identifiers | Placement |
|---|---|
| `01_ashen_dead_tree.png`, `03_charred_ember_tree.png`, `04_scorched_branches.png`, `05_ember_flower_cluster.png`, `06_crimson_lava_brush.png`, `07_flame_colored_herbs.png`, `08_orange_lava_reeds.png`, `10_burning_shrub.png`, `11_red_ash_stalks.png`, `18_ember_bloom.png`, `19_molten_mushroom.png` | cool ash pockets and safe margins, outside molten masks |
| `02_magma_needle_spires.png`, `09_cracked_magma_rock.png`, `12_molten_boulder.png`, `13_lava_crust_column.png`, `14_black_magma_boulder.png`, `15_lava_slab.png`, `16_obsidian_rubble.png`, `17_flame_crystals.png` | supported basalt fracture margins with deliberate spacing |
| `20_lava_fall.png` | omit generic lava-fall scatter; use only if explicitly attached to a real approved outflow, not supplied in this pass |

Keep an irregular open clearing at the fixed local spire origin, connected to generous worker and encounter space. Place large silhouettes behind or beside the action. Use a few habitat clusters separated by open ground, rather than one uniform scatter. Preserve the existing fauna's behavior and species-specific support rules.

## Growth composition

Reveal outer cooled plates and fixed fissures; no lava flooding across occupied routes. Retain cooled connecting necks during recession.

- Small: one readable characteristic landform and a compact material contrast; omit oversized decoration when it cannot fit.
- Medium: reveal the primary feature sequence and two or three habitat neighborhoods around the core.
- Large: add peripheral structure and secondary habitat pockets; retain the same inner landmarks and material coordinates.

The [concept](../art/identity_concept.png) is an art reference. Its three studies may change object scale or proportion; do not derive a growth algorithm or asset scale from them. Runtime growth reveals fixed coordinates and keeps the original spire size.

## Distinction and exclusions

Compare against Desert in a neutral silhouette view and with decoration hidden. Volcano should be identifiable through its own large forms and material organization before palette is considered.

Avoid whole island a lava lake; uniform orange cracks; symmetric volcano cone; smoke hiding work. Existing ruin or mechanism props remain scenery; they do not authorize new functional buildings. Use the geometry and habitat rules, rather than simply tinting the swamp recipe.
