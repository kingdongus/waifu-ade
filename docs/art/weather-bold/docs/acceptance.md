# Acceptance and validation

## Included evidence

The user reviewed the Bold gallery and requested this handoff. All 28 Bold veil/event animations were rebuilt; all 42 Bold-directory GIFs contain 96 frames. The other 42 GIFs are preserved Original comparisons. The package validator checks asset hashes, dimensions, pivot bounds, GIF timing and changing frames, gallery media paths, relative Markdown links, and checksum coverage. The Rust test report records controller checks. See `validation.json` for the results actually obtained.

Visual spot checks covered suspended marine particles, mist, rain, and vent plumes, with gallery switching between Original and Bold. This is not an exhaustive in-engine review of 14 biomes.

## Application acceptance

- Compare all three states at the same island size, camera, light, and zero activity. At ordinary viewing size the veil must be distinguishable from calm and the event from veil without zooming in.
- Verify each biome's characteristic motion, emitter eligibility and tint. Preserve the original quiet calm baseline. Check forest, rain biomes, local emitters, and free-drift biomes individually.
- At dawn, midday, dusk and night, retain scenery legibility and the existing idle-light floor. Weather particles must not become additive lights or override environmental lighting.
- Test actual receivers, canopy/overhang occlusion and no void/underside impacts. Check scaled impact pivots at different zoom levels. Confirm missing local emitter sockets suppress that event.
- Protect labels, worker/actor faces, landmark-sized enemies, beacon cores and resonance paths with live feathered masks. Check layered fog with existing world atmosphere; no duplicate extinction allowance.
- Grow/shrink islands, change focus/zoom, remove/restore owners, and hide/resume the world. No reseeding, relocating old candidates, backlog bursts or doubled owner fades.
- Cross an epoch boundary at 30, 60 and 144 fps. Weather weights blend continuously and wet surfaces dry gradually after rain. Workload changes must not alter weather.
- Check a single focused island and the maximum supported visible-island count. Record frame time, memory, allocated particle counts and fog coverage on target hardware. Revise provisional shared budgets based on these measurements.
- Verify weather off and reduced motion from initial render, and zero moving emission for offscreen or sub-100px islands. The autoplay review gallery does not satisfy this application requirement.

## Completion gate

Integrating engineers should attach runtime captures for all biomes plus the many-island performance results. Asset/controller validation alone does not complete renderer acceptance. No application, performance, GPU shader, audio, gameplay, or accessibility integration has been claimed by this handoff.
