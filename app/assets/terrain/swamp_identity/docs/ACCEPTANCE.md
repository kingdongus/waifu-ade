# Swamp terrain acceptance

Review the shared geometry implementation first, then compare this biome profile using fixed seeds and a repeatable workload sequence. File-level asset validation is not application acceptance.

## Required captures

| Capture | What it must demonstrate |
|---|---|
| Small, medium and large, same seed and camera zoom | A stable inner terrain layout with expanding peripheral banks; no whole-island scaling |
| Three different seeds at medium extent | Related wetland identity with distinct shoulders and basin arrangements |
| Terrain without spire, flora, fauna or particles | Swamp recognition from wet/dry composition and shelf geology alone |
| Grayscale overview | Water masses, dry spine and underside remain distinguishable |
| Swamp beside v2 Hearth | Same apparent ground plane and consistent actor scale |
| Navigation and habitat overlays | Water and support masks agree with visible material boundaries |
| Busy worker scene at smallest allowed extent | Reachable encounters, readable workers and no decoration covering action |
| Edge sprites on light and dark backgrounds | Correct straight-alpha handling, no matte rectangles or clipped roots |

Capture at normal working zoom and overview zoom, plus integer zooms used by the app. Include one low-motion/static-effects view.

## Growth and movement checks

- Grow, shrink and regrow continuously. Record the sequence at unchanged camera zoom. Persistent landmarks, material samples and candidates retain positions and IDs.
- Test reversal while a worker is moving inward. Terrain and its connected escape route remain supported until transit completes.
- Test stationary workers, active encounters, waiting workers and every existing movement class near a pool or the outer edge.
- Missing telemetry holds the previous valid state. A real zero may trigger normal recession; it must not erase occupied support.
- Visual support retention does not change work totals, completion events, spire wisps or central Beacon workload input.
- No new pool appears under a stationary actor. No previously visible inner pool relocates to satisfy a percentage target.
- Returning foliage uses the same asset and position. Alpha/eligibility thresholds do not flicker during small extent oscillations.
- Picking, shadows and actor anchors remain aligned after camera pan/zoom. The center spire remains fixed and retains its existing interaction/collision behavior.

## Geometry and sampling checks

Use automated checks where supported by the implementation:

1. For each profile test seed, sample the full extent interval densely and at every geometry topology event. Earlier land is contained in later land before occupancy-retention overlays.
2. Actor-radius-eroded walkable ground connects the core to all enabled worker/encounter areas. The protected route graph is rooted at the spire and emerges parent-first.
3. Basin masks do not intersect core or route reservations. Repair decisions are deterministic and stable across extent/reload.
4. Material masks partition visible top ground with no holes or overlapping incompatible classifications. Pool boundary rendering uses the same basin boundary as navigation.
5. Ground assets remain supported by their conservative footprints; tree overhang is allowed only for canopy pixels, not roots. Water-only candidates obey explicit water eligibility.
6. Seed/profile/version produces identical stable fields and candidate IDs after reload, independently of animation timing and unrelated flora variant additions.
7. No direct repeated patch seams, material swimming, alpha fringe rectangles or sawtooth perimeter noise at the supported zooms.

Try at least 20 representative seeds for automated geometry checks, including tiny extents and near-minimum necks. Include the actual worst-case actor radius and encounter size, rather than a nominal point agent.

## Art acceptance

The swamp needs a few clear pools and a continuous natural dry spine, not a dense archipelago of tiny puddles. No circular platform, radial paved plaza, universal luminous water, continuous moss border or symmetrical pointed underside. Water coverage targets may be missed when worker safety requires it. Existing violet/acid flora should feel grounded in habitats without repainting it into the Hearth palette.

Pool animation and ambient particles remain subordinate to workers and work-transfer effects. Compare busy-archipelago CPU/GPU time, memory, geometry rebuilds and navigation updates against the current baseline on the same machine. Tune caches and effect budgets before broad rollout.

## Developer return package

Return selected profile values, generator version, test seeds, matched captures, growth recording, geometry-test results, measured performance difference and unresolved visual issues. Identify any proposed behavior change separately from art integration. The source concept is not proof of these checks.
