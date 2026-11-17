# Acceptance and validation

## Package evidence

The user reviewed the animated cloud-sea, traveling-shadow and clearing study and requested a developer handoff. The packaged viewer retains the exact reviewed rendering code with image paths relocated for portability. Image hashes/dimensions, required paths, profile envelopes, source equivalence, Rust controller tests, and archive checksums are checked separately. See `validation.json` and `rust_test_results.txt` for recorded results.

## Live application checks

- At fixed camera, light and zero work, the cloud sea is visible in the void, a broad shadow travels across the Hearth, and a clearing visibly thins clouds and warms environmental light.
- Verify all three effects at ordinary viewing size and at zoom extremes. Confirm production cadence feels calm; the 24-second review is accelerated.
- Place multiple islands at different world coordinates. Confirm one shared shadow traverses them spatially without synchronizing their local weather or restarting the sky cycle.
- Run the sky alongside all local weather variants, including Bold mist and rain. Preserve contrast, scene depth and a shared extinction allocation; avoid duplicate veil instances.
- Check midday, dusk and night with the existing lighting system. Actual emissive sources and the idle light floor survive the shadow; the clearing does not wash out actors, labels, beacon cores or resonance paths.
- Test live actor masks, large enemies, roof/overhang geometry, island undersides and moving camera projection. The precomposited reference silhouette is not an acceptance substitute.
- Cross the cycle boundary and each envelope edge at 30, 60 and 144 fps. Pause/hide/resume, navigate, change focus and add/remove islands. No jump, restart, rapid catch-up, or stale receiver mask.
- Verify reduced motion and sky-off settings from first render, including persistence across navigation. No autonomous illumination transitions when frozen.
- Record frame time, fill rate/overdraw, texture/render-target memory, and blur cost on target hardware with the maximum visible islands and local weather. No production performance limit is certified by this package.

## Completion gate

Attach in-engine captures of the three moments, a multi-island shadow pass, day/night coexistence, accessibility checks, and performance measurements. This handoff supplies the art direction and reference math; it does not claim live application integration, approved production cycle duration, or measured rendering performance.
