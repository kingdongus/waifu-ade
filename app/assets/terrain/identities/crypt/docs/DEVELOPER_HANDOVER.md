# Crypt terrain developer handover

Implement `crypt` as a profile of the shared satellite generator. This specification is engine-neutral and does not assume a Rust renderer, ECS, noise library or navigation crate. [terrain_profile.json](../terrain_profile.json) contains proposed review values, not an already-supported app schema.

## Integration contract

Use the [shared geometry contract](../references/SHARED_GEOMETRY_CONTRACT.md): one selected ground projection, fixed island origin, explicit sprite anchors, stable procedural candidates and occupancy-safe recession. Do not add a biome-specific camera compression. The shared 0.55/0.60/0.65 numbers are calibration probes only.

Retain exactly one existing `crypt` spire, resolving [its recorded contract](../references/existing_spire.json) against `resonance_spires/`. Preserve the ground anchor, wisp origin, emission mask and existing interaction/collision behavior. Keep existing fauna and [corrected foliage anchors](../references/existing_foliage_manifest.json). No new building or status-effect behavior is part of this terrain pass.

## Persistent model

Store island identity, explicit generator/profile versions and a stable seed. Separate deterministic streams for shape, primary features, materials, habitat candidates and ambience. Define a stable hash rather than relying on Rust collection order or an unspecified default hasher.

Maintain a birth-extent field, protected core, connected worker spine, feature IDs, region/material labels, support mask and habitat candidates in fixed island-local coordinates. Generate once over the supported maximum domain or lazily in persistent spatial cells. Extent reveals terrain; it does not rescale points, rotate fields or reroll feature counts. The numeric ranges below describe initial maximum-domain composition choices, not live size thresholds.

## Biome construction

Start with low elongated burial shelves with irregular subsidence bays and a broad central stone-soil spine. Construct a rooted support graph and reserve core, encounters and broad connecting routes before adding cuts or material features.

1. Place two or three broken burial bands on a persistent oblique axis; leave generous irregular soil connectors, not regular tomb rows.
2. Reserve the central spine and encounters, then place bounded subsidence hollows in peripheral bands.
3. Assign lichen to shaded stone and spectral undergrowth to sheltered soil; fine grave textures remain quiet.

Then derive the final region labels, support/navigation masks and habitats from the same feature description. Build dark earth above fractured funerary stone courses with uneven recessed ledges from the same outer boundary. Never invent independent outlines for the surface, cliff and support mask.

Initial tuning probes:

```json
{
  "burial_band_count": [
    2,
    3
  ],
  "open_burial_voids_default": false,
  "lichen_material_fraction": [
    0.08,
    0.18
  ]
}
```

Counts target medium-sized compositions, and can be reduced when authoring small maximum domains. Once an island is created, feature IDs and coordinates remain stable. Ground-unit widths use logical pixels before projection; fractions refer to visible top area. Do not move existing features to maintain exact coverage percentages while growing.

## Navigation and topology

Filled subsidence is walkable shaded ground. Any open burial void must be explicitly masked nonwalkable; default this pass uses filled hollows. No undead spawns or new rituals implied.

Keep traversable top ground planar in this pass. Height in cliff faces, folds and bank shading is visual unless an explicitly implemented height-aware surface system is adopted. Fine material seams are not implicit obstacles. Mark actual holes, exposed cuts or incompatible regions in a separate authoritative support mask.

Core clearance starts with the shared 40–60 ground-unit probe, enlarged for measured workers and encounters. Connecting route width starts at `2 * max_actor_radius + 8` ground units and expands for traffic. Erode the walkable mask by actor radius, then flood-fill from the core to verify every enabled encounter region. If any route fails, reduce peripheral cuts or feature density before reducing safe space. Store deterministic repairs in the persistent description; do not repair differently at each extent.

Assign each branch a reveal order rooted at the core. Every newly supported region must connect through already-supported land at that extent. Validate intermediate extents and topology events, not just small/large endpoints. Remove unreachable decorative islands from gameplay support; never represent cosmetic detached fragments as walkable ground.

## Habitat-driven placement

| Existing asset identifiers | Eligibility |
|---|---|
| `01_dead_graveyard_tree.png`, `03_weeping_mourning_willow.png`, `04_blood_rose_thorns.png`, `07_violet_ghost_thorns.png`, `10_thorny_dead_twigs.png` | outer soil shoulders; avoid canopy/thorn occlusion of workers |
| `02_ghostly_undergrowth.png`, `05_spectral_toadstools.png`, `08_white_funeral_lilies.png`, `09_bone_white_mushrooms.png`, `17_spectral_lantern_flowers.png` | sheltered soil and lichen margins, sparse spectral accents |
| `06_lichen_tombstone.png`, `11_old_grave_arch.png`, `12_stone_cross.png`, `13_graveyard_columns.png`, `14_fallen_tombstones.png`, `15_votive_candles.png`, `16_broken_masonry.png`, `18_ruined_sarcophagus.png`, `19_stone_cross.png`, `20_votive_candles.png` | supported funerary bands outside worker routes; existing scenery only |

Keep persistent candidate IDs, species, variants, coordinates and stable priority. Eligibility requires correct habitat, full conservative support footprint and route/encounter clearance. Use manifest attachment types as authoritative; a ground sprite cannot be casually repurposed as a ceiling decoration. Tall canopies may overhang visually while their root footprint remains supported. Add habitat-specific overrides only when explicitly documented and reviewed.

Restrict ground-fauna spawns to reachable supported regions. Preserve existing flying/aquatic rules if present; a thematic material does not create a new locomotion class. Decorative object collision stays under the application's existing policy.

## Reversible growth

Reveal outer burial bands around stable central soil connections. Existing markers never slide into evenly spaced rows.

Use the existing authoritative workload-to-extent signal. Keep the spire and all settled local coordinates fixed, including material sampling coordinates. Growth reveals new peripheral candidates and surfaces. Shrink hides them in reverse with eligibility hysteresis and support margins. Returning candidates regain their original identity.

Before removing occupied ground, route workers inward across still-supported terrain and retain the entire necessary escape corridor until they arrive. Retain safe support if there is no route; use the existing explicit recovery behavior rather than silent teleportation or deletion. Handle rapid reversal from the actors' current positions. Do not move hazards or pools under actors to satisfy a composition target.

Missing telemetry holds the last valid signal. Occupancy delays are visual/navigation safety state and must not alter work totals, completion events or central Beacon workload accounting.

## Materials and rendering

Project unprojected ground material patches with the ground exactly once. Edge sprites already depict a front face; place their upper-lip anchors at projected cliff attachment points and scale uniformly with zoom. Do not apply ground depth compression to upright pixels. Sort actors/props by ground contact; handle front cliff details with explicit occlusion rather than clipping every island child to the top mask.

Procedural geometry owns top outlines, open cuts, material boundaries and cliff support. Supplied edge fragments decorate selected front-facing runs, initially 15–30% of eligible front-edge length. They are not a full shoreline or orientation-complete autotile set. Do not rotate or stretch a front ledge around the perimeter.

Material patches are finite 128 × 128 prototypes, not seam-certified repeating textures. Use them within bounded region masks, or as art references while retaining existing seam-safe terrain materials. A 128-pixel patch can span an 8 × 8 group of existing 16-pixel tiles, but cutting it into cells does not make arbitrary cells interchangeable. Before unrestricted repetition, add a seam-safe sampler or authored tile variants. Anchor all texture coordinates to the persistent local domain.

Keep emission sparse and subordinate to workers. Only use a supplied or explicitly authored emission mask; do not threshold all bright terrain pixels into glow. Ambient motion is cosmetic, never changes support and is disabled or simplified under reduced motion. Work events remain distinguishable. No new emission masks or animation sheets are included here.

## Delivery sequence

1. Render neutral support, feature-ID, material and habitat debug masks. Compare the silhouette with Ashen Cathedral and the shared Hearth camera.
2. Verify connectivity and stable extent changes with workers before adding decoration.
3. Apply broad materials and cliff facets, then selected edge sprites.
4. Restore existing flora/fauna using habitat rules and check normal/overview views under busy work.
5. Add restrained ambience and measure against the same busy-archipelago baseline as the shared pass.

Cache static geometry/material work with bounded keys by identity/version/profile and discrete rebuild state; avoid caching every floating-point extent. Keep moving actors and effects out of static caches. Return selected values, seeds, captures and measured performance differences using [the acceptance brief](ACCEPTANCE.md).
