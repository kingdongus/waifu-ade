# Cyberpunk City terrain developer handover

Implement `cyberpunk_city` as a profile of the shared satellite generator. This specification is engine-neutral and does not assume a Rust renderer, ECS, noise library or navigation crate. [terrain_profile.json](../terrain_profile.json) contains proposed review values, not an already-supported app schema.

## Integration contract

Use the [shared geometry contract](../references/SHARED_GEOMETRY_CONTRACT.md): one selected ground projection, fixed island origin, explicit sprite anchors, stable procedural candidates and occupancy-safe recession. Do not add a biome-specific camera compression. The shared 0.55/0.60/0.65 numbers are calibration probes only.

Retain exactly one existing `cyberpunk_city` spire, resolving [its recorded contract](../references/existing_spire.json) against `resonance_spires/`. Preserve the ground anchor, wisp origin, emission mask and existing interaction/collision behavior. Keep existing fauna and [corrected foliage anchors](../references/existing_foliage_manifest.json). No new building or status-effect behavior is part of this terrain pass.

## Persistent model

Store island identity, explicit generator/profile versions and a stable seed. Separate deterministic streams for shape, primary features, materials, habitat candidates and ambience. Define a stable hash rather than relying on Rust collection order or an unspecified default hasher.

Maintain a birth-extent field, protected core, connected worker spine, feature IDs, region/material labels, support mask and habitat candidates in fixed island-local coordinates. Generate once over the supported maximum domain or lazily in persistent spatial cells. Extent reveals terrain; it does not rescale points, rotate fields or reroll feature counts. The numeric ranges below describe initial maximum-domain composition choices, not live size thresholds.

## Biome construction

Start with offset polygonal deck slabs with clipped corners, one missing service bay and uneven extensions. Construct a rooted support graph and reserve core, encounters and broad connecting routes before adding cuts or material features.

1. Use a persistent irregular service-grid graph rather than concentric rings; assign large deck plates to grid cells.
2. Remove one or two peripheral service bays while preserving a wide connected worker deck.
3. Follow fixed service conduits with sparse inlay; place reclaimed substrate in sheltered cracks and deck pockets. Inlay is not a live-work indicator.

Then derive the final region labels, support/navigation masks and habitats from the same feature description. Build stacked concrete and dark structural plates, sparse cable loops in recesses; no buildings from the same outer boundary. Never invent independent outlines for the surface, cliff and support mask.

Initial tuning probes:

```json
{
  "service_grid_orientation_count": 1,
  "large_deck_plate_count": [
    3,
    6
  ],
  "peripheral_open_bays": [
    1,
    2
  ]
}
```

Counts target medium-sized compositions, and can be reduced when authoring small maximum domains. Once an island is created, feature IDs and coordinates remain stable. Ground-unit widths use logical pixels before projection; fractions refer to visible top area. Do not move existing features to maintain exact coverage percentages while growing.

## Navigation and topology

Open service bays are void exclusions. Closed grates/plates are walkable. Do not represent identical bay geometry as sometimes solid without a visible cover. Preserve existing world/UI separation.

Keep traversable top ground planar in this pass. Height in cliff faces, folds and bank shading is visual unless an explicitly implemented height-aware surface system is adopted. Fine material seams are not implicit obstacles. Mark actual holes, exposed cuts or incompatible regions in a separate authoritative support mask.

Core clearance starts with the shared 40–60 ground-unit probe, enlarged for measured workers and encounters. Connecting route width starts at `2 * max_actor_radius + 8` ground units and expands for traffic. Erode the walkable mask by actor radius, then flood-fill from the core to verify every enabled encounter region. If any route fails, reduce peripheral cuts or feature density before reducing safe space. Store deterministic repairs in the persistent description; do not repair differently at each extent.

Assign each branch a reveal order rooted at the core. Every newly supported region must connect through already-supported land at that extent. Validate intermediate extents and topology events, not just small/large endpoints. Remove unreachable decorative islands from gameplay support; never represent cosmetic detached fragments as walkable ground.

## Habitat-driven placement

| Existing asset identifiers | Eligibility |
|---|---|
| `01_neon_pink_sakura.png`, `03_cyan_holo_willow.png`, `04_crimson_planter_tree.png`, `05_techno_bonsai.png`, `07_rooftop_magenta_plant.png`, `14_hanging_city_planter.png`, `17_cyan_neon_topiary.png`, `20_concrete_planter.png` | supported reclaimed planting beds; keep planter bases fully on deck |
| `02_cyber_glow_bush.png`, `06_neon_bamboo.png`, `08_electric_fern.png`, `09_pink_light_reeds.png`, `10_violet_hydroponic_flower.png`, `11_cyan_circuit_grass.png`, `12_magenta_nightshade.png`, `13_neon_pink_shrub.png`, `16_blue_city_brambles.png`, `18_magenta_plant.png`, `19_neon_mushrooms.png` | substrate pockets and selected conduit margins |
| `15_glowing_street_bollard.png` | rare service-node accent away from spire; does not add an interactive control |

Keep persistent candidate IDs, species, variants, coordinates and stable priority. Eligibility requires correct habitat, full conservative support footprint and route/encounter clearance. Use manifest attachment types as authoritative; a ground sprite cannot be casually repurposed as a ceiling decoration. Tall canopies may overhang visually while their root footprint remains supported. Add habitat-specific overrides only when explicitly documented and reviewed.

Restrict ground-fauna spawns to reachable supported regions. Preserve existing flying/aquatic rules if present; a thematic material does not create a new locomotion class. Decorative object collision stays under the application's existing policy.

## Reversible growth

Expose connected peripheral plates and pre-existing conduit branches; avoid continuously scrolling circuitry or moving planted beds.

Use the existing authoritative workload-to-extent signal. Keep the spire and all settled local coordinates fixed, including material sampling coordinates. Growth reveals new peripheral candidates and surfaces. Shrink hides them in reverse with eligibility hysteresis and support margins. Returning candidates regain their original identity.

Before removing occupied ground, route workers inward across still-supported terrain and retain the entire necessary escape corridor until they arrive. Retain safe support if there is no route; use the existing explicit recovery behavior rather than silent teleportation or deletion. Handle rapid reversal from the actors' current positions. Do not move hazards or pools under actors to satisfy a composition target.

Missing telemetry holds the last valid signal. Occupancy delays are visual/navigation safety state and must not alter work totals, completion events or central Beacon workload accounting.

## Materials and rendering

Project unprojected ground material patches with the ground exactly once. Edge sprites already depict a front face; place their upper-lip anchors at projected cliff attachment points and scale uniformly with zoom. Do not apply ground depth compression to upright pixels. Sort actors/props by ground contact; handle front cliff details with explicit occlusion rather than clipping every island child to the top mask.

Procedural geometry owns top outlines, open cuts, material boundaries and cliff support. Supplied edge fragments decorate selected front-facing runs, initially 15–30% of eligible front-edge length. They are not a full shoreline or orientation-complete autotile set. Do not rotate or stretch a front ledge around the perimeter.

Material patches are finite 128 × 128 prototypes, not seam-certified repeating textures. Use them within bounded region masks, or as art references while retaining existing seam-safe terrain materials. A 128-pixel patch can span an 8 × 8 group of existing 16-pixel tiles, but cutting it into cells does not make arbitrary cells interchangeable. Before unrestricted repetition, add a seam-safe sampler or authored tile variants. Anchor all texture coordinates to the persistent local domain.

Keep emission sparse and subordinate to workers. Only use a supplied or explicitly authored emission mask; do not threshold all bright terrain pixels into glow. Ambient motion is cosmetic, never changes support and is disabled or simplified under reduced motion. Work events remain distinguishable. No new emission masks or animation sheets are included here.

## Delivery sequence

1. Render neutral support, feature-ID, material and habitat debug masks. Compare the silhouette with Clockwork Garden and the shared Hearth camera.
2. Verify connectivity and stable extent changes with workers before adding decoration.
3. Apply broad materials and cliff facets, then selected edge sprites.
4. Restore existing flora/fauna using habitat rules and check normal/overview views under busy work.
5. Add restrained ambience and measure against the same busy-archipelago baseline as the shared pass.

Cache static geometry/material work with bounded keys by identity/version/profile and discrete rebuild state; avoid caching every floating-point extent. Keep moving actors and effects out of static caches. Return selected values, seeds, captures and measured performance differences using [the acceptance brief](ACCEPTANCE.md).
