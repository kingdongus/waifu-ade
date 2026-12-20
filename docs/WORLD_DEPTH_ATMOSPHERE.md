# World depth and atmospheric veils

Workshop → World rendering → Distant scenery controls the background, veils,
motion and **Sky visitors**. Turning off veils retains the depth scenery and
rear mist. Turning off distant scenery restores the procedural Interstice.
Reduced motion freezes background translation and parallax.

Sky visitors cross behind the islands about twice an hour by default. The
slider sets an average from one to six encounters per hour of watching the Hub.
Slide it to zero to switch visits off. Reduced motion, a still background or
disabled distant scenery hide visitors and pause the wait. See
[Island undersides and sky visitors](adr/island-undersides-and-sky-visitors.md)
for the timing and art rules.

## Assets and composition

`app/assets/atmosphere` contains the visitor sheets alongside six original depth PNGs and four original veil
coverage PNGs, with the source manifests/profiles and a SHA-256 inventory. No
source pixels were edited. Coverage alpha supplies the density directly; the
redundant grayscale density images are not loaded. Textures are decoded once and
retained, rather than rasterized/resampled each frame.

Draw order is existing void/stars → two broad haze fields → far ruins → crossing
fog → mid fragments → rear mist → eligible underside wisp → existing world and
UI. This uses the GPUI image pipeline with explicit unlit tint/alpha. Local
lights, success pulses and workload never drive the background. Day/night
strength follows the existing ambient controller. Silhouettes use nearest
sampling; finite soft fields use linear sampling. Crossing fog matches the
underlying void gradient.

Runtime sizes adapt the handoff's 1920-wide reference at roughly 0.65 logical
scale. Constants live in `companion-hub/src/atmosphere.rs`; source profiles remain
provenance rather than a second live configuration system. The four new veil
strengths are scaled by 0.85, so even their hypothetical full-density overlap is
`1 - product(1 - alpha) < 0.40`. Each asset appears at most once. There are at
most ten sprites total (usually nine); the underside wisp is omitted unless its
fixed center is near a real underside, and omitted with more than three islands.

## Placement and readability

A versioned identity in `WAIFU_HOME/background-depth-v1.json` holds an independent
seed/reference. Deterministic, sparse world cells provide scenery during long
pans. Existing visible identities take priority until they leave the viewport;
viewport-edge fading and a 450 ms arrival fade soften culling. Camera projection
uses the supplied independent parallax/zoom exponents. Resize never rerolls the
seed. A floating-origin change can translate the stored reference together with
the camera without changing projected positions.

Drift is translation only, with stable independent phases: rear mist periods
150–240 seconds, veils 180–260 seconds, maximum offsets 18×7 logical units before
zoom. No opacity pulses or texture wrapping. The active clock stops when the
Hub is hidden/unwatched or motion is disabled; elapsed gaps of 250 ms or more do
not cause catch-up jumps. Individual offscreen instances retain phase through
the shared active clock. Restarting the app restarts that clock, but preserves
composition identity.

Foreground artwork now occludes the rear atmosphere through its actual alpha and
scene order. The earlier rectangular protection masks were removed: their padded
island/building bounds cut visible holes in distant ruins, including above island
glows and through transparent sprite padding. Background scenery remains continuous
behind arches, foliage, light pools, and labels. Underside-wisp placement still uses
terrain bounds, but those bounds no longer suppress other background layers.
Selftest diagnostics retain an empty `masks` array to catch regressions.

## Verification

Native captures and diagnostics: `/tmp/background-review`. `comparison.png`
shows before/depth/combined by column, day/night by row. The final optimized
shader comparison is in `/tmp/background-final/comparison.png`. The
`background-proof` example checks fixed opaque building/ground/UI interiors:
555,560 pixels are byte-identical per lighting preset across all three passes.
The proof is scoped to these sampled regions, not a claim that every foreground
pixel in every layout has been exhaustively compared.

The smoke cases in `scripts/smoke-hearth.py` cover paired day/night frames,
18-project overview, 20 workers on the largest island, 600×620 and 1800×700
windows, frozen/reduced motion, horizontal/vertical panning and zoom. Existing
Beacon lighting on/off and building-hover tours also pass. Model tests exercise
identity, projection, distant cull/re-entry, rebase, finite texture borders,
day/night invariance of placement, caps, and a 260-second drift interval.
The full Hub suite passed (108 tests before the additional cull/re-entry test),
as did all 26 state/settings tests.

To reproduce the real-time long run:

```sh
python3 scripts/smoke-hearth.py background-drift --output /tmp/background-review
cargo run --manifest-path app/Cargo.toml -p companion-hub --example background-proof --offline -- /tmp/background-review
```

The background is cosmetic: no navigation, actor, terrain, lighting receiver,
work state or hit target is added. The Metal implementation is native-only;
there is no browser/mod renderer port in this handoff.

The real-time run recorded 245 native frames over 264.13 seconds of active drift.
After the test harness's first three seconds of camera settling, the largest
sample-to-sample movement was 0.757 logical pixels. There were no identity wraps
or sudden drift steps. `drift-proof.json` records the measurement. The arrival
camera movement is intentionally excluded from a fixed-camera drift assertion.

Decoded texture memory is bounded at 4,478,464 bytes for all ten assets; the
review scene loaded 3,778,048 bytes (nine assets). Its median background update
was 75 µs during the long capture. Final serial capture snapshots reported whole
world GPU times of 3.04 ms with depth off, 1.93 ms for depth only, and 4.42 ms for
both layers. These noisy end-frame samples include the entire world/light pass,
not an isolated background benchmark. No additional render target is allocated;
the per-scene mask uniform is 2,064 bytes. Transparent texture pixels skip mask
work. Production performance should still be checked on other target hardware.
