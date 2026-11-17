# Beacon growth and recession

The Beacon reconstructs itself as the current aggregate satellite workload rises, then settles back into a ruined stump as that workload falls. This replaces the single static Beacon in the first v2 handoff. It is a reversible visualization of the ADE's existing signal, not a permanent upgrade or lifetime achievement level.

## Delivered artwork

- Five assembled transparent sprites in `runtime/stages/`: dormant, stirring, gathering, resonant and ascendant.
- All stages use **128 × 256 pixels** and the same **ground anchor (64, 244)**. The bottom foundation pixels are identical across stages.
- `runtime/layers/shared_foundation.png` plus five body layers on the same aligned canvas.
- Two detachable 32 × 32 crown-fragment sprites, with center anchors (16, 16).
- Five full-stage emission masks, five body masks and two fragment masks. Masks use white RGB with alpha coverage; they do not contain bloom.
- `manifest.json` contains paths, source hashes, core targets, fragment placements and controller defaults. Paths in this manifest are relative to this folder.
- `workload_controller.rs` is a standard-library-only Rust reference for smoothing and stage hysteresis. It is not wired into the application.

The eight agreed palette anchors and eight existing midpoint shades remain unchanged. The original v2 Beacon body supplies the gathering stage and common foundation. Four other bodies and the two crown pieces were created with the built-in image tool. Source images and the exact prompts are retained.

![Five aligned growth stages](previews/five_growth_stages.png)

## Choose one rendering route

**Simple integration:** draw a single assembled stage at `world_ground - (64, 244)`. Blend between aligned stages over approximately 0.45 seconds. Blend their emission masks with the same weights. The whole sprite must not scale to communicate growth: the foundation stays fixed and the silhouette changes above it.

**Animated integration:** draw the shared foundation once, then an aligned body and its independent fragments. Body layers use the same ground anchor as the foundation. Fragment centers are specified in full-stage pixel coordinates: `fragment_world_center = world_ground - stage_anchor + center_px`. Subtract the fragment's own scaled anchor to get its top-left. Follow the manifest's scale for each instance. Emission masks use exactly the same transforms as their associated layer.

Never draw assembled stages and their layers together. For a stage transition, linearly mix premultiplied RGBA in an intermediate buffer, or use an equivalent correct compositing implementation. Simply drawing two overlapping translucent foundations with ordinary over blending can brighten or ghost the base. The layered route avoids this by drawing the base once.

The supplied GIF is a stepped review of the five silhouettes growing and receding. It is not a prescribed game animation or a simulation of the Rust controller.

## Workload mapping

Use the **existing signal that currently drives Beacon size**. Preserve its aggregation, workload weighting and treatment of waiting/finished satellites. Normalize it to [0, 1] at the integration boundary if needed; do not replace product semantics with a guessed task-count formula. Document the chosen range in the app's adapter. These art assets do not require access to or changes in the task system.

Suggested normalized boundaries are 0.15, 0.35, 0.60 and 0.82. Start with hysteresis of 0.025 on either side. To grow past a boundary, exceed boundary + 0.025; to shrink back, fall below boundary − 0.025. Initialize the controller from the current valid signal so startup does not play a fictitious buildup.

Smooth the input using `u += (target - u) * (1 - exp(-dt / tau))`, with a 1.2-second rise time constant and 2.2-second fall time constant. These are tuning defaults. The Rust example caps a single update to 0.25 seconds after a pause and holds the last valid target when telemetry is unavailable. A valid zero is allowed to decay to dormant. Missing telemetry is not evidence that work stopped.

The smoothed value can continuously control light radius/intensity and crown separation between discrete silhouettes. Suggested core intensity is `0.08 + 0.28*u`, with radius `12 + 28*u` logical pixels. Actual renderer exposure must be tuned in the app. Keep the darkest dormant state readable.

For detachable pieces, interpolate their stage-local centers and scale during the same 0.45-second transition. A fragment that enters or leaves should fade from/to its previous/next crown vicinity; it must not fly from the world origin. Reused shard instances have stable IDs based on their order in `fragments`. Do not mirror them, because their directional shading is baked. The keystone first appears at ascendant. Optional bob is at most 1 logical pixel and is disabled for reduced motion.

If a new requested stage arrives during a transition, finish the current short transition and then use the latest requested stage; do not queue every intermediate request. Large workload jumps may go directly to the appropriate target silhouette. The smoothing and thresholds prevent ordinary boundary chatter; they are not progress estimates.

## Success feedback remains separate

Confirmed successful work can still emit the existing completion wisp and a brief core pulse. That pulse does **not** increment growth, lock a stage or prevent recession. Deduplicate success effects with the app's work episode/event ID. The Beacon's core target moves vertically with stage, so use `core_px` from the manifest and interpolate it during transitions instead of the old fixed `core_uv`.

Emission masks only select narrow material channels and the small core. Their white coverage must be tinted teal or pale spectral gold in the renderer; it is not white light by default. Stone highlights, sage trim and the common foundation remain non-emissive. Fragment masks are sparse at native size; do not amplify them until they dominate the main core.

## Integration with the Hearth layout

The world ground anchor remains the existing Beacon position. In the reference layout this is (650, 565). Replace the legacy 96 × 144 sprite's drawing, not its world placement. The new canvas is taller to accommodate the largest stage; never recenter by the current opaque bounding box.

Keep the 65px ground clearing. Growth is vertical and does not alter the foundation footprint, walkability or collision radius. The largest stage must remain in front of the rear aperture but behind any foreground worker according to the established ground-depth policy. Its source sprite height must not affect depth sorting.

Reduced motion preserves the same workload semantics and stages, with no bob or traveling particles and an immediate or brief opacity-only change. Loss of telemetry should be communicated by an accessible UI state rather than shrinking the monument as if work had ended.

## Validation and handoff

`python3 ../tools/build_beacon_growth.py` reproduces the exports. `python3 ../tools/validate_beacon_growth.py` checks pixel transparency, palette membership, mask alignment, equal foundations, increasing silhouette height and metadata. The Rust helper can be tested with `rustc --edition=2021 --test workload_controller.rs -o /tmp/beacon-growth-tests` followed by that executable.

The source cutout mattes are simplified for these native sizes. Review them before creating much larger exports. Live workload wiring, transition compositing, occlusion, emitter exposure and worker readability require a check in the actual Rust app.
