# Developer integration and migration

## Ownership and compatibility

Add one hub/world sky-cycle state alongside the existing atmosphere renderer. Persist its phase independently of island weather, terrain RNG, activity, ecological growth, and worker counts. All visible islands sample the same moving light field in world coordinates, with spatially different illumination; do not restart the cycle when an island appears or focus changes.

The package adds a shared system rather than replacing `weather_surface_response_revision_2`. Reuse the existing world-depth and atmospheric-veil textures by ID/hash. Avoid rendering the old veil instances and these new banks independently at full opacity. Reconcile them in a single scene atmosphere allocation; the existing rear mist is included once in the reference composition.

The profile is engine-neutral documentation, not a ready-made engine serialization schema. The JavaScript is the exact art reference; its literal constants are transcribed into `sky_profile.json`. Changing the JSON alone does not change the offline viewer. Bind these parameters in the production implementation.

## Time and transitions

Use a normalized cycle with a configurable production duration. The study samples 90 seconds; the review control multiplies elapsed display time by 3.75. Keep review speed out of shipped world timing. A production interval longer than 90 seconds can use `study_time = normalized_phase * 90` without changing envelope shapes.

Each envelope is `smoothstep(a,b,t) * (1-smoothstep(c,d,t))`. Use the profile's separate gathering, shadow and clearing envelopes, not an abruptly switched three-state enum. `tools/sky_controller.rs` provides a dependency-free reference sampler, including the shadow center position and a configurable-duration mapping.

Pause the clock when the world is hidden or paused, and resume without catching up an elapsed particle/event backlog. The viewer caps frame deltas at 100ms as a simple demo safeguard; production should follow the authoritative world clock. Phase wrap should be visually continuous. Do not use the UI's textual phase boundaries as rendering thresholds.

## Coordinates and cloud placement

The profile's positions, dimensions, 18px ray blur, and drift amplitudes are art-space values for a fixed 1920 × 1080 study. Map them to world-space depth planes, camera projection and the renderer's art scale. Do not paste these screen rectangles into an arbitrary live viewport.

Retain distant/middle landmark depth, then cloud banks behind the playable island silhouettes. The five cloud-sea instances each draw a base and a crest. Base opacity rises with the gathering envelope; both base and crest thin by `1 - 0.48*clearing`. Two large background fields and one crossing veil add depth around the distant ruins. The peak new cloud-texture draw count is 13 in this reference; this is a structural count, not a performance budget guarantee.

The masks have straight RGBA white color and scalar coverage alpha. Tint once, treat alpha as linear coverage data, and premultiply once if required by the renderer. Use linear sampling and clamp outside finite mask bounds to transparent. They are not seamless tiles. Preserve existing pixel-art sampling for actual scene sprites. The manifest's centered pivots describe the masks; the profile instances use top-left rectangles.

As the live camera pans/zooms, clouds should maintain stable world depth and broad drift rather than appear glued to the screen. Keep near cloud occlusion below the playable silhouette. Validate actual overhangs and undersides; the supplied RGBA layer is only a composition reference.

## Moving shadow and clearing

The reference shadow is a wide gradient centered at `-700 + (t-19)/37*3300`, gated by the shadow envelope. It is drawn source-atop the playable RGBA layer. In production use the equivalent moving environmental-light attenuation field on eligible world receivers. Include relevant satellite surfaces under the same field and project consistently with the camera. Do not shade labels, UI, or the entire screen with a uniform tint.

The clearing's radial glow and softened shafts are behind the playable layer. Warm surface illumination follows the same clearing envelope. Use the actual environmental lighting pipeline and depth/occluder masks; do not add a flat warm overlay above actor faces, emissive sources and UI. `screen` blending in the browser is an illustrative display-space composition, not the required production light equation.

Preserve day/night as the base light state. Modulate its environmental contribution and retain a minimum readable floor. Existing emission and local lights remain authoritative. The preview restores pixels with `R>170, G>170, B>110, R>1.06*B`; this is a warm bright-pixel heuristic, not a reliable teal/ivory emission classifier. It may preserve ordinary bright stone and miss actual lights. Never ship it: use the established emission masks and light buffers from the existing lighting handoffs.

## Coexistence with local weather

Do not couple local rain/mist/events to the sky phase, and do not force all islands into the same weather state. Local weather and the shared sky sample the same scene lighting but keep separate scheduling and emitters. This package adds no hub-wide precipitation or new surface wetness.

Allocate fog extinction once across world haze, shared cloud banks and local mist where they overlap. The profile opacities multiply mask coverage; they are not combined opacity ceilings. Derive readable-region protection from live actors, giant enemies, beacon cores, labels and active resonance paths. A clearing may brighten the scene without washing out local precipitation or its contrast.

## Performance and lifecycle

Reuse textures, tint/material instances and render targets. Avoid rebuilding tinted textures, scanning full-frame pixel data, or allocating canvases every frame in production. The browser caches tinted masks and derives its heuristic restoration mask once; port the intent to the existing GPU renderer, not its Canvas implementation. The study uses full-size offscreen surfaces and blurred polygons and has no measured GPU budget.

Cull cloud instances outside the camera, fade atmosphere through its correct world/owner lifecycle, and keep one sky state across viewport changes. Test fill rate, blur cost and combined local-weather overdraw on target hardware before selecting resolution and pass budgets. Lower background atmosphere resolution or simplify shafts before sacrificing readable contrasts across every effect.

Reduced motion freezes autonomous cloud drift and lighting transitions at a suitable static phase; weather/sky off removes the added contribution. A manual review scrub is separate from automatic motion. Preserve user settings independently of workload and persist them through navigation. No flash, lightning, audio or camera motion is included.

## Preview boundaries

The review composition shows the existing Hearth plus distant ruins only. It does not prove a live global shadow crossing multiple satellites. The clearing capture includes review controls and is illustrative, not a runtime screenshot. The file `mist_broken_ribbon.png` remains a loaded legacy dependency but is not drawn by the new cycle; reuse the existing rear-mist layer rather than adding another ribbon.

The original preview's clock/status stops updating while Sky cycle is disabled even though its internal clock may continue. Treat that as a viewer limitation, not desired product behavior. The production sky-off lifecycle and time policy should be explicit and consistent with the world clock.
