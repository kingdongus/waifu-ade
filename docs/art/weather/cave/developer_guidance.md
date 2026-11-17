# Developer guidance — Cave

## Integration contract

Consume weather_profile.json and asset_manifest.json. Keep this package independent from older handoffs. Use existing island IDs, material tags, island fade, day/night lighting and world projection. Do not add buildings, collision objects, gameplay penalties or workload dependencies. The Rust reference has no engine dependency and is a tuning example, not a drop-in renderer.

## Scheduling and lifecycle

Use a dedicated stable weather seed per island, separate from terrain, ecology, encounters and resonance RNG. Persist seed and elapsed weather clock. Reference probabilities are 60% calm, 25% veil and 15% event on 900-second epochs, blended over 45 seconds with smoothstep. Identical successive selections are permitted. Avoid synchronizing all islands. Pause with the world; cull render work offscreen without reseeding. Reappearing islands resume their clock and fade effects once through the owning island's visibility.

`Weather.calm`, `.veil`, `.event` correspond to the three profile states in order. Blend weighted emitter rates rather than spawning whole pools on transitions. Particle candidates are keyed by island ID, emitter ID and candidate index; growth reveals candidates within newly eligible terrain without rerolling existing ones.

## Motion and receivers

Event motion is `drip`. Local condensation pockets rather than sky-wide weather. The preview uses explicitly marked conceptual emitter probes.

Sparse drips require real overhang or stalactite emitter sockets. Stone impacts only; pools may receive rings in a later water-mask integration.

The reference animation uses 2-second fall cycles for rain/drips and 8-second drift trajectories for the other events, with varied deterministic phases and smooth birth/death fades. In production keep velocities in world units, project positions through the same island transform as props, and rasterize final tiny sprites to the native pixel grid. The preview's pixel coordinates are not world-space tuning constants.

Require emitter sockets supplied by the terrain/prop integration. If no valid sockets exist, suppress the local event and retain calm/veil; never synthesize a sky-wide emitter as fallback. Drips must start below an overhang. Steam starts at a device vent; spores at a colony; volcanic ash at a fissure/updraft region. Probe coordinates are only illustrative.

For falling particles, solve the first receiving surface in world space, stop at that surface and sort against prop height/depth. Do not let rain pass through landmark roofs or continue into the island underside. Any solid impact sequence must be triggered by that same particle hit, not an unrelated random timer. Airborne drift can fade before contact. Foreground particles are limited to roughly one fifth of the pool.

## Surface state

Maximum normalized dampness is 0.24. Ease toward event weight × 0.24 with an 80-second rise and 240-second decay; the reference `advance_response` is frame-rate independent for a constant target over the step. Apply eligible material darkening at response × 0.15 and reflection alpha at response × 0.32, so the maximum is deliberately small. Six splash frames play once over 300 ms. Glints reflect existing light; do not add a light source. Water rings are not provided in this package. Add them only once the runtime has authoritative water masks and the existing shared ring assets are explicitly connected.

## Compositing and light

Suggested order: opaque terrain → eligible surface response → rear particles/local low veil → depth-sorted scenery and existing emission → sparse front particles → minimal front veil → labels/UI. Actual world/depth buffers take precedence over this simplified pass order. Use the native terrain projection and existing sprite anchors; weather must never change the island angle.

Masks use straight RGBA, white RGB and coverage alpha. Tint once in linear light and premultiply once if the engine expects premultiplied alpha. Nearest-filter small masks and animation frames; linear-filter low-frequency veil masks. Clamp finite veils; they are not seamless tiles. Do not stretch pixel streaks into blurred beams. Rain primitives may be replaced by an equivalent one-pixel velocity-aligned segment as in the preview.

No additive blend for non-emissive weather. Apply the normal environmental lighting to particles and surface reflections. Preserve all existing idle lights, obelisk glow and resonance reception. Shared fog extinction should combine under a single budget with World Depth & Atmosphere and Atmospheric Veils & Depth. Do not sum this package's cap on top of every existing layer.

## Readability and accessibility

The preview includes only a feathered beacon clearance; production must derive a union of projected actor/encounter rectangles, enlarged for landmark-sized enemies, plus labels and active resonance paths. Soften the mask edge over a useful screen-space margin. All UI stays above weather. Do not cut hard circular holes in fog.

Reduced motion freezes the veil and disables autonomous moving particles and splashes; it may retain a static light material response. Offer weather intensity/off controls independently from game activity. No flashes, thunder audio or camera movement is included. HTML previews default to stills and only play after a user click.

## Budgets and LOD

Reference event cap: 18 per visible island; 4 local veil patches; at most 8 simultaneous surface impacts for wet variants. Shared scene ceilings: 256 event particles, 32 impacts and 16 veil patches, including forest weather. Scale particles by projected island area, cap before allocation, stop below 100px island width, and cull hidden islands. Prioritize the focused island under budget pressure. Share GPU textures/materials across instances and pool particles. The Rust reference area scaler caps at 64; clamp its output again to the profile particle_count.

## Acceptance checks

- Compare calm/veil/event at the same dusk, composition, island size and zero work; lighting must not change.
- Exercise day, dusk and night; no particle becomes a new light or erases an idle glow.
- Test smallest and largest islands, landmark clutter and giant enemies; verify masks, sorting and label readability.
- Verify actual receiver materials, overhang occlusion, no void/underside impacts, and socket-less event suppression.
- Grow, shrink, disappear and restore the island; no particle teleport, reseed storm or double fade.
- Cross a weather epoch at 30/60/144 fps; verify continuous weights and gradual surface decay where enabled.
- Check reduced motion, weather off, offscreen culling and many-island budgets.

## Reproduction and limitations

Run tools/build_weather.py to rebuild assets and previews from included references. Run `rustc --test tools/weather_controller.rs -o /private/tmp/weather-tests` then `/private/tmp/weather-tests`. Preview output is display-space compositing, not a shader correctness test. GIFs contain 96 frames over 8 seconds; a 48-second veil cycle resets at the excerpt boundary. Static conditions show settled response rather than the beginning of a weather transition. Frame PNGs are generated for inspection but excluded from distribution archives.
