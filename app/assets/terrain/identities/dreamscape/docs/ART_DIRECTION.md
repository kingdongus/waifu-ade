# Dreamscape terrain art direction

A solid moonstone ribbon suspended in quiet cloud terraces, with impossible details confined to scenery.

## Landform and material identity

Use bent crescent-like ribbon with unequal broad pads and one open-sided recess; no closed donut. Below the playing surface, use unequal layered moonstone ledges fading into small detached decorative cloud wisps below, not supporting gameplay. Large silhouettes and material regions must communicate the biome with all plants, actors and effects hidden.

1. Use a persistent curved medial spine with unequal broad pads; keep its concavity open to the exterior rather than making a ring.
2. Assign solid moonstone to the spine and cloud silt to peripheral pads; reserve broad worker zones before ornamental edge breakups.
3. Use sparse fixed mirror-dust patches and rose mineral seams. Decorative orbiting fragments never count as navigable support.

The four material roles are:

| Prototype | Material role |
|---|---|
| `moonstone_floor_128.png` | quiet lavender gray moonstone in broad smooth plates |
| `cloud_silt_128.png` | muted pale lilac cloud-like sediment, opaque solid ground |
| `mirror_dust_128.png` | desaturated blue gray mineral dust with sparse dull glints |
| `rose_mineral_128.png` | muted mauve mineral patches, low contrast |

Use broad quiet material masses before medium-scale cracks, banks and ledges. Tiny grains and highlights come last and should disappear harmlessly at overview zoom. Do not distribute decorative flecks evenly over the entire floor.

## Palette and lighting

Terrain target swatches, dark-to-light and accent mix: `#27283F`, `#53536F`, `#807D9D`, `#A8A4BB`, `#D2C9CE`, `#AD8BB0`, `#718D9D`, `#C6B9A2`.

These extend the existing biome identity; they are not a replacement palette for the flora or a claim that the generated images use an exact indexed palette. Keep surface material contrast lower than actors and the existing spire. Use the shared upper-left scene lighting, darker side faces and a few readable upper lips. Avoid a heavy whole-island dark overlay to create mood.

The existing biome spire color is `#D5A7F5`. Retain its authored sprite, emission mask and event behavior. Any spire in the concept is illustrative. Terrain accents and ambient light must not imitate work-completion transfers or wash out worker status.

## Ecology and composition

| Existing asset identifiers | Placement |
|---|---|
| `01_cloud_blossom_tree.png`, `03_cloudcap_mushrooms.png`, `04_prism_bloom.png`, `07_mirror_lotus.png`, `09_moonlit_grasses.png`, `11_dream_seeds.png`, `12_crystal_leaves.png`, `15_cloud_tree.png`, `16_prism_sprigs.png`, `19_dream_bell_flower.png` | solid pads and mineral transitions with appropriate original anchors |
| `02_orbiting_lotus.png`, `05_pendant_canopy.png`, `06_hanging_orbs.png`, `08_spiral_stair.png`, `10_orbiting_islands.png`, `13_drifting_lotus.png`, `14_ribbon_arch.png`, `17_moon_cloud.png`, `18_floating_lotus_river.png`, `20_hanging_light_arches.png` | special scenery: honor authored attachment and existing animation; omit if a valid support/orbit contract is absent, never imply a traversable stair or river |

Keep an irregular open clearing at the fixed local spire origin, connected to generous worker and encounter space. Place large silhouettes behind or beside the action. Use a few habitat clusters separated by open ground, rather than one uniform scatter. Preserve the existing fauna's behavior and species-specific support rules.

## Growth composition

Extend the fixed ribbon at connected ends and reveal peripheral pads; never rotate the whole island or slide actors along a moving curve.

- Small: one readable characteristic landform and a compact material contrast; omit oversized decoration when it cannot fit.
- Medium: reveal the primary feature sequence and two or three habitat neighborhoods around the core.
- Large: add peripheral structure and secondary habitat pockets; retain the same inner landmarks and material coordinates.

The [concept](../art/identity_concept.png) is an art reference. Its three studies may change object scale or proportion; do not derive a growth algorithm or asset scale from them. Runtime growth reveals fixed coordinates and keeps the original spire size.

## Distinction and exclusions

Compare against Crystal Cavern in a neutral silhouette view and with decoration hidden. Dreamscape should be identifiable through its own large forms and material organization before palette is considered.

Avoid cotton-ball island; whole ground transparent; orbiting walkable pads; identical scale-swapped crescents. Existing ruin or mechanism props remain scenery; they do not authorize new functional buildings. Use the geometry and habitat rules, rather than simply tinting the swamp recipe.
