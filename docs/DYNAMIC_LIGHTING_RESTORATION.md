# Dynamic lighting restoration

Implementation of the `dynamic_lighting_restoration` handoff, 2026-11-13.

## Audit

The surface pass was present: `hub/lighting.rs` publishes a GPUI `WorldLighting`,
`metal_renderer/lighting.rs` maintains a reusable RGBA16Float illumination map,
and the polychrome sprite shader decodes sRGB, multiplies material by illumination,
then encodes sRGB. Cached terrain is unlit material, not a baked time-of-day image.
Text, controls, source masks and contact shadows are outside this multiplication.
Exposure is fixed; there is no automatic adaptation or bloom postprocess.

The actual faults were binding and tuning:

- Idle spire emission was explicitly zero, and spill was multiplied by that zero.
- Spire spill followed its elevated source pixel instead of its ground origin.
- Beacon spill also followed the rising core, with only 0.08 baseline gain and a
  12-unit baseline radius. Its source overlay began at 0.10 opacity.
- Building sources selected Tavern, GuidePlaque and Workshop, rather than the two
  authored archive/cloister assets. They had no explicit entrance emission masks.
- All light footprints were screen circles. Broad optional crystal rules selected
  props by filename without an explicit source mask.

The current Rust app has manual morning/day/dusk/night presets and 1.1-second
smooth transitions. There is no automatic time-of-day clock, timezone mapping,
or directional sun/shadow cycle in this path. Those systems were not invented
by this change. Contact shadows and baked upper-left shading are retained.

## Runtime policy

Linear ambient gains are morning `(0.64,0.61,0.73)`, day `(0.95,1,0.96)`, dusk
`(0.50,0.44,0.65)`, night `(0.26,0.30,0.46)`. Existing brightness and time controls
still apply. Any transition, including night to morning and midway reversal,
starts at the current interpolated value.

Swatches are decoded from sRGB and divided by their largest linear channel;
intensity controls energy once. This normalization is intentional: using raw
swatch brightness as a second gain weakened the first probe on dark materials.
Compact falloff is `max(0,1-distance²/radius²)²`. The sum of local gains is capped
per channel at 1.4 independently of ambient, then multiplied by the receiver
material. Output is clamped to the existing SDR range. No base-art blur is added.

| Source | Resting gain | Ground radius | Vertical projection | Emission opacity |
| --- | --- | --- | --- | --- |
| Beacon | 0.65 | 64, rising smoothly to 80 | 0.50 | 0.35, rising to 0.65 |
| Satellite spire | 0.65 | min(40, island radius × 0.4) | shared satellite projection (0.60) | 0.25 idle; 0.35–0.45 working |
| Archive/cloister | 0.35 | 22 × instance scale | 0.50 | 0.25 |

The final radii exceed the handoff's initial probes because the source bases hid
much of those smaller pools. Beacon and building spill use teal `#70B7AD`;
Beacon body emission and the entrance inlays use spectral gold `#E3D7A3`.
Spire color still comes from the biome manifest. Successful-work envelopes and
accounting remain the existing ones. Idle light is steady and has no aerial halo.
Reduced motion retains resting light and the existing static success response.

Beacon surface light binds to the fixed building base; its layered source masks
still share the visible stage mix, shard transforms and nearest-neighbor sampling.
Spire surface light binds to the island origin; source emission retains its
48×64 mask and original upright transform. The named source disappears when its
owner leaves the layout. No terrain regeneration is needed to change time/light.

## Authored entrance coordinates

`lighting::resting_entrance` binds exact runtime asset paths, independent of
occupancy and iteration order. Pixel rectangles are half-open. `entrance_mask`
creates only these 12-pixel regions and clips alpha to the source art; it does
not threshold sprite brightness. Emission is drawn immediately after its owning
building, so later foreground scenery covers it.

| Runtime asset | Inlay rectangle | Ground threshold | Sprite anchor |
| --- | --- | --- | --- |
| `archive_of_echoes.png` | `(94,123)–(98,126)` | `(96,161)` | `(96,168)` |
| `cloister_library.png` | `(110,76)–(114,79)` | `(112,100)` | `(112,106)` |

The central cloister doorway was selected after the native capture showed the
left doorway obscured by foreground architecture. Threshold positions use the
sprite's uniform instance transform; camera zoom is applied once. No source is
substituted if either asset is absent. The ruined arch remains dark at idle.

## Reproducible review

`scripts/smoke-hearth.py` has `restoration-*` cases for all four times, individual
Beacon/archive/cloister/swamp ON/OFF pairs, base/ambient/spill/emission/final
isolation, and all 14 biomes at day/night. They use isolated fake core/settings,
reduced motion and fixed lighting. No user sessions or settings are modified.

Lab-only environment controls (`--selftest` or `WAIFU_LIGHTING_DEBUG`):

- `WAIFU_LIGHTING_PASS=base|ambient|spill|emission|final`
- `WAIFU_LIGHTING_EMITTER=beacon|sanctuary:archive|sanctuary:guide-plaque|spire:<project-id>|none`

The renderer has no bloom postprocess; the resting cases also have no decorative
spire halo. Thus these ON/OFF comparisons do not rely on bloom.

Run `restoration-proof` against the capture directory to save absolute difference
PNGs and `receiver-metrics.json`, with physical receiver/control coordinates,
mean linear-luminance differences, mean RGB lift, void and UI controls. Its fixed
review viewport is 1180×860 logical pixels at 2× display scale. `lightmap-proof`
compares the elliptical falloff and overlap cap against a CPU reference for
0–128 lights and 25/50/100% buffer resolutions.

## Scope of receiver protection

The existing sprite shader multiplies only visible sprite material; transparent
pixels and the unlit void do not receive light. Compact spire pools stay within
the reserved central clearing, and the two building pools are constrained to
entrance thresholds. This is a local 2D approximation, not a new shadow system.
The shared lightmap does not carry island-owner/depth IDs. Arbitrarily overlapping
islands or a new wall crossing a pool would require explicit receiver ownership
or occlusion masks before claiming strict isolation in those arrangements.
Likewise no whole-island opacity fade exists in this renderer; adding one later
must apply its envelope to local light as well as base/source draws.

## Measured verification

The four fixed night ON/OFF receivers pass with no bloom. Physical coordinates
and raw differences are in `receiver-metrics.json` beside the captures.

| Emitter | Mean linear luminance increase | Mean RGB increase (0–255) |
| --- | --- | --- |
| Beacon | 0.039733 | 21.093 |
| Archive | 0.008671 | 7.035 |
| Cloister | 0.006499 | 5.115 |
| Swamp spire | 0.007550 | 8.697 |

All four sampled control regions, void regions and toolbar regions have exactly
zero signed luminance difference. Absolute-difference PNGs are also generated,
so a signed mean cannot be the sole evidence. The receivers are below/outside
source inlays, not the source pixels themselves. Normal-size images were reviewed
in addition to these numbers.

77 `companion-hub` tests pass, including existing work-accounting, reconnect,
growth/reversal, asset alignment and projection coverage, plus new steady-idle
and entrance-mask tests. The native lightmap CPU/GPU comparison passes all 39
light-count/resolution combinations, with maximum error 1/255 per channel.

Same-machine before/after captures (`lighting-night`, `lighting-load`):

| Measurement | Idle before → after | 24-worker/3-island busy before → after |
| --- | --- | --- |
| Visible lights at sample | 4 → 3 | 21 → 6 |
| Mean Hub CPU frame, ms | 0.04 → 0.05 | 0.09 → 0.09 |
| Mean light-pass GPU, µs | 768 → 109 | 2767 → 2477 |
| Last world GPU frame, µs | 7346 → 2760 | 3114 → 14097 |
| Light buffer allocations | 1 → 1 | 1 → 1 |
| Reused light frames | 247 → 238 | 0 → 127 |
| Terrain cache, KiB | 0 → 0 | 1285 → 1285 |
| Pixel cache, KiB | 24287 → 25624 | 14313 → 15095 |

These are single-run diagnostics, not stable benchmark distributions: the last
world-GPU sample varies substantially and the busy sample increased. No general
GPU performance improvement is claimed. Broad optional crystal lights were
removed, so the light-count decrease is deliberate; every visible spire retains
its resting source. The half-resolution 1180×860 RGBA16Float lightmap uses about
7.74 MiB, unchanged. Small entrance masks add cached rasters; terrain memory is
unchanged. The 128-source GPU test exercises deterministic overlap limiting
separately from the representative app scene.

Review artifacts for this run are under `/tmp/lighting-restoration-before`,
`/tmp/lighting-restoration-after`, and `/tmp/lighting-restoration-lightmap.log`.
They are local verification output, not imported source art.

All 28 biome day/night captures passed native smoke assertions and were visually
reviewed in `biomes-day-night.png`. Each pair has matching camera, zoom, terrain
generation/cache size, workload and Beacon stage. The sheet lists day then night
for each biome, in the order recorded in `biomes-day-night-order.txt`; full PNGs
remain beside it. Dreamscape retains pale material detail, Desert stays warm,
and the dark Crypt/swamp/Volcano terrain remains legible.

Native stage cases `awakened`, `radiant`, `ascendant`, `uncapped` cover stages 1–4;
the idle captures cover stage 0. `beacon-stage-shrink` and `swamp-cycle` also pass.
The four cropped `restoration-*-detail-off-on.png` images show OFF on the left,
ON on the right, at native captured pixel size. The proof checks every pixel in
the control/void/UI regions for exact equality, not just their average.

Final native state regressions also pass: `lighting-reduced`, `combat-failed`,
`combat-cancelled`, and `combat-historical`. Failed/cancelled episodes and
historical completions still produce no victory accounting or replayed ceremony.
