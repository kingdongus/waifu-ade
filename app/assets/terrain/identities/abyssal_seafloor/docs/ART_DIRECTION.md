# Abyssal Seafloor terrain art direction

A lifted deep-sea shelf of dark sediment, chalky reef ledges and sparse cold bioluminescence.

## Landform and material identity

Use broad scalloped reef shelf with one long sediment tongue and a sheltered vent recess. Below the playing surface, use layered dark basalt and porous pale reef buttresses with unequal blunt overhangs. Large silhouettes and material regions must communicate the biome with all plants, actors and effects hidden.

1. Use broad reef-support lobes and one persistent sediment/current axis; maintain a connected solid floor despite the underwater visual theme.
2. Select a few basalt vent pockets at fixed fault intersections, excluding core and routes.
3. Classify reef, shell grit and sediment by substrate hardness and current shelter. Bioluminescence belongs mainly to existing fauna/flora.

The four material roles are:

| Prototype | Material role |
|---|---|
| `abyssal_sediment_128.png` | quiet blue gray fine sediment with sparse current streaks |
| `reef_limestone_128.png` | muted pale gray green porous reef limestone |
| `vent_basalt_128.png` | dark blue charcoal basalt with subtle fractures |
| `shell_grit_128.png` | desaturated lavender gray shell grit in sparse clusters |

Use broad quiet material masses before medium-scale cracks, banks and ledges. Tiny grains and highlights come last and should disappear harmlessly at overview zoom. Do not distribute decorative flecks evenly over the entire floor.

## Palette and lighting

Terrain target swatches, dark-to-light and accent mix: `#111F2D`, `#233B4C`, `#3D5964`, `#71868A`, `#A4B8AC`, `#46527B`, `#6C759B`, `#65AFBC`.

These extend the existing biome identity; they are not a replacement palette for the flora or a claim that the generated images use an exact indexed palette. Keep surface material contrast lower than actors and the existing spire. Use the shared upper-left scene lighting, darker side faces and a few readable upper lips. Avoid a heavy whole-island dark overlay to create mood.

The existing biome spire color is `#5ED4E2`. Retain its authored sprite, emission mask and event behavior. Any spire in the concept is illustrative. Terrain accents and ambient light must not imitate work-completion transfers or wash out worker status.

## Ecology and composition

| Existing asset identifiers | Placement |
|---|---|
| `01_luminous_sea_tree.png`, `04_tube_coral.png`, `05_fan_coral.png`, `06_nautilus_sprigs.png`, `07_pearl_shells.png`, `10_barnacle_colony.png`, `11_feather_coral.png`, `13_starflowers.png`, `15_trumpet_coral.png`, `18_prism_reef.png` | reef limestone and shell-grit margins with full support |
| `02_anemone_bloom.png`, `03_jellycaps.png`, `08_kelp_leaves.png`, `12_bubble_anemones.png`, `14_bioluminescent_shoots.png`, `16_sea_urchins.png`, `17_abyssal_orbs.png`, `19_glowberry_stems.png`, `20_deep_anemone.png` | sediment/reef ecotones; keep central work surface open |
| `09_hydrothermal_vent.png` | supported basalt vent pockets; emission/plume cosmetic and kept behind actors |

Keep an irregular open clearing at the fixed local spire origin, connected to generous worker and encounter space. Place large silhouettes behind or beside the action. Use a few habitat clusters separated by open ground, rather than one uniform scatter. Preserve the existing fauna's behavior and species-specific support rules.

## Growth composition

Reveal sediment tongue and peripheral reef buttresses; current direction and vent IDs stay fixed. No tide may cover workers.

- Small: one readable characteristic landform and a compact material contrast; omit oversized decoration when it cannot fit.
- Medium: reveal the primary feature sequence and two or three habitat neighborhoods around the core.
- Large: add peripheral structure and secondary habitat pockets; retain the same inner landmarks and material coordinates.

The [concept](../art/identity_concept.png) is an art reference. Its three studies may change object scale or proportion; do not derive a growth algorithm or asset scale from them. Runtime growth reveals fixed coordinates and keeps the original spire size.

## Distinction and exclusions

Compare against Poison Swamp in a neutral silhouette view and with decoration hidden. Abyssal Seafloor should be identifiable through its own large forms and material organization before palette is considered.

Avoid bright tropical beach; water-filled swamp basins; full-screen blue fog; every coral glowing equally. Existing ruin or mechanism props remain scenery; they do not authorize new functional buildings. Use the geometry and habitat rules, rather than simply tinting the swamp recipe.
