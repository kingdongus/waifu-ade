# Island weather

Weather is cosmetic and independent of work, combat, ecology and navigation. Graphics settings expose a Weather systems switch and a 0–100% intensity slider. Defaults are enabled, 100% intensity and 40% frequency; changing intensity never raises the authored budgets.

## Ownership and schedule

`companion-hub::weather` uses a separate stable hash of the project identity. Each island has its own offset clock. The frequency slider controls the percentage of epochs selecting weather; mist/event share that probability 5:3. At the default 40%, this gives the original 60/25/15 calm/veil/event schedule: configurable 3–60-minute epochs (default 15), with smoothstep transitions over the first 5% of each epoch (45 seconds at the default). `weather-v1.json` under the app home persists seeds, clocks and dampness atomically every ten seconds and on normal destruction. Missing projects retain their saved clock; returning does not reseed them. The last ten seconds can be lost on a forced process termination.

Clocks pause when the world is hidden, paused, weather is disabled, or reduced motion is enabled. Offscreen islands do not render or emit, but their weather clock advances with the visible world. Delays above 250ms are discarded: no suspension backlog. Dampness rises with an 80-second time constant and dries with 240 seconds. Dry biomes always have zero material response. Reduced motion keeps static veil/material state and removes autonomous particles and impacts from the first frame.

## Rendering

All 14 handoffs are archived under `docs/art/weather`; their checksummed masks are in `app/assets/weather`. Forest's differently shaped profile is normalized in `profiles.json`; the original is retained. Masks keep their full animation canvases and are uploaded once. GPU nearest sampling handles tiny effects without overlapping pixel stamps at low zoom; finite mist uses linear sampling.

Receiver candidates occupy a stable 30-world-unit hashed grid. Growth reveals candidates rather than shifting them. Current rendered terrain support, material fields and scenery alpha masks reject unsupported/covered receivers. Opaque canopy/roof columns suppress precipitation below them, preventing duplicate ground hits. Ground splash frames follow the corresponding drop's final 150ms, never an independent timer. No water impacts are fabricated.

Coverage textures are generated only when terrain/scenery changes. They exclude the actual terrain void and opaque scenery, and are composited before spires, actors, foreground scenery, interaction effects and labels. Weather never punches holes in the distant background. Tint follows environmental daylight; no weather lights are introduced. Calm retains the original quiet mist and tint. Veil/event states use revision-2 opacity and an eight-second drift, interpolating cached phase masks inside fixed receiver coverage. Shared sky banks replace overlapping legacy world veils and remain behind opaque ground; local mist is the only extinction applied over terrain.

Shared maxima: 768 particles (including quiet motes), 96 impacts, 16 local veil draws. Fair round-robin allocation serves visible islands; per-island limits scale with projected top area. Below 100px island width, moving effects disappear. The global particle-density preference does not multiply weather budgets.

## Deliberate integration limits

The packages explicitly prohibit invented emitter sockets. Cave condensation, Clockwork vent breath and Flesh Garden spore events therefore remain suppressed until authored overhang/device/colony sockets exist. Their calm and veil states work. Condensation cannot damp terrain without a valid emitter. Volcano updraft candidates require the existing authoritative molten-fissure field.

This pass uses matte surface darkening on eligible material fields. Specular glints and forest water rings are retained as assets but are not rendered without authoritative reflected-light direction/water receivers. No persistent ash/sand/spore deposition, foliage deformation, weather audio, lightning or camera shake is introduced.

## Verification

`cargo test --manifest-path app/Cargo.toml -p companion-hub weather --offline` checks deterministic schedules, continuous transitions, bounded clock advancement, gradual drying, persisted state and shared budgets. Companion-state tests cover settings round trips.

`scripts/smoke-hearth.py weather-<biome>` renders a forced event at zero work. Additional cases: `weather-calm`, `weather-veil`, `weather-reduced`, `weather-off`, `weather-many`. The override is compiled only with the selftest feature. Diagnostics expose particles, impacts, veils and per-island clocks in native world recordings.

## Re-seeding

Settings → Projects & biomes provides **Re-seed island** for each project. It atomically persists a new terrain seed, invalidates terrain/scenery caches, and reconciles camp/actor positions while preserving companions, sessions and project data. The chosen biome and independent weather identity remain unchanged. Save failure restores the old island and displays an error. Terrain generation signatures include the seed so stale asynchronous jobs cannot install the previous landscape.

## Visibility and growth follow-up

Weather particle slots now follow the calm/event blend instead of reserving the first six slots unconditionally for calm motes. This fixes event starvation on small or zoomed-out islands, where the entire budget could previously become invisible. A transitioning event always retains at least one slot when a budget is available. Mist remains a veil-only condition; 100% frequency still permits mist, not only particle events. Existing LOD, reduced-motion, occlusion and global caps remain in force.

Settings → World rendering now has **Island growth**, from 50–300%, default 150%. It scales ordinary floor-area allocation for each workspace and its companions. Large-character clearance is added separately and never scaled down; the minimum ordinary clearing is also preserved. Existing islands reconcile through the lifecycle controller, with stable seeds and protected landmarks. The setting changes space allocation, not animation duration. Older settings without the field adopt the larger default.

**Waifudex (completed):** the right toolbar now opens the complete roster, immediately left of the Library. Shared character cards show random-spawn eligibility and current session counts, with a separate Memories button. Portraits open an overlay showing a large portrait beside a crisp walking sprite. The sprite walks in place down, left, up and right for four seconds each, looping every sixteen seconds. Previous/next buttons and left/right arrow keys browse alphabetically with wraparound; Escape or the backdrop closes the preview and restores focus.

Latest verification: all 21 native cases passed (14 biome events, calm/veil/reduced/off, many islands, settings search and toggle persistence). Screenshots and logs: `/tmp/weather-final`. Four weather model tests and 31 companion-state tests passed.

Frequency/re-seed verification: five weather model tests, 31 state tests, the re-seed persistence/isolation/rollback unit test, and five native settings/calm/interaction cases passed. Native artifacts: `/tmp/frequency-native` and `/tmp/frequency-actions`.

Visibility/growth verification: 145 companion-hub unit/integration tests and 31 companion-state tests passed. Native checks passed for small-island events at 25% zoom (two visible particles, previously starved by the six calm slots), desert/crypt events, off/reduced/veil modes, slider persistence, and 100%/150% geometry. The same six-member seeded island grew from radius 384.3 to 446.2, preserving its seed and all six members. Artifacts: `/tmp/queue-native` and `/tmp/queue-lowzoom`.


## Bold weather and shared sky cycles

The 15 November handoffs are integrated together. The local-weather seed, frequency setting and clock remain independent from one persistent shared sky phase (`sky-cycle-v1.json`). Settings → World rendering provides **Sky cycles** and **Sky cycle duration**, 3–60 minutes, initially 12 minutes. Changing duration preserves phase. Weather systems is the master switch; Sky cycles can be disabled separately. Hidden/paused views, reduced motion, static backgrounds and frozen lighting pause the sky without catching up. The system-clock day/night option is queued separately in `FEATURE_QUEUE.md`.

The sky uses smooth, overlapping gathering/shadow/clearing envelopes from the supplied profile. Finite cloud masks use the existing world-depth projection, with stable world cells beyond the Hearth and a 32-patch ceiling on wide views. Legacy background fields/crossing fog/underside wisps are replaced while sky is enabled; rear mist and landmarks remain once. Cloud banks, radial clearing light and soft shafts stay behind playable silhouettes. Clearing masks are generated once; textures and the lightmap are reused.

A world-coordinate shadow field modulates only environmental illumination in the reusable Metal lightmap, before local lights and actual emission are added. Night illumination retains its readable floor. The field repeats spatially for distant satellites and uses one shared phase; actors, terrain and buildings sample their actual world position. Labels and UI do not sample the lightmap. No screen overlay or bright-pixel heuristic is used.

Local events use authored revision-2 counts, near/far opacity, trajectory periods, enlarged non-rain masks and 1.8× splashes. Rain strokes follow authored width/direction/length, and all impact sprites retain scaled manifest pivots. Wetting includes forest's small mist target and 0.55 matte response factor; unsupported specular/water receivers remain suppressed. Missing overhang/vent/colony sockets still suppress their local events.

Local mist phase masks are cached at up to 256 pixels wide (16 phases) and cross-faded without per-frame texture construction. Scene diagnostics include weather preparation time and cached mask bytes, sky phase/envelopes, background texture bytes, and existing light GPU timings. The renderer keeps local weather behind actors, giant enemies, spires, foreground scenery and labels so these remain unobscured; there is no added foreground haze over faces or resonance paths.

Final review artifacts: `/tmp/weather-bold-first`, `/tmp/weather-bold-qa`, and `/tmp/weather-bold-final`. The Rust suite passed 329 tests; an additional sky world-projection/budget test and focused sky/weather suites passed afterward. Native coverage includes all 14 biome events, calm/veil/off/reduced states, gathering/shadow/clearing/night, phase progression and freezing, and settings persistence. Bold event particles and mist now sample the same linear-light GPU illumination map as terrain, so the shared sky field affects them without double-applying daylight tint. Calm retains its original unlit tint behavior.

The expanded load fixture contains 60 companions on 20 distinct islands at 1600×1000 logical pixels and 35% zoom. Across 30 recorded samples, weather preparation median/p95 was 1.191/3.466 ms (47.691 ms maximum including coverage-cache construction); cached weather masks peaked at 20.10 MiB, reused atmosphere textures at 4.27 MiB. Peak sampled allocation was 234 particles, 13 impacts and all 16 veil slots, within the shared 768/96/16 ceilings. The final lightmap GPU sample was 0.361 ms (0.347 ms average) and final world GPU sample 7.620 ms; one lightmap allocation was reused. These are local fixture measurements, not a cross-device performance guarantee or full-process memory measurement. The one-time coverage bake remains synchronous; ordinary frames reuse its textures.

The final duration-control persistence check and non-rain lightmap checks passed in `/tmp/weather-bold-control-final`.

**Weather cycle duration** in World rendering controls island-local selection timing independently of Sky cycle duration. Changes preserve the current epoch and blend phase. A separately persisted schedule clock migrates existing `weather-v1.json` timestamps without a jump; particle/mist animation and wetting/drying continue in real seconds.
