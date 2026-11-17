# Flesh Garden terrain developer handover

Implement `flesh_garden` as a profile of the shared satellite generator. This specification is engine-neutral and does not assume a Rust renderer, ECS, noise library or navigation crate. [terrain_profile.json](../terrain_profile.json) contains proposed review values, not an already-supported app schema.

## Integration contract

Use the [shared geometry contract](../references/SHARED_GEOMETRY_CONTRACT.md): one selected ground projection, fixed island origin, explicit sprite anchors, stable procedural candidates and occupancy-safe recession. Do not add a biome-specific camera compression. The shared 0.55/0.60/0.65 numbers are calibration probes only.

Retain exactly one existing `flesh_garden` spire, resolving [its recorded contract](../references/existing_spire.json) against `resonance_spires/`. Preserve the ground anchor, wisp origin, emission mask and existing interaction/collision behavior. Keep existing fauna and [corrected foliage anchors](../references/existing_foliage_manifest.json). No new building or status-effect behavior is part of this terrain pass.

## Persistent model

Store island identity, explicit generator/profile versions and a stable seed. Separate deterministic streams for shape, primary features, materials, habitat candidates and ambience. Define a stable hash rather than relying on Rust collection order or an unspecified default hasher.

Maintain a birth-extent field, protected core, connected worker spine, feature IDs, region/material labels, support mask and habitat candidates in fixed island-local coordinates. Generate once over the supported maximum domain or lazily in persistent spatial cells. Extent reveals terrain; it does not rescale points, rotate fields or reroll feature counts. The numeric ranges below describe initial maximum-domain composition choices, not live size thresholds.

## Biome construction

Start with lobed asymmetrical organic shelf with broad folds and one pinched recess; clear stable central membrane. Construct a rooted support graph and reserve core, encounters and broad connecting routes before adding cuts or material features.

1. Use a persistent branching support graph with broad membrane lobes between branches. Avoid radial symmetry or heartbeat-driven geometry.
2. Define cartilage near load-bearing graph branches and fibrous membrane between them; vascular traces are a thinner separate graph.
3. Reserve broad stable worker pads before adding peripheral folds; keep deep creases cosmetic unless explicitly cut out.

Then derive the final region labels, support/navigation masks and habitats from the same feature description. Build blunt cartilage ribs and dark fibrous tissue layers, no graphic wounds or detached body parts from the same outer boundary. Never invent independent outlines for the surface, cliff and support mask.

Initial tuning probes:

```json
{
  "support_graph_branches": [
    3,
    5
  ],
  "primary_membrane_lobes": [
    2,
    4
  ],
  "geometry_pulse_enabled": false
}
```

Counts target medium-sized compositions, and can be reduced when authoring small maximum domains. Once an island is created, feature IDs and coordinates remain stable. Ground-unit widths use logical pixels before projection; fractions refer to visible top area. Do not move existing features to maintain exact coverage percentages while growing.

## Navigation and topology

Living ground is stable and walkable. No collision deformation, damage, swallowing or new mechanics. Keep anatomy abstract and botanical; no graphic gore.

Keep traversable top ground planar in this pass. Height in cliff faces, folds and bank shading is visual unless an explicitly implemented height-aware surface system is adopted. Fine material seams are not implicit obstacles. Mark actual holes, exposed cuts or incompatible regions in a separate authoritative support mask.

Core clearance starts with the shared 40–60 ground-unit probe, enlarged for measured workers and encounters. Connecting route width starts at `2 * max_actor_radius + 8` ground units and expands for traffic. Erode the walkable mask by actor radius, then flood-fill from the core to verify every enabled encounter region. If any route fails, reduce peripheral cuts or feature density before reducing safe space. Store deterministic repairs in the persistent description; do not repair differently at each extent.

Assign each branch a reveal order rooted at the core. Every newly supported region must connect through already-supported land at that extent. Validate intermediate extents and topology events, not just small/large endpoints. Remove unreachable decorative islands from gameplay support; never represent cosmetic detached fragments as walkable ground.

## Habitat-driven placement

| Existing asset identifiers | Eligibility |
|---|---|
| `01_ribcage_tree.png`, `04_cartilage_coral.png`, `05_bone_branches.png`, `11_ribbed_creeper.png`, `15_bone_fern.png`, `18_marrow_stump.png` | supported cartilage branches, with tall forms away from core |
| `02_eyebloom.png`, `03_heart_bulbs.png`, `06_heart_lanterns.png`, `07_maw_mushroom.png`, `09_flesh_fern.png`, `10_eye_stalks.png`, `12_blood_pods.png`, `13_pale_flesh_lilies.png`, `14_spore_globules.png`, `16_pore_mushrooms.png`, `17_membrane_capsules.png`, `20_anatomical_bloom.png` | membrane pockets and fold margins, clustered by persistent organ-like growth nodes |
| `08_vein_tendrils.png`, `19_sanguine_creepers.png` | vascular junction neighborhoods; decorative tendrils must not cover routes |

Keep persistent candidate IDs, species, variants, coordinates and stable priority. Eligibility requires correct habitat, full conservative support footprint and route/encounter clearance. Use manifest attachment types as authoritative; a ground sprite cannot be casually repurposed as a ceiling decoration. Tall canopies may overhang visually while their root footprint remains supported. Add habitat-specific overrides only when explicitly documented and reviewed.

Restrict ground-fauna spawns to reachable supported regions. Preserve existing flying/aquatic rules if present; a thematic material does not create a new locomotion class. Decorative object collision stays under the application's existing policy.

## Reversible growth

Reveal peripheral membrane lobes and cartilage buttresses without stretching settled props. Ambient pulse is color-only, optional and disabled with reduced motion.

Use the existing authoritative workload-to-extent signal. Keep the spire and all settled local coordinates fixed, including material sampling coordinates. Growth reveals new peripheral candidates and surfaces. Shrink hides them in reverse with eligibility hysteresis and support margins. Returning candidates regain their original identity.

Before removing occupied ground, route workers inward across still-supported terrain and retain the entire necessary escape corridor until they arrive. Retain safe support if there is no route; use the existing explicit recovery behavior rather than silent teleportation or deletion. Handle rapid reversal from the actors' current positions. Do not move hazards or pools under actors to satisfy a composition target.

Missing telemetry holds the last valid signal. Occupancy delays are visual/navigation safety state and must not alter work totals, completion events or central Beacon workload accounting.

## Materials and rendering

Project unprojected ground material patches with the ground exactly once. Edge sprites already depict a front face; place their upper-lip anchors at projected cliff attachment points and scale uniformly with zoom. Do not apply ground depth compression to upright pixels. Sort actors/props by ground contact; handle front cliff details with explicit occlusion rather than clipping every island child to the top mask.

Procedural geometry owns top outlines, open cuts, material boundaries and cliff support. Supplied edge fragments decorate selected front-facing runs, initially 15–30% of eligible front-edge length. They are not a full shoreline or orientation-complete autotile set. Do not rotate or stretch a front ledge around the perimeter.

Material patches are finite 128 × 128 prototypes, not seam-certified repeating textures. Use them within bounded region masks, or as art references while retaining existing seam-safe terrain materials. A 128-pixel patch can span an 8 × 8 group of existing 16-pixel tiles, but cutting it into cells does not make arbitrary cells interchangeable. Before unrestricted repetition, add a seam-safe sampler or authored tile variants. Anchor all texture coordinates to the persistent local domain.

Keep emission sparse and subordinate to workers. Only use a supplied or explicitly authored emission mask; do not threshold all bright terrain pixels into glow. Ambient motion is cosmetic, never changes support and is disabled or simplified under reduced motion. Work events remain distinguishable. No new emission masks or animation sheets are included here.

## Delivery sequence

1. Render neutral support, feature-ID, material and habitat debug masks. Compare the silhouette with Poison Swamp and the shared Hearth camera.
2. Verify connectivity and stable extent changes with workers before adding decoration.
3. Apply broad materials and cliff facets, then selected edge sprites.
4. Restore existing flora/fauna using habitat rules and check normal/overview views under busy work.
5. Add restrained ambience and measure against the same busy-archipelago baseline as the shared pass.

Cache static geometry/material work with bounded keys by identity/version/profile and discrete rebuild state; avoid caching every floating-point extent. Keep moving actors and effects out of static caches. Return selected values, seeds, captures and measured performance differences using [the acceptance brief](ACCEPTANCE.md).
