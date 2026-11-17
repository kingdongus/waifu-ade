# Clockwork Garden terrain art direction

An oxidized mechanical garden growing through broken sector plates, where soil and verdigris interrupt old precision.

## Landform and material identity

Use offset incomplete sector shelves linked by broad straight plates; visibly broken symmetry, never a whole gear. Below the playing surface, use stacked dark iron ribs and tarnished brass ledges with a few fixed mechanical supports. Large silhouettes and material regions must communicate the biome with all plants, actors and effects hidden.

1. Choose two offset historical mechanism centers; construct incomplete sector plates and straight joining supports around a protected core.
2. Remove contiguous peripheral sectors to break symmetry; never rotate supported terrain at runtime.
3. Place loam in stable gaps and verdigris along damp seams; botanical mechanical growth follows substrate islands rather than every gear tooth.

The four material roles are:

| Prototype | Material role |
|---|---|
| `tarnished_brass_128.png` | quiet aged brass plates with broad dull patina |
| `verdigris_bed_128.png` | muted green verdigris and planting substrate |
| `dark_iron_128.png` | dark iron panels with subtle wear |
| `mechanical_loam_128.png` | brown gray loam with sparse oxidized fragments |

Use broad quiet material masses before medium-scale cracks, banks and ledges. Tiny grains and highlights come last and should disappear harmlessly at overview zoom. Do not distribute decorative flecks evenly over the entire floor.

## Palette and lighting

Terrain target swatches, dark-to-light and accent mix: `#20272A`, `#3B4543`, `#5C6C5E`, `#87967B`, `#685638`, `#A68A50`, `#C4AB70`, `#4E776B`.

These extend the existing biome identity; they are not a replacement palette for the flora or a claim that the generated images use an exact indexed palette. Keep surface material contrast lower than actors and the existing spire. Use the shared upper-left scene lighting, darker side faces and a few readable upper lips. Avoid a heavy whole-island dark overlay to create mood.

The existing biome spire color is `#C5AE69`. Retain its authored sprite, emission mask and event behavior. Any spire in the concept is illustrative. Terrain accents and ambient light must not imitate work-completion transfers or wash out worker status.

## Ecology and composition

| Existing asset identifiers | Placement |
|---|---|
| `01_cogwood_tree.png`, `03_gearing_bush.png`, `07_clockwork_maw.png`, `15_cogshell_shrub.png`, `18_cogwood_stump.png`, `19_gear_thicket.png` | large supported substrate beds behind action |
| `02_brass_sunflower.png`, `04_spring_mushrooms.png`, `06_copper_fans.png`, `08_verdigris_roots.png`, `09_spiral_springs.png`, `10_lantern_sprigs.png`, `11_clockwork_fern.png`, `12_brass_buds.png`, `13_clock_blooms.png`, `14_mechanical_spores.png`, `16_brass_lantern_plant.png`, `17_dome_mushrooms.png`, `20_copper_funnels.png` | soil/verdigris plate seams with clear gaps |
| `05_pendulum_vines.png` | respect manifest attachment; hanging placement only with actual supported lip |

Keep an irregular open clearing at the fixed local spire origin, connected to generous worker and encounter space. Place large silhouettes behind or beside the action. Use a few habitat clusters separated by open ground, rather than one uniform scatter. Preserve the existing fauna's behavior and species-specific support rules.

## Growth composition

Expose additional incomplete sectors through fixed supports. Centers, plate angles and plant anchors do not move during growth.

- Small: one readable characteristic landform and a compact material contrast; omit oversized decoration when it cannot fit.
- Medium: reveal the primary feature sequence and two or three habitat neighborhoods around the core.
- Large: add peripheral structure and secondary habitat pockets; retain the same inner landmarks and material coordinates.

The [concept](../art/identity_concept.png) is an art reference. Its three studies may change object scale or proportion; do not derive a growth algorithm or asset scale from them. Runtime growth reveals fixed coordinates and keeps the original spire size.

## Distinction and exclusions

Compare against Cyberpunk City in a neutral silhouette view and with decoration hidden. Clockwork Garden should be identifiable through its own large forms and material organization before palette is considered.

Avoid a circular cog island; golden floor everywhere; moving machinery under workers; cyberpunk neon. Existing ruin or mechanism props remain scenery; they do not authorize new functional buildings. Use the geometry and habitat rules, rather than simply tinting the swamp recipe.
