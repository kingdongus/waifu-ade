# Swamp terrain developer handover

Implement `poison_swamp` as a profile of the shared satellite terrain system. Use one persistent terrain description to produce land, water, dry worker routes, material boundaries, habitats and cliff attachments. The aim is recognizable wetland structure with stable workload-driven growth.

This is an engine-neutral implementation specification; it does not assume a particular Rust renderer, ECS, noise crate or navigation library. Values in [swamp_profile.json](../swamp_profile.json) are initial review settings. Existing workload accounting, event semantics, character dimensions and selected shared projection remain authoritative.

## Integration boundary

Apply the [shared geometry contract](../references/SHARED_GEOMETRY_CONTRACT.md) first: stable island origin, calibrated ground projection, persistent seeds, connected extent growth, safe recession and anchor-aware rendering. Do not introduce a swamp-specific camera compression. The prior 0.55/0.60/0.65 values are calibration probes, not three biome camera options.

Keep exactly one existing poison-swamp spire. Resolve its sprite, emission mask, anchor and wisp origin from the existing spire manifest. Keep the original flora/fauna artwork and attachment conventions. No building or new poison-damage mechanic is introduced. Pools are terrain obstacles for ground workers in this proposal; retain existing species-specific movement rules for flying or aquatic life.

## Persistent terrain description

Store island ID, explicit generator version, profile version, seed and fixed island-local coordinates. Use separately seeded streams for landform, basins, material details, habitat candidates and ambience. Store or define a stable hash algorithm; do not persist behavior through Rust's unspecified default hasher or collection iteration order.

Suggested logical data, independent of concrete Rust types:

| Field | Meaning |
|---|---|
| `birth_extent(p)` | Lowest extent at which a ground location belongs to the land footprint |
| `core_mask(p)` | Always-supported clearing and safety area around local origin |
| `dry_spine(p)` | Protected connected routes with worker clearance |
| `basin_id(p)` and `basin_depth(p)` | Persistent basin identity and relative depression |
| `material(p)` | Water, wet silt, peat, moss or exposed shale |
| `habitat(p)` | Derived wet margin, damp peat, dry shoulder, rock or root attachment |
| `support(p, extent)` | Actual ground availability at displayed extent |
| `candidate_id` | Persistent flora, fauna or edge-detail placement identity |

Terrain features are sampled at fixed local coordinates. Extent reveals them; it does not rescale feature coordinates or reseed them. Water classification inside existing land must remain stable during growth. Keep occupied-support retention as a transient safety layer separate from the persistent terrain definition.

## Generation sequence

1. **Reserve worker space.** Measure actor support radii and encounter footprints from the app. Protect the spire clearing and a broad connected bent dry spine. Use a spine graph with a root at the spire and branches that emerge parent-first. Every supported branch must remain connected to the root at every extent. Reserve encounter clearings before carving water.
2. **Build the land field.** Fit two to four unequal shelf lobes around the spine; add one or two broad sheltered cuts. Assign a persistent birth-extent field with a connected central component and adequate necks. Use the shared shape generator, with lower hanging depth and wider shelf proportions as swamp tuning. Outer cuts must not remove the protected spine.
3. **Lay out basins once.** Place irregular elongated depressions beside the spine, not through it. Prefer a few large basins over many dots. Join selected neighboring basins with shallow wet channels where this does not sever routes. Use independent basin IDs and fixed local geometry. Exclude core, route-clearance and encounter masks from all water carving.
4. **Derive materials.** Basin interior becomes water. A narrow irregular distance band around it becomes wet silt. Remaining land is peat, with clustered moss on damp shoulders and a few shale exposures. Macro regions come first; texture samples are added within them.
5. **Validate movement.** Erode walkable ground by actor support radius and clearance, then flood-fill from the spire region. Remove or trim obstructing basin branches if any required encounter area loses connection. If the requested shape cannot fit, reduce basin count or wet area before reducing worker space. Preserve the same repair in the persistent layout so it does not change with frame or extent.
6. **Build underside and attachments.** Derive visible cliff faces from the land boundary. Use unequal blunt masses with a peat cap. Assign front-facing detail segments and root hang points from these faces, excluding pool openings and unsupported lips.
7. **Populate habitats.** Use stable candidates whose support footprint, habitat and clearance all pass. Do not scatter every species from one uniform distribution.

Generate the layout over the supported maximum domain, or use persistent spatial cells when extent is unbounded. Avoid solving a fresh global basin layout at every size. New cells must respect existing routes and basin boundaries without rewriting settled terrain.

## Water and elevation

For this pass, keep worker ground planar in gameplay coordinates. Pools are excluded regions on that plane; bank shading suggests shallow depressions. Decorative cliff height does not introduce walking elevation. This keeps picking and navigation compatible with the shared pass. Actual multi-level walkable terrain is a separate implementation choice requiring height-aware picking.

Do not derive pools from an animated noise threshold. Their geometry is stable. Animated ripples and occasional bubbles are confined to the water mask. Water is opaque dark material, not a translucent view into the island underside.

Where a growing edge intersects a basin, use a closed exposed cross-section of rock/peat retaining the water; no automatic waterfall. Peripheral basin portions appear with their land support. Do not redraw an artificial dry rim inside already-visible pools each time extent changes. Cap at the actual outer cut face. A small extent may show one partial basin; it must still read as water held in terrain rather than a detached floating puddle.

Targets are subordinate to safety: at medium/large extent, aim initially for about 20–30% visible top area as water, with 35% as an upper review guardrail. Small islands may have substantially less. Material percentages are diagnostics, not a feedback loop that relocates basins to maintain an exact ratio.

## Habitat mapping to existing art

Read explicit anchors and support dimensions from [the existing foliage manifest](../references/existing_swamp_foliage_manifest.json). Filenames below are asset identifiers, not instructions to infer new anchor positions from opaque bounds.

| Existing assets | Eligibility and visual role |
|---|---|
| `07_toxic_cattails`, `08_swamp_reeds` | Silt/damp ground next to water; root footprint remains supported; discontinuous shoreline clusters |
| `10_bog_lotus` | Water-only decorative placement; no land shadow and no walkable collision; deliberate surface attachment override, preserving the authored pixel anchor |
| `01_twisted_mire_tree`, `12_tangled_mangrove`, `16_toxic_stump` | Dry or damp banks with full support; tree canopy excluded from central worker view |
| `02_swamp_spore_fungi`, `03_acid_cap_mushrooms`, `04_violet_toastools`, `05_carnivorous_bog_mushroom`, `09_mushroom_platform`, `20_glowing_mushrooms` | Damp peat/root neighborhoods; cluster by stable local centers and leave open gaps |
| `06_acid_briar`, `11_radioactive_pod`, `17_carnivorous_pitcher` | Moist outer shoulders, outside worker and encounter clearances |
| `13_mossy_swamp_rocks` | Shale/peat transition; avoid evenly spacing rocks around the perimeter |
| `15_violet_slime_spire` | Rare small habitat accent, away from the central spire to preserve focal hierarchy |
| `14_bubbling_acid_pool`, `18_smoky_pool`, `19_toxic_spring` | Disable generic scattering in the new profile initially; their baked puddle shapes otherwise duplicate or contradict procedural pools |

Fauna retains its existing behavior and assets. Restrict initial ground spawns to reachable supported space; aquatic placement only where existing behavior supports it. A new terrain profile does not authorize new species locomotion or status effects.

## Growth and recession

Continue to use the app's authoritative workload signal. Reveal new portions of the same birth-extent field around a fixed core. Inner material coordinates, spire, stationary plants and pool boundaries do not drift. A returned candidate uses its original ID, asset and position.

Before recession removes occupied terrain, route workers inward along the still-present dry spine. Retain the connected support corridor and destination until transit completes. If no valid route exists, retain safe land and use the application's explicit recovery path. Do not teleport workers, hide active encounters or move pools beneath them. If workload reverses during transit, reconcile with current positions and cancel unnecessary removal.

Candidate fade-in requires full support plus a margin; fade-out begins before support is lost. Use separate entry/exit thresholds to prevent flicker. Root curtains attach to exposed faces and may change visibility as faces emerge, but never jump to a different random location. Missing telemetry holds the last valid workload state. Visual shrink delays must not feed back into the Hearth Beacon's workload input.

## Rendering and asset use

Use the shared projection exactly once. Material patches are top-down ground data and must be projected with the terrain. Bank-detail sprites already depict a front face: place their upper-lip anchors at projected attachment points and scale uniformly with zoom. Do not compress their pixels again or use them as collision geometry.

Use procedural masks to own pool shorelines, top outlines and cliff geometry. The supplied four bank fragments are sparse decorative accents, not a complete autotile set. Their transparent margins may overhang their owning cliff face; use local depth/occlusion checks rather than clipping every child to the top polygon. Ground flora and characters use their ground-contact depth. Test roots, foreground banks and characters near the front edge for occlusion.

The four material PNGs are finite 128 × 128 patches. They are not seam-certified and must not be repeated directly as a checkerboard. For initial integration, sample/clamp them within irregular bounded material regions or use them as references alongside existing seamless 16 × 16 tiles. Larger terrain needs a seam-safe material sampler or authored repeatable variants. Preserve shared world-anchored sampling to avoid texture swimming.

Maintain quiet pools and dry worker space. Ripples use a few stepped pixels at low contrast; avoid smooth glass reflections. Ambient spores follow damp habitats, use fixed budgets, and are visually distinct from work-completion wisps. Reduced motion disables decorative drift and ripple animation while keeping work state legible. Do not create ambient particles that look like completed-work transfers.

## Implementation order

1. Build debug masks for extent, dry spine, basin IDs, safe walkable region and habitat. Review with no textures or plants.
2. Review small/medium/large extents and a continuous cycle. Resolve safe routes and stable pools first.
3. Apply low-contrast materials and cliff facets, then the supplied detail sprites selectively.
4. Restore existing foliage/fauna through habitat rules; inspect busy combat and overview zoom.
5. Add restrained ambience after visual and movement acceptance. Cache static region/texture work and keep effects separate; measure against the same busy-archipelago baseline as the shared pass.

Return the chosen profile settings, representative seeds, debug masks, matched Hearth/swamp captures and a grow-shrink-regrow recording. No fixed performance target is claimed by this package; agree it against the current application baseline.
