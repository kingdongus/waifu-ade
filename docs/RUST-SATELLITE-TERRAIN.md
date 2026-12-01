# Satellite terrain and projection

Rust satellites now share a shallow ground plane with the authored V2 Hearth.
The subsequent [swamp identity pass](RUST-SWAMP-TERRAIN.md) adds persistent pools,
habitat-aware materials and dry navigation to `poison_swamp`.
The two supplied `satellite_terrain_projection` handoff folders were identical;
this pass implements their shared geometry/projection brief using existing biome art.
The Hearth artwork, work accounting and companion capacity formula are unchanged.

## Defaults

| Concern | Setting |
|---|---|
| Projection | `(x, y, z) → (x, 0.60 × y − z)`, then the uniform camera transform |
| Upright art | Original aspect ratio, authored ground anchors, nearest-neighbor scaling |
| Shapes | Version 1; offset shoulder, bent ridge, split shelf |
| Terrain grid | 2 world units; larger multiples only for exceptionally large raster budgets |
| Protected origin | Spire sanctuary plus connected corridors to occupied clearings |
| Capacity | Existing occupant/worktree sizing; busy state does not resize islands |
| Vegetation | Fixed 112-unit cells, independent seeded candidate IDs, maximum 192 sprites per island |
| Transitions | Growth up to 48 units/s, retreat 32 units/s, outer perimeter retreat 38 units/s |
| Generation | Geometry sampled at 2-unit changes; at most two raster jobs globally, one per island |

The 0.55 / 0.60 / 0.65 probes use the same camera scale, seed and assets.
**0.60** preserves room to read workers and encounters while matching the Hearth's
shallow surface. Upright pixels and emission offsets are never depth-scaled.
Mouse dragging inverses the camera and ground projection; picking follows the
drawn upright sprite. Characters are ordered by their feet.

Projection probes: 0.55, 0.60, 0.65 from top to bottom (capture archived separately)

## Identity and resizing

`$WAIFU_HOME/satellite-terrain.json` stores each project's generator version,
seed, contour parameters and preferred worktree slots. Invalid descriptions are
regenerated; valid descriptions survive reloads. Live extents and transient fades
are derived from current membership rather than persisted. Missing core telemetry
retains the last known membership; it never means zero companions.

The contour is a nested radial field with a protected center. Connected support
corridors keep every occupied clearing on terrain. Three biome profiles adjust
the shared geometry: shallow swamp shelves, heavier crystal faces and sandstone
strata. All 14 identities retain their own existing materials and flora.

Worktree targets reserve space around the spire and other worktrees. When a
clearing must move or shrink, walkers first move inward on existing ground. The
boundary waits until they fit; rebasing its local box preserves their world
positions. Active encounters, waiting companions and dragging hold any retreat
that would remove their support. Growth that contains the old area can proceed.
The existing graph packer may translate a whole island when it needs more space;
this is distinct from island-local geometry or scenery changing identity.

Plants snap relative to the fixed origin, including at fractional extents. Their
cell/part IDs determine placement, mirroring, scale and asset choice. Catalogue
reordering changes nothing. Adding or removing an eligible asset can change the
variant selected by the stable filename hash; changing this policy requires a
generator-version change. New/lost plants fade over 280 ms, with immediate changes
under reduced motion. Only roots need terrain support; canopies may overhang.
Ceiling attachments retain their top anchor and do not receive ground shadows.

Geology uses a separate stable seed stream for broad unequal faces, faults and
bottom shelves. Ground textures and contact shadows use the same fixed origin.
The renderer retains the last completed terrain while a newer recipe is built,
coalescing intermediate requests instead of queueing each animation frame.

## Visual review

Neutral sheet: rows are shoulder / ridge / shelf; columns are seeds **7, 491,
11903**. The cyan cross marks the persistent spire origin.

Neutral landform families (capture archived separately)

The extent comparison uses split shelf seed **491**, at radii 150 / 260 / 400.

One island at three extents (capture archived separately)

All-biome sheet, left to right by row: forest, volcano, desert, cave; crypt,
crystal cavern, poison swamp, ancient ruins; cyberpunk city, clockwork garden,
abyssal seafloor, ashen cathedral; dreamscape, flesh garden.

All 14 biome materials (capture archived separately)

Native application captures: Desert (capture archived separately),
Crystal cavern (capture archived separately),
Poison swamp (capture archived separately),
busy island (capture archived separately).

Native resize sequence, condensed from alternate captured frames (capture archived separately)

The recording keeps the camera and spire origin fixed during the sequence. Cyan
labels identify individual plants. [Recorded invariants](media/satellite-terrain/resize-proof.json).

## Validation

The full Rust suite passed **169 tests** (three live-integration tests intentionally
ignored), and strict workspace Clippy passed. Automated model checks cover all three families and intermediate extents,
connected center/corridor support, projection round trips, saved identities,
crowded worktree targets, and stable plant coordinates through fractional
growth/shrink/reload and asset reordering. Work-outcome and wisp idempotence checks
also cover successful, failed, cancelled and unknown episodes. Invisible idle
encounters cannot hold a retreat while their cosmetic fade expires.

Native fake-core scenarios cover growth → shrink → regrowth with an early
reversal, disconnects, reduced motion, waiting/success/failure/cancellation,
clicking different-sized characters at fractional zoom, and dragging/release.
The resize recorder emits PNG frames and JSON positions, checking worker support,
unchanged plant coordinates, bounded pending work and eventual settling. It does
not send prompts or interact with real sessions.

Reproduce geometry sheets:

```sh
cargo run --manifest-path app/Cargo.toml --release -p companion-hub \
  --example satellite-review --locked --offline -- /tmp/satellite-review
```

Reproduce native motion and interaction checks after building `selftest,hub-profile`:

```sh
python3 scripts/smoke-hearth.py satellite-cycle satellite-held satellite-disconnect \
  satellite-reduced satellite-swamp terrain-desert terrain-crystal \
  combat-crowded combat-waiting combat-success combat-failed combat-cancelled \
  walk-alignment-click-miso walk-alignment-drag-miso \
  satellite-click-miso-0.65 satellite-click-miso-1.25 \
  satellite-click-maurice-0.65 satellite-click-stonksworth-1.25 \
  --output /tmp/satellite-native
```

## Performance evidence

Release + `selftest,hub-profile`, same Mac and fake workloads, 10 seconds each.
Draw times include startup; they are native draw durations, not measured FPS.

| Workload | Before draw p50 / p95 (ms) | After draw p50 / p95 (ms) | Peak RSS (MiB) |
|---|---:|---:|---:|
| 18 workers | 1.85 / 2.93 | 1.85 / 4.52 | 281 → 270 |
| 6 workers, camera pan | 1.91 / 2.75 | 1.95 / 4.85 | 234 → 227 |
| 36 workers, effects + pan | 3.04 / 3.74 | 2.72 / 3.89 | 309 → 288 |

[Before data](media/satellite-terrain/before.json),
[after data](media/satellite-terrain/after.json),
before capture (capture archived separately),
after capture (capture archived separately).

macOS presentation coverage was uneven: the final crowded and pan runs recorded
89/425 and 126/442 presentation/draw samples. Occlusion affects callbacks and
weights startup more heavily in these short runs. These results do **not** establish
a frame-rate or CPU-speed improvement. The effects run had 552/646 samples, a
3.89 ms p95 draw time and 18.64 ms p95 presentation interval. Seeded scenery
and culling change visible light/particle counts; raw data records those counts.

A separate 15-second, three-island resize stress run measured **13.19 ms p95 draw**,
**25.87 ms p95 presentation interval**, and **323.9 MiB peak RSS**.
Rapid simultaneous resizing still produces brief frame-time spikes. Retiring old
terrain textures, retaining unchanged layers, coalescing jobs and serving the
oldest visible terrain first keep this bounded; the initial stress implementation
peaked at 894 MiB. [Final stress data](media/satellite-terrain/resize-performance.json).

Reproduce with `scripts/bench-rust-ui.py hub-crowded hub-pan hub-effects-pan
--seconds 10 --output /tmp/satellite-perf`; run `hub-resize` separately for 15 seconds.


## Remaining art scope

This foundation establishes common geometry and projection. The subsequent
[biome identity passes](RUST-BIOME-IDENTITIES.md) add authored material patches,
front-edge art, distinct landforms and habitat rules for all fourteen biomes
(including the earlier Swamp pass). Existing sprites whose authored perspective
differs are not repainted. Very large islands reveal more geological blocks and
cap decorative sprites to keep
the renderer bounded. Wildlife perches preserve upright canopy heights, but
overhanging perches outside the safe habitat may intentionally remain empty.

## Recessed cliff faces

Satellite raster recipes now carry the authored cliff depth. Each occupied vertical interval of the projected top mask extrudes independently using the existing world-anchored geology. This supplies faces beneath rear ledges that the old frontmost-only underside strip omitted. The renderer shades each face from its own lip and depth, reserves the full extrusion bounds, and leaves genuine void beyond that depth transparent. Top-surface coordinates, navigation, terrain seeds and legacy non-satellite recipes are unchanged.

Regression coverage includes a concave two-ledge shape with an intentional gap, plus the reported swamp seed across four sizes and all 14 biomes. The saved-shape reproduction previously found 165–629 missing near-lip pixels; the corrected renderer finds zero at all four sizes. World tests: 164 passed. Reproduction log: `/tmp/cliff-fixed-proof.log`; native render: `/tmp/cliff-native/swamp-medium.png`.

Native `swamp-medium` rendering passes. The separate `swamp-cycle` smoke still fails its final settled-state assertion: the unmodified build reproduces the same failure at 45 seconds, and an experimental 90-second run also remained active. Its timing and assertions are unchanged; sizing convergence remains a separate investigation.
