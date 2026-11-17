# Crypt terrain art direction

A subsided funerary ground of dark grave soil and broken stone lanes, with pale life gathering in sheltered seams.

## Landform and material identity

Use low elongated burial shelves with irregular subsidence bays and a broad central stone-soil spine. Below the playing surface, use dark earth above fractured funerary stone courses with uneven recessed ledges. Large silhouettes and material regions must communicate the biome with all plants, actors and effects hidden.

1. Place two or three broken burial bands on a persistent oblique axis; leave generous irregular soil connectors, not regular tomb rows.
2. Reserve the central spine and encounters, then place bounded subsidence hollows in peripheral bands.
3. Assign lichen to shaded stone and spectral undergrowth to sheltered soil; fine grave textures remain quiet.

The four material roles are:

| Prototype | Material role |
|---|---|
| `grave_soil_128.png` | quiet cold dark burial earth with sparse clods |
| `worn_funeral_stone_128.png` | muted gray funerary slabs with irregular broken joints |
| `pale_lichen_128.png` | dark stone with sparse broad pale sage lichen patches |
| `sunken_silt_128.png` | desaturated violet gray settled silt, low contrast |

Use broad quiet material masses before medium-scale cracks, banks and ledges. Tiny grains and highlights come last and should disappear harmlessly at overview zoom. Do not distribute decorative flecks evenly over the entire floor.

## Palette and lighting

Terrain target swatches, dark-to-light and accent mix: `#171D28`, `#303643`, `#53575C`, `#7B817A`, `#A9B3A3`, `#504451`, `#6D5A75`, `#608C8C`.

These extend the existing biome identity; they are not a replacement palette for the flora or a claim that the generated images use an exact indexed palette. Keep surface material contrast lower than actors and the existing spire. Use the shared upper-left scene lighting, darker side faces and a few readable upper lips. Avoid a heavy whole-island dark overlay to create mood.

The existing biome spire color is `#95D9D9`. Retain its authored sprite, emission mask and event behavior. Any spire in the concept is illustrative. Terrain accents and ambient light must not imitate work-completion transfers or wash out worker status.

## Ecology and composition

| Existing asset identifiers | Placement |
|---|---|
| `01_dead_graveyard_tree.png`, `03_weeping_mourning_willow.png`, `04_blood_rose_thorns.png`, `07_violet_ghost_thorns.png`, `10_thorny_dead_twigs.png` | outer soil shoulders; avoid canopy/thorn occlusion of workers |
| `02_ghostly_undergrowth.png`, `05_spectral_toadstools.png`, `08_white_funeral_lilies.png`, `09_bone_white_mushrooms.png`, `17_spectral_lantern_flowers.png` | sheltered soil and lichen margins, sparse spectral accents |
| `06_lichen_tombstone.png`, `11_old_grave_arch.png`, `12_stone_cross.png`, `13_graveyard_columns.png`, `14_fallen_tombstones.png`, `15_votive_candles.png`, `16_broken_masonry.png`, `18_ruined_sarcophagus.png`, `19_stone_cross.png`, `20_votive_candles.png` | supported funerary bands outside worker routes; existing scenery only |

Keep an irregular open clearing at the fixed local spire origin, connected to generous worker and encounter space. Place large silhouettes behind or beside the action. Use a few habitat clusters separated by open ground, rather than one uniform scatter. Preserve the existing fauna's behavior and species-specific support rules.

## Growth composition

Reveal outer burial bands around stable central soil connections. Existing markers never slide into evenly spaced rows.

- Small: one readable characteristic landform and a compact material contrast; omit oversized decoration when it cannot fit.
- Medium: reveal the primary feature sequence and two or three habitat neighborhoods around the core.
- Large: add peripheral structure and secondary habitat pockets; retain the same inner landmarks and material coordinates.

The [concept](../art/identity_concept.png) is an art reference. Its three studies may change object scale or proportion; do not derive a growth algorithm or asset scale from them. Runtime growth reveals fixed coordinates and keeps the original spire size.

## Distinction and exclusions

Compare against Ashen Cathedral in a neutral silhouette view and with decoration hidden. Crypt should be identifiable through its own large forms and material organization before palette is considered.

Avoid new mausoleums; checkerboard cemetery; bright cyan floor; cathedral-like pale ribbing. Existing ruin or mechanism props remain scenery; they do not authorize new functional buildings. Use the geometry and habitat rules, rather than simply tinting the swamp recipe.
