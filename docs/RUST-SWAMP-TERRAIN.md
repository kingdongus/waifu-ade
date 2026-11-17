# Swamp terrain identity

The Rust `poison_swamp` profile now uses persistent dark pools, wet silt banks,
fibrous peat, damp moss and exposed violet shale. Eight supplied images are
imported unchanged, with their manifests, checksums and handoff contracts in
`app/assets/terrain/swamp_identity`. Other biomes retain their existing materials.

Native swamp (capture archived separately)

## Profile and movement

The shared 0.60 ground projection and two-unit raster grid remain authoritative.
Upright flora, spires, characters and upper-lip bank fragments keep their original
aspect ratios and anchors. The island's existing contour and capacity rules remain;
the swamp's shelf is 8% wider. Shallow blunt cliffs use peat caps, discrete shale
strata and sparse authored root/bank attachments.

Profile version **1** is stored alongside the satellite seed and geometry version.
Older descriptions default to profile 1 and write it on their next save. Fixed
384 × 320 ground-unit cells define irregular lobed basins, with independent hash
streams for materials and details. Cell borders, a bent dry spine and the 72-unit
core stay dry. Growth reveals these fields without rescaling or reseeding them.

The same water mask governs rendering, worker spawning, walking, dragging,
encounter placement, ground fauna and foliage. The widest current worker is
Gilgamesh: 29 units of half-width plus four units of clearance. Worktree targets
reserve a dry 64-unit encounter area connected to the origin. Wanderers reject
unsafe steps; recession uses a bounded route search. If no route exists, the
terrain remains supported. Waiting/active encounters and dragging still hold
retreat. Existing compact-encounter fallback cues remain available where a large
companion and enemy cannot both fit.

Reeds and cattails prefer wet banks, fungi damp shoulders, trees supported peat,
and rocks shale transitions. Lotus placement requires water and receives no land
shadow. Generic baked pool props are disabled. Existing fauna, spire behavior and
ambient effects remain; no animated water or additional particle simulation was
introduced in this pass.

Finite material patches use overlapping, feathered windows with fixed world UVs,
nearest source sampling and restrained contrast. They are never directly tiled
as a repeating checkerboard. Static terrain still uses the bounded asynchronous
raster cache; camera motion and walking do not regenerate materials.

## Review evidence

The first row below shows seed 491 at extents 180 / 340 / 500. The second row
shows seeds 7 / 491 / 11903 at extent 340 without foliage. The last row shows the
same support masks: blue water, ochre silt, pale core, green ground safe for the
largest worker, and muted purple clearance margins.

Materials and navigation masks (capture archived separately)

Grayscale (capture archived separately) ·
small native island (capture archived separately) ·
large native island (capture archived separately)

Across 20 seeds, medium extents averaged **25.1% water** (11.9–32.3%), and large
extents **23.5%** (13.1–29.5%). Tiny islands averaged 0.8%; worker/core clearance
takes priority over water coverage. [Measurements](media/swamp-terrain/materials.json).

Condensed native grow–shrink–regrow recording (capture archived separately)

The 45-second native run includes an early reversal and checks 145 snapshots:
stable plant positions, no unsupported or submerged worker, bounded raster jobs,
and eventual settling. [Recorded proof](media/swamp-terrain/resize-proof.json).
Cyan plant IDs and the fixture's “gone” labels are test instrumentation.

Validation: **173 Rust tests passed**, three existing live-integration tests
ignored; strict workspace Clippy and asset checksum checks passed. Additional
native checks cover normal and wide companions in combat, waiting encounters,
dragging/release at 0.65× and 1.25× zoom, reduced motion and disconnected telemetry.
Twenty seeds also exercise nested extents, reload stability, largest-worker
routes, habitat eligibility and connected worktree/encounter reservations.

## Performance and limits

The 18-worker, three-swamp scene includes combat, ambient wildlife, lighting,
mail and 200% particle density. The 12-second final run measured **5.00 ms median /
8.62 ms p95 native draw**, **241.4 MiB peak RSS**, three cached terrain rasters and
four world preparations. [Raw measurements](media/swamp-terrain/performance.json).

The saved pre-change binary stalled its animation callback while macOS was not
presenting the window; its combat workload never activated, invalidating a direct
speed comparison. This pass also fixes that stall with a 240 ms housekeeping
fallback, without adding a second display-rate animation loop. The final run had
no presentation samples, so these timings are **not a measured FPS claim**. GPU
presentation smoothness still needs a foreground review on an active display.

The supplied assets are prototypes. This first profile deliberately keeps pools
static and navigation planar; there are no elevation changes, poison damage,
waterfalls or new aquatic movement rules. Very crowded worktrees retain the
existing label-overlap limitations.

## Reproduce

```sh
node scripts/import-swamp-terrain.ts /path/to/swamp_terrain_identity --check
cargo test --manifest-path app/Cargo.toml -p companion-hub --test swamp --locked --offline
cargo run --manifest-path app/Cargo.toml -p companion-hub --example swamp-review \
  --locked --offline -- /tmp/swamp-review
python3 scripts/smoke-hearth.py swamp-small swamp-medium swamp-large swamp-cycle \
  swamp-waiting swamp-reduced swamp-combat swamp-wide-combat \
  swamp-drag-0.65 swamp-drag-1.25 swamp-disconnect --output /tmp/swamp-native
python3 scripts/bench-rust-ui.py swamp-busy --seconds 12 --output /tmp/swamp-performance
```

Native checks require a release build with `selftest,hub-profile`. They use an
isolated fake core and never send prompts to real sessions.
