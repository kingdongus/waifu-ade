# Migration and renderer integration

## Import and replace

Use `replacement_map.json` to map each existing weather package to `biomes/<id>`. Read its `asset_manifest.json` and `weather_profile.json`. State IDs and runtime PNG IDs are retained; replace visual tuning atomically with the renderer changes. Old foreground-opacity caps, the 64-particle reference helper ceiling, and the original 256-particle scene limit can otherwise silently erase the bolder direction.

The profile schema is an engine-neutral handoff contract, not a serialized engine component. It normalizes forest to an ordered three-state array like the other biomes. Map `states[0..2]` to calm, veil, event; the old forest profile used a dictionary. Do not deserialize it with the old forest schema unchanged.

Runtime mask pixels remain white RGB with straight coverage alpha. Tint once, decode color separately from scalar alpha, and premultiply once for a premultiplied renderer. Use nearest sampling for pixel effects and linear sampling for finite mist masks. Clamp mist outside its bounds; never tile it. Import source dimensions and pivots from each manifest. Scale both dimensions and pivots together in production; do not recrop frames or independently center them.

The PNGs in `references/` are already tinted offline reference images. Do not tint them a second time or ship the preview scene geometry as actual receiver data. Only biome `assets/` contains the runtime masks.

## Scheduling and state

Persist an independent stable island weather seed and elapsed visible-world clock. Keep 900-second epochs, 60/25/15 percent state selection, and a smooth 45-second transition. Consecutive identical selections may extend a state. Workload, busy-worker count, terrain growth, and redraws must not affect selection or density. Pause the clock with the world; resume without a particle backlog.

Blend emitter rates and veil strength continuously from the three weights. Bold veil strengths are `[0.08, 1.0, 0.8]`, multiplied by the per-patch opacity inputs. Calm is visually frozen to its original preview; do not apply the bolder mist tuning to calm if that changes the accepted baseline. The controller retains state scheduling; the application decides how to blend old calm mist into Bold veil/event layers.

Advance material response with `target + (current-target)*exp(-dt/tau)`, using 80 seconds to wet and 240 to dry. The event target is the biome's `response_max`. Forest retains a 0.025 veil target; other veil targets are zero. A zero response maximum disables this system entirely. Preserve receiver/material eligibility; dry events do not accumulate deposits. The offline images depict settled event response, not a frame-by-frame wetting transition.

## Particles, motion, and surfaces

Use the per-biome profile's count at 220,000 square pixels of projected visible top area. The reference Rust budget accepts the profile cap explicitly; it does not retain the old fixed 64 ceiling. Pool instances and allocate the shared scene budget after applying island visibility and projected-area scaling.

Apply near/far opacity 0.88/0.68 before lifetime fade and readability attenuation; about one fifth of candidates occupy the near layer. Rain/drips use the profile's stroke geometry, not the non-rain mask scale. Other event masks use 2.5× scale, except vents at 5×. The source retains each biome's trajectory: lateral skimming, suspended drift, falling ash, rising steam/spores, or fissure updraft. `tools/render_weather.swift` is the exact offline motion reference, including offsets and fade curves. Convert art-pixel distances through the application's world/art scale instead of copying them into device-pixel simulation.

Use stable island/emitter/candidate keys. New terrain reveals eligible candidates without moving existing ones. The included scene JSONs expand deterministic reference candidates; they are not navigation geometry or valid runtime emitter coordinates. Drips require overhang sockets, steam requires vents, spores require colonies, and volcanic ash requires fissure/updraft regions. Suppress a socket-based event when no eligible emitter exists; do not scatter it over the sky as fallback.

Sample and project particles in world space with the current island camera. Rain ends at the first real surface, including canopy/roof occluders. Impacts are triggered by that same hit and inherit the receiving surface tangent and material. No underside/void hits, duplicate canopy-plus-ground impacts, or uniform glints over moss. Surface highlights follow actual lighting and material eligibility.

## Fog, depth, and light

Compose terrain/material response, eligible impacts, rear event particles and low veil, depth-sorted scenery and actors, sparse foreground particles, foreground veil, then labels/UI according to the existing renderer's depth contract. The study's broad two-layer sorting is not sufficient for production occlusion.

Main mist patches use 0.52 opacity with 42-art-pixel drift amplitude; the foreground patch uses 0.16 and 30 pixels. Both use an 8-second period. These are per-patch inputs, not combined extinction caps. Aggregate transmission with `T = product(1-alpha)` across existing atmosphere and weather. Establish one shared extinction allocation; do not independently add the full allowance of every atmosphere subsystem.

Derive soft clearance masks from live actor silhouettes/bounds, giant enemies, labels, the beacon core, and resonance paths. The supplied central clearance mask is a preview proxy. Preserve visible fog at the periphery without a hard circular hole at the center. Apply the owner's fade once to the final weather contribution.

Use source-over compositing in linear light. Keep day/night illumination and existing idle emission authoritative. The brighter tint is not emissive and must not introduce new light sources. The offline AppKit display-space composition is a visual reference, not a shader math reference.

## Budgets and accessibility

`integration_contract.json` proposes an initial 768 moving event-particle / 96 impact / 16 veil-patch shared budget for evaluation. These are unmeasured starting limits, not validated performance guarantees. Tune using the application's target hardware and many-island test. Allocate fairly, favor focus, and reduce background-island density first. Keep particle contrast and size legible rather than returning every island to nearly invisible opacity. Do not silently keep the old 256-particle global cap while claiming the reference density has been matched.

Offscreen islands emit nothing. Below 100px projected width, use static mist/material response only. Reduced motion disables moving particles, impacts, and drifting mist from the first frame; weather off disables the whole contribution. Never tie these controls to work activity. Stop new emission on owner disappearance and retire surviving particles through its visibility.

## Preview differences that must not become runtime bugs

- Original and calm GIFs are archived comparison inputs; only Bold veil/event states rebuild through the shared Swift tool.
- The updated mist period divides the eight-second excerpt, but not every particle motion is mathematically periodic at the wrap. GIFs are excerpts, not proof of seamless runtime motion. Ignore inherited small captions describing the old long-period mist.
- Offline impact timing is a candidate-phase probe (six frames over 150ms), not a collision solver. Ship real particle-hit timing. The old solid-impact duration was 300ms; revision 2's stronger study uses 150ms.
- Offline scaled splash placement keeps the old 7px Y offset. Production must scale the manifest pivot with the 1.8× sprite scale to keep impacts attached to the surface; this is an intentional correction to the preview's registration approximation.
- Material darkening and glints use response × 0.55 in the study, bounded by per-biome response; these are proxy marks, not a uniform wetness overlay. Surface lighting/material masks take precedence.
- The original forest-specific wetness-in-mist intent remains in the integration profile even though the shared Bold preview renderer displays material response only during its event state.
- Profile fields record all changed common inputs; the offline renderer still contains literal art constants. Changing a profile alone does not retune every draw operation. Use the source as the exact reproduction reference and bind the documented fields in the production implementation.
