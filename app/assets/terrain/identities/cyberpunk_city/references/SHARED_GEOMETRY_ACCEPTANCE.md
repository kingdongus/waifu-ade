# Satellite terrain review and acceptance

Use these checks to review the shared shape and projection pass before beginning biome-specific artwork. Keep camera zoom, viewport size, workload samples and exposure fixed in before/after comparisons. The targets below are design acceptance criteria, not results already achieved in the app.

## Required visual captures

| Capture | What to show | What it should establish |
|---|---|---|
| Projection comparison | Hearth beside satellites at depth probes 0.55, 0.60 and 0.65; temporary ground grid/circle | One selected ground plane, with unsquashed upright sprites |
| Neutral shape sheet | Offset shoulder, bent ridge and split shelf; at least three stable seeds each | Strong large-scale variety without relying on palette or vegetation |
| Extent sheet | Small, medium and large footprint for the same seeds | Stable spire origin and recognizable landforms throughout growth |
| Underside close view | Surface rim, broad rock faces, recesses and bottom silhouette | Connected geology with unequal masses and no regular cone or twin points |
| Three-biome comparison | Desert, crystal cavern and poison swamp using existing art | Shared perspective with distinct geometry-profile potential |
| All-biome overview | All 14 supported biome identities in one consistent capture set | The shared improvement applies throughout the app |
| Busy archipelago | Normal worker and encounter density, labels, effects and several island sizes | Interaction and worker readability survive the visual change |

Record a short grow → shrink → regrow sequence with a visible fixed spire-origin marker and several stationary decoration IDs. Include a reversal before shrink completes. Do not move the camera during the diagnostic portion.

## Functional checks

| Scenario | Required result |
|---|---|
| Pan and zoom, including fractional zoom | Sprites, masks, shadows, effects and picking stay aligned; inspect edge shimmer |
| Click a character near the front, rear and a concave edge | The intended entity receives input; no systematic vertical offset |
| Move a worker across the island | Feet and contact shadow remain on the same projected ground; no speed change caused by screen-space distance assumptions |
| Grow while stationary objects are visible | Existing objects and spire do not slide or get redistributed |
| Shrink around a peripheral worker or encounter | Supported movement inward occurs before terrain disappears; work state remains intact |
| Waiting worker on a small island | Attention controls remain reachable; a minimum usable connected footprint remains |
| Rapidly vary extent near a decoration boundary | No repeated rerolls, flickering flora or unstable collision |
| Return to a previous extent, reload and revisit | Same generation version and seed reproduce shape and candidate identities |
| Add/reorder a foliage asset | Terrain geometry is unchanged; explicit candidate/asset-version policy governs any decoration changes |
| Very small or very large workload | Protected center, minimum neck width and safe occupancy remain valid; bounds do not clip tall art |
| Missing telemetry | No false transition to zero workload or accidental island deletion |
| Completion, failure and cancellation | Existing event semantics and wisp deduplication remain correct; geometry animation does not change accounting |
| Reduced motion | State remains understandable with decorative movement disabled |
| Many islands updating together | Compare frame time, geometry rebuilds, draw calls and memory with the agreed baseline; inspect update spikes |

## Geometry and stability checks

Automate checks that matter to this implementation: finite coordinates, valid winding/triangulation, no unintended holes or disconnected walkable components, protected spire origin, minimum navigable neck width, conservative occupant support and correct projection round-trips on known flat ground.

For every chosen seed, sample intermediate extents. Verify that a rising extent contains the earlier footprint within documented rasterization tolerance, and that shrinking reverses it. Exercise the exact extremes used by the app. Keep cosmetic edge pixels separate from navigation tolerances.

Check the spire's emission origin as well as its ground origin. Base sprite and mask must use identical transforms. The ground compresses; the spire's 48 × 64 pixels and local emission coordinates do not.

## Approval gate for the next art pass

Proceed to individual biome overhauls when neutral islands read as believable fragments beside the Hearth, grow without losing identity, and support stable interaction and safe occupants. A screenshot that looks good at one size is insufficient if shrinking reshuffles objects or the camera/picking transforms disagree.

Return the selected projection and defaults, representative seed IDs, before/after images, the growth recording, validation results and any unresolved limitations. Identify remaining asset-perspective mismatches separately so they can be addressed during the biome art passes.
