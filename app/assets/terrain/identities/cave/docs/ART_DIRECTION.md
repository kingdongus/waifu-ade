# Cave terrain art direction

A severed limestone chamber floor: broad mineral benches, dry dust and a few sheltered damp hollows.

## Landform and material identity

Use elongated offset limestone benches with two large scalloped dissolution cuts. Below the playing surface, use heavy stratified limestone faces with recessed cavities; short broken shelves, no complete cave roof. Large silhouettes and material regions must communicate the biome with all plants, actors and effects hidden.

1. Use two or three persistent oblique fracture axes to organize limestone benches.
2. Subtract a few broad dissolution pockets from peripheral shoulders; exclude the core and connected worker shelf.
3. Classify damp calcite from sheltered pocket distance and mineral dust from exposed flat benches; limit sharp stalagmite fields to side neighborhoods.

The four material roles are:

| Prototype | Material role |
|---|---|
| `limestone_floor_128.png` | broad muted gray beige limestone plates |
| `cave_dust_128.png` | quiet desaturated warm gray mineral dust |
| `damp_calcite_128.png` | dark blue gray damp calcite with sparse dull streaks |
| `broken_slate_128.png` | charcoal slate facets with subtle layered cracks |

Use broad quiet material masses before medium-scale cracks, banks and ledges. Tiny grains and highlights come last and should disappear harmlessly at overview zoom. Do not distribute decorative flecks evenly over the entire floor.

## Palette and lighting

Terrain target swatches, dark-to-light and accent mix: `#171B25`, `#303440`, `#55545A`, `#8A8176`, `#B0A28B`, `#51463D`, `#35515B`, `#71949A`.

These extend the existing biome identity; they are not a replacement palette for the flora or a claim that the generated images use an exact indexed palette. Keep surface material contrast lower than actors and the existing spire. Use the shared upper-left scene lighting, darker side faces and a few readable upper lips. Avoid a heavy whole-island dark overlay to create mood.

The existing biome spire color is `#76D8EC`. Retain its authored sprite, emission mask and event behavior. Any spire in the concept is illustrative. Terrain accents and ambient light must not imitate work-completion transfers or wash out worker status.

## Ecology and composition

| Existing asset identifiers | Placement |
|---|---|
| `01_stalagmite_spires.png`, `03_limestone_spikes.png`, `05_limestone_cluster.png`, `07_rounded_boulders.png`, `08_granite_boulder.png`, `13_slate_cluster.png`, `14_sharp_limestone.png`, `15_ancient_bone_spikes.png`, `16_dark_stone_rubble.png`, `20_mossy_boulder.png` | rock benches away from routes; measure full object support |
| `09_pale_cave_fungi.png`, `10_ochre_cave_fungi.png`, `11_azure_cave_fungi.png`, `12_desiccated_roots.png`, `18_dry_cave_roots.png`, `19_blue_cave_crystals.png` | sheltered damp calcite or dry root pockets as appropriate |
| `02_icy_ceiling_shelf.png`, `04_amber_stalactites.png`, `17_icy_ceiling.png` | ceiling-attached assets only where an actual visible underside/overhang provides a ceiling anchor; otherwise omit |

Keep an irregular open clearing at the fixed local spire origin, connected to generous worker and encounter space. Place large silhouettes behind or beside the action. Use a few habitat clusters separated by open ground, rather than one uniform scatter. Preserve the existing fauna's behavior and species-specific support rules.

## Growth composition

Expose outer benches and pocket edges while preserving inner fracture axes. Recession retains the connected bench under actors.

- Small: one readable characteristic landform and a compact material contrast; omit oversized decoration when it cannot fit.
- Medium: reveal the primary feature sequence and two or three habitat neighborhoods around the core.
- Large: add peripheral structure and secondary habitat pockets; retain the same inner landmarks and material coordinates.

The [concept](../art/identity_concept.png) is an art reference. Its three studies may change object scale or proportion; do not derive a growth algorithm or asset scale from them. Runtime growth reveals fixed coordinates and keeps the original spire size.

## Distinction and exclusions

Compare against Crystal Cavern in a neutral silhouette view and with decoration hidden. Cave should be identifiable through its own large forms and material organization before palette is considered.

Avoid crystal fields dominating the floor; generic green turf; a roof obscuring workers. Existing ruin or mechanism props remain scenery; they do not authorize new functional buildings. Use the geometry and habitat rules, rather than simply tinting the swamp recipe.
