# Distant discoveries and exceptional skies

Extends the shared sky cycle with the November 15 `hub_distant_discoveries_cloud_depth` and `hub_exceptional_skies` handoffs. Source profiles are retained in `app/assets/sky`; runtime values are mapped into the existing world-depth projection. Existing coverage textures are reused. Preview composition images are not runtime assets.

## Depth

The authoritative far aqueduct and escarpment replace their legacy instances while sky cycles are enabled. Their anchors remain fixed. The aqueduct's broad transmission window and nearby opening flanks share the 24–42–61–80 study envelope. The escarpment uses 2–12–20–33. Middle cloud banks retain the original shared cycle; far haze, a depth bridge and faster near ribbons add differential motion. The configured 3–60 minute duration remains authoritative.

Near ribbons render behind live playable geometry, after the other atmosphere layers. This conservative depth ordering provides exact silhouette protection for growing islands, props, actors and encounters without stale screen masks or another atmosphere buffer. It also means ribbons never cover the visible front of cliffs. Existing camera depth conversion is retained; no camera motion is introduced.

## Exceptional events

Approved starting defaults: one 20% selection attempt in the 59–74 study-second clearing window, at least two ordinary cycles between events, and a 180-second event duration. Eligible event types have equal weight, avoiding immediate repetition when alternatives exist. Moon and aurora are eligible only at dusk/night; silver edges are eligible anytime. Ordinary outcomes consume the attempt. There is no workload trigger, notification, or missed-event replay.

`exceptional-skies-v1.json` persists the active event and elapsed time, world seconds, RNG state, next eligibility, ordinary-cycle count, previous phase, last event, and consumed attempt. Critical transitions save immediately; ongoing time checkpoints with the sky clock. The event checkpoint includes its matching sky phase and is authoritative on restore, preventing a crash between file renames from reopening a consumed selection. Selection never resets ordinary sky or island weather. Reduced motion, frozen lighting/background, hidden/inactive Hub and sky/weather off pause progression. Disabling distant scenery also removes its event occlusion. Off suppresses event rendering.

Moon surface/craters and silver alpha-edge coverage are generated and cached once. The moon stays fixed as its transmission window expands. Moon and aurora coverage use the authoritative far-landmark silhouettes at the same fixed art transforms; all live playable geometry naturally occludes the background pass. The aurora is a procedural fragment effect with two smooth ribbons and restrained curtains, without per-frame CPU images or extra render targets. Silver banks and cached rims share transforms and fade together. No event adds a foreground light or modifies exposure.

The background sprite material gains two per-instance vectors for transmission and procedural effects. Ordinary sprites initialize them to zero. All finite sky masks reuse the existing texture atlas and draw path. Sky texture instances are capped at 48, plus retained middle landmarks/rear mist; static generated textures total under 2 MiB.

## Verification

Controller tests cover persistence, exclusive events, ordinary outcomes/cooldown, daytime eligibility, frame-rate agreement, fixed landmark geometry, zero-strength suppression and bounded draws. Static coverage tests verify deterministic generation and transparent occlusion. Native smoke cases cover each event, sky-off, reduced motion and discovery phases at 12/48/70 study seconds. Test event forcing is restricted to selftest builds and does not modify the persisted scheduler.

## Native results

Nine focused controller/coverage tests, four existing atmosphere regressions, and ten native smoke scenarios pass. Runtime captures: moon (capture archived separately), silver (capture archived separately), aurora (capture archived separately). [Atmosphere measurements](media/sky-extension/atmosphere-metrics.json) record 0.156–0.527 ms p95 CPU preparation, 4.85–5.59 MiB cached textures, and 42–52 draws including retained scenery in these captures.

The [busy-scene benchmark](media/sky-extension/busy-metrics.json) uses 36 active companions, local weather, particles and camera pan. These process/lighting measurements are not presentation FPS or complete GPU frame timings. No additional lightmap allocation is introduced.
