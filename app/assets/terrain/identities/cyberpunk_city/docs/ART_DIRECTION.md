# Cyberpunk City terrain art direction

A severed service deck reclaimed by neon planting, with exposed infrastructure beneath a quiet fractured surface.

## Landform and material identity

Use offset polygonal deck slabs with clipped corners, one missing service bay and uneven extensions. Below the playing surface, use stacked concrete and dark structural plates, sparse cable loops in recesses; no buildings. Large silhouettes and material regions must communicate the biome with all plants, actors and effects hidden.

1. Use a persistent irregular service-grid graph rather than concentric rings; assign large deck plates to grid cells.
2. Remove one or two peripheral service bays while preserving a wide connected worker deck.
3. Follow fixed service conduits with sparse inlay; place reclaimed substrate in sheltered cracks and deck pockets. Inlay is not a live-work indicator.

The four material roles are:

| Prototype | Material role |
|---|---|
| `weathered_deck_128.png` | dark desaturated concrete deck with broad wear patches |
| `service_plate_128.png` | quiet charcoal metal panels with sparse recessed joints |
| `reclaimed_bed_128.png` | dark teal planting substrate and restrained moss |
| `circuit_inlay_128.png` | dark deck containing very sparse dull cyan service inlays |

Use broad quiet material masses before medium-scale cracks, banks and ledges. Tiny grains and highlights come last and should disappear harmlessly at overview zoom. Do not distribute decorative flecks evenly over the entire floor.

## Palette and lighting

Terrain target swatches, dark-to-light and accent mix: `#131B29`, `#273342`, `#475564`, `#6C777F`, `#304E52`, `#467C83`, `#A85A88`, `#71C8CC`.

These extend the existing biome identity; they are not a replacement palette for the flora or a claim that the generated images use an exact indexed palette. Keep surface material contrast lower than actors and the existing spire. Use the shared upper-left scene lighting, darker side faces and a few readable upper lips. Avoid a heavy whole-island dark overlay to create mood.

The existing biome spire color is `#4BD5F5`. Retain its authored sprite, emission mask and event behavior. Any spire in the concept is illustrative. Terrain accents and ambient light must not imitate work-completion transfers or wash out worker status.

## Ecology and composition

| Existing asset identifiers | Placement |
|---|---|
| `01_neon_pink_sakura.png`, `03_cyan_holo_willow.png`, `04_crimson_planter_tree.png`, `05_techno_bonsai.png`, `07_rooftop_magenta_plant.png`, `14_hanging_city_planter.png`, `17_cyan_neon_topiary.png`, `20_concrete_planter.png` | supported reclaimed planting beds; keep planter bases fully on deck |
| `02_cyber_glow_bush.png`, `06_neon_bamboo.png`, `08_electric_fern.png`, `09_pink_light_reeds.png`, `10_violet_hydroponic_flower.png`, `11_cyan_circuit_grass.png`, `12_magenta_nightshade.png`, `13_neon_pink_shrub.png`, `16_blue_city_brambles.png`, `18_magenta_plant.png`, `19_neon_mushrooms.png` | substrate pockets and selected conduit margins |
| `15_glowing_street_bollard.png` | rare service-node accent away from spire; does not add an interactive control |

Keep an irregular open clearing at the fixed local spire origin, connected to generous worker and encounter space. Place large silhouettes behind or beside the action. Use a few habitat clusters separated by open ground, rather than one uniform scatter. Preserve the existing fauna's behavior and species-specific support rules.

## Growth composition

Expose connected peripheral plates and pre-existing conduit branches; avoid continuously scrolling circuitry or moving planted beds.

- Small: one readable characteristic landform and a compact material contrast; omit oversized decoration when it cannot fit.
- Medium: reveal the primary feature sequence and two or three habitat neighborhoods around the core.
- Large: add peripheral structure and secondary habitat pockets; retain the same inner landmarks and material coordinates.

The [concept](../art/identity_concept.png) is an art reference. Its three studies may change object scale or proportion; do not derive a growth algorithm or asset scale from them. Runtime growth reveals fixed coordinates and keeps the original spire size.

## Distinction and exclusions

Compare against Clockwork Garden in a neutral silhouette view and with decoration hidden. Cyberpunk City should be identifiable through its own large forms and material organization before palette is considered.

Avoid skyscrapers; luminous checkerboard; whole deck neon; pristine sci-fi spaceship. Existing ruin or mechanism props remain scenery; they do not authorize new functional buildings. Use the geometry and habitat rules, rather than simply tinting the swamp recipe.
