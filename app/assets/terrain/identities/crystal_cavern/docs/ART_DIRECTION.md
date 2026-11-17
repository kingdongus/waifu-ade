# Crystal Cavern terrain art direction

A fractured mineral plate whose crystals grow from a directional seam network.

## Landform and material identity

Use angular offset plates with two unequal stepped shoulders and a broad diagonal cleft. Below the playing surface, use interlocking blunt amethyst and indigo facets with occasional short prism terminations. Large silhouettes and material regions must communicate the biome with all plants, actors and effects hidden.

1. Seed a sparse planar fracture graph with two dominant orientations; protect a connected host-rock corridor before opening clefts.
2. Assign stable plates from fracture cells, bevel only selected edges, and classify mineral seams by graph distance.
3. Bias crystals toward seam junctions and outward-facing plate margins. Keep broad quiet host-rock zones between growth clusters.

The four material roles are:

| Prototype | Material role |
|---|---|
| `indigo_host_rock_128.png` | quiet indigo host rock in broad planes |
| `amethyst_plate_128.png` | muted violet mineral plates with few angular boundaries |
| `mineral_seam_128.png` | dark rock containing narrow dull cyan mineral seams, mostly rock |
| `crystal_silt_128.png` | desaturated lavender mineral dust with sparse flat grains |

Use broad quiet material masses before medium-scale cracks, banks and ledges. Tiny grains and highlights come last and should disappear harmlessly at overview zoom. Do not distribute decorative flecks evenly over the entire floor.

## Palette and lighting

Terrain target swatches, dark-to-light and accent mix: `#17172B`, `#2A2948`, `#43416B`, `#676391`, `#967EB5`, `#3E667D`, `#7AB5C5`, `#C397C4`.

These extend the existing biome identity; they are not a replacement palette for the flora or a claim that the generated images use an exact indexed palette. Keep surface material contrast lower than actors and the existing spire. Use the shared upper-left scene lighting, darker side faces and a few readable upper lips. Avoid a heavy whole-island dark overlay to create mood.

The existing biome spire color is `#B6A3FA`. Retain its authored sprite, emission mask and event behavior. Any spire in the concept is illustrative. Terrain accents and ambient light must not imitate work-completion transfers or wash out worker status.

## Ecology and composition

| Existing asset identifiers | Placement |
|---|---|
| `01_cyan_crystal_tree.png`, `02_sapphire_spire.png`, `03_pink_crystal_tree.png`, `05_cerulean_crystal_growth.png`, `06_pink_crystal_growth.png`, `08_amethyst_spire.png`, `09_violet_shard_cluster.png`, `10_blue_crystal_spikes.png`, `13_tall_violet_prisms.png`, `14_indigo_crystal_peak.png`, `16_azure_shard_burst.png`, `17_crystal_bloom_tree.png` | seam intersections and supported outer facets, with large crystals behind action |
| `07_glowflower_bush.png`, `11_electric_fossil_fern.png`, `12_amethyst_rocks.png`, `15_glittering_geode.png`, `18_glowbells.png`, `19_luminous_mushrooms.png`, `20_amethyst_geode.png` | low mineral dust pockets and sheltered plate margins |
| `04_amethyst_ceiling.png` | ceiling attachment only beneath a supported overhang; omit if none |

Keep an irregular open clearing at the fixed local spire origin, connected to generous worker and encounter space. Place large silhouettes behind or beside the action. Use a few habitat clusters separated by open ground, rather than one uniform scatter. Preserve the existing fauna's behavior and species-specific support rules.

## Growth composition

Reveal peripheral plate cells in parent-connected order; seam coordinates never rotate or shift. Cleft repairs are fixed across extents.

- Small: one readable characteristic landform and a compact material contrast; omit oversized decoration when it cannot fit.
- Medium: reveal the primary feature sequence and two or three habitat neighborhoods around the core.
- Large: add peripheral structure and secondary habitat pockets; retain the same inner landmarks and material coordinates.

The [concept](../art/identity_concept.png) is an art reference. Its three studies may change object scale or proportion; do not derive a growth algorithm or asset scale from them. Runtime growth reveals fixed coordinates and keeps the original spire size.

## Distinction and exclusions

Compare against Cave in a neutral silhouette view and with decoration hidden. Crystal Cavern should be identifiable through its own large forms and material organization before palette is considered.

Avoid uniform glitter; every crystal glowing equally; same rounded silhouette as forest. Existing ruin or mechanism props remain scenery; they do not authorize new functional buildings. Use the geometry and habitat rules, rather than simply tinting the swamp recipe.
