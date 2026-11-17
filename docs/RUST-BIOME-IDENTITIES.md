# Satellite biome identities

The thirteen follow-up handoffs extend the shared satellite renderer. Each is
implemented, reviewed and committed separately in the collection's order.
The duplicate folders with a ` 2` suffix were byte-identical.

Terrain overview (capture archived separately) ·
Grayscale comparison (capture archived separately) ·
Edge alpha review (capture archived separately) ·
Native archipelago (capture archived separately)

## Shared rules

Profile version 1 is persisted in each satellite description (older descriptions
default to 1). Seeded feature coordinates, material UVs and habitat candidates
are fixed in island-local space. Extent reveals them; camera movement does not
regenerate them. The 0.60 ground projection, upright sprite anchors, two-unit
pixel grid, existing work accounting and occupancy-safe recession remain shared.

Each profile supplies its own asymmetric contour, material classification,
geology and habitat rules. Connected corridors to worktrees and the protected
core take priority over peripheral cuts. There are no new gameplay mechanics.
The eight prototype PNGs per biome are imported unchanged with source art,
checksums and contracts under `app/assets/terrain/identities/<biome>`.

Finite material patches use world-anchored overlapping windows rather than
direct repetition. Sparse front-edge sprites use manifest upper-lip anchors;
their pixels are not ground-compressed. No bright-pixel emission heuristic or
new ambient particle simulation is added.

## Passes

| Order | Biome | Status / identity |
|---|---|---|
| 1 | Forest | Complete (capture archived separately): offset glade, branching root-worn earth, moss beds, leaf litter and root-backed stone |
| 2 | Cave | Complete (capture archived separately): limestone benches, two peripheral cuts, fixed fractures and damp calcite hollows; ceiling sprites omitted |
| 3 | Crystal Cavern | Complete (capture archived separately): offset mineral plates, connected cleft, directional seams and faceted undersides |
| 4 | Desert | Complete (capture archived separately): wind-shaped mesa, quiet lee sand pockets, gravel shoulders and layered sandstone |
| 5 | Ancient Ruins | Complete (capture archived separately): broken terrace groups, buried soil, moss joints and weathered foundation courses |
| 6 | Cyberpunk City | Complete (capture archived separately): clipped service decks, an open bay, subdued conduits and reclaimed planting beds; ceiling planter omitted |
| 7 | Volcano | Complete (capture archived separately): cooled basalt raft, ash pockets, columnar cliffs and fixed molten slots with shared navigation exclusions |
| 8 | Crypt | Complete (capture archived separately): low burial shelves, broken oblique stone bands, filled silt hollows and sparse lichen |
| 9 | Flesh Garden | Complete (capture archived separately): lobed membrane terrain, curved cartilage ribs, branching traces and fibrous cliffs; no moving ground |
| 10 | Clockwork Garden | Complete (capture archived separately): offset stationary brass sectors, reclaimed loam pockets and exposed iron ribs; unsupported hanging props omitted |
| 11 | Abyssal Seafloor | Complete (capture archived separately): scalloped reef shelves, a fixed sediment channel, isolated basalt vents and porous buttresses on solid ground |
| 12 | Dreamscape | Complete (capture archived separately): an open moonstone crescent, opaque cloud-silt pads, sparse mirror dust and layered mineral ledges |
| 13 | Ashen Cathedral | Complete (capture archived separately): an elongated fractured floor, unequal ash shoulders, buried lateral inlay and dark buttressed cliffs |

## Validation

Model checks use 20 seeds per implemented biome for intermediate nested extents,
protected core support, reload/material stability, habitat eligibility, persistent
plant identities and authored anchors. Native fake-core checks exercise combat
and a 45-second grow/shrink/regrow sequence with reversal, checking supported
workers, fixed plant coordinates, bounded terrain jobs and eventual settling.
They do not send prompts to real sessions.

Review sheets show seed 491 at extents 180/340/500, then seeds 7/491/11903 at
extent 340, then their material/feature masks. All use the same camera scale.
Separate grayscale and light/dark alpha sheets accompany each profile.

```sh
node scripts/import-terrain-identity.ts /path/to/forest_terrain_identity --check
cargo test --manifest-path app/Cargo.toml -p companion-hub --test identities --locked --offline
cargo run --manifest-path app/Cargo.toml -p companion-hub --example identity-review \
  --locked --offline -- forest /tmp/forest-review
python3 scripts/smoke-hearth.py identity-forest identity-forest-combat \
  identity-forest-cycle --output /tmp/forest-native
```

Native checks require a release build with `selftest,hub-profile`.

Forest foundation: workspace tests passed (three live-service tests remain ignored); Clippy passed with warnings denied. Native medium, minimum-extent combat and growth/reversal checks passed. Per-biome captures and measured growth summaries live under `docs/media/biome-identities/`.

Volcano uses the same immutable slot-distance field for materials, companion movement/dragging, encounter placement and ground fauna. The shared bounded route search also serves Swamp. Twenty-seed disk/route tests, worktree reservations, native crowded combat, waiting/recession, reduced motion and Swamp regression checks pass. Molten slots occupy under 12% of the reviewed domain; they add no damage mechanic. Full workspace tests and Clippy passed after this integration.

## Final integration checks

- 178 workspace tests passed; three live-service tests remain intentionally ignored. Clippy passed with warnings denied.
- All 390 imported files, including 104 runtime PNGs, match their handoffs byte for byte.
- Twenty seeds per profile cover nested extents, persistent habitats, reloads and the widest actor's supported route to occupied clearings. The existing asset-reordering test covers every biome.
- All thirteen native combat and 45-second growth/reversal cases passed: 2,333 recorded growth samples, all settled, with at most one pending terrain job per island. Maximum sampled worker-boundary excess was 0.044 logical units (below the 0.5-unit numerical tolerance).
- Mixed Desert/Volcano/Clockwork scenes passed horizontal and vertical pan, overview and reduced motion. A Volcano/Dreamscape disconnect check retained both islands when telemetry disappeared. Companion clicks and drags passed at 0.65× and 1.25×.

These profiles keep the shared two-unit terrain raster and 0.60 projection. Profile-local material coordinates and habitat candidates stay fixed; the outer extent reveals more of each radial birth field. Camp support corridors take priority over a profile's peripheral cuts. Only Swamp water and Volcano molten slots add material exclusions; the other seams and substrate changes remain walkable.

Dreamscape omits ceiling-bound art without an overhang and the stair/island/river props that could imply additional walkable surfaces. Other biome-specific ceiling exclusions follow the supplied attachment contracts. No new terrain emission or ambient simulation was added.


## Matched performance review

Three alternating 15-second runs per build, on this Mac, with 18 workers across
Desert, Volcano and Clockwork Garden: combat, mail, night lighting, 200% particles
and horizontal camera pan at 0.6× in a 1600×1000 window. The saved comparison
build already contained Forest, Cave and Crystal; this measures the subsequent
ten-profile expansion, not the entire change from the pre-identity renderer.

| Metric | Comparison build | All thirteen profiles |
|---|---:|---:|
| Median run draw p50 | 2.447 ms | 2.458 ms |
| Median run draw p95 | 3.246 ms | 3.070 ms |
| Run-to-run draw p95 range | 3.140–3.357 ms | 2.961–3.641 ms |
| Median peak RSS | 262.0 MiB | 263.6 MiB |
| Median process CPU time | 3.82 s | 3.84 s |
| World preparations per run | 5 | 5 |

The measurements show similar rendering cost, with run-to-run variation rather
than a consistent speed improvement. Draw timings include startup and are not
FPS; presentation coverage was about 86% of draw samples. No extra per-frame
terrain generation appeared. [Raw runs](media/biome-identities/performance.json).

```sh
python3 scripts/bench-rust-ui.py biome-identities --seconds 15 --output /tmp/identity-perf
python3 scripts/bench-rust-ui.py biome-identities --seconds 15 \
  --binary /path/to/comparison-build --output /tmp/identity-perf-before
```
