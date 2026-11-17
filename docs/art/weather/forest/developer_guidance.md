# Integration guidance

## Ownership and scheduling

Weather is cosmetic island-owned state. Seed it independently from terrain, ecology, encounter and worker RNG. Persist the stable island weather seed and clock so redraws, growth and navigation do not reroll it. Neither work volume nor busy-worker count enters scheduling, density or the idle illumination floor.

The reference controller uses 15-minute epochs with weighted calm/mist/light-rain selections (60/25/15), blended over the first 45 seconds. This is an initial art tuning, not a forecast model. Consecutive identical selections naturally extend a state. Use the supplied dependency-free Rust module as a small reference; it is not wired to the app's engine types.

Advance wetness with an exponential response: `next = target + (current-target)*exp(-dt/tau)`. Use 80 seconds when wetting and 240 when drying. The maximum reference wetness is 0.35. Render the mixed weather weights, not a single abruptly switched enum. Wetness persists through the rain-to-calm transition and dries gradually. On suspension, stop particle simulation; resume with bounded emission and no backlog. Decide explicitly whether the persistent weather clock pauses while hidden; this pilot recommends that it does.

## Coordinates, receiving surfaces and rain lifetime

Sample candidate ground receivers from the island's actual top surface in ground coordinates. Use a stable spatial hash on the maximum-domain terrain, then expose candidates as the island grows. Reject holes, unsupported edges, obstacles and ineligible material cells. New size must reveal candidates rather than relocate the old set. Budget counts from projected visible area; never multiply with work activity.

For each accepted receiver, spawn above it in world height, integrate gravity/terminal fall and a small shared wind vector, then project through the existing island camera. A vertical streak's screen direction comes from the projected velocity. Do not flatten a full rain texture with the terrain ellipse or make rain originate in UI coordinates.

A drop ends on the first actual receiving surface or is culled at its lifetime/owner bounds. A canopy hit should not also trigger a ground splash. Never draw impacts on the underside, across a hole or on a transparent sprite rectangle. The offline preview uses fixed receiving probes and two broad depth layers; production needs depth or explicit occluder masks.

## Render order

1. Existing world background and distant atmosphere.
2. Island terrain albedo with material-specific wetness response and existing lighting.
3. Ground impact effects on eligible receiving surfaces, depth-tested against props.
4. Far local rain and low mist, behind relevant foliage/actors.
5. Existing props, beacon, actors and their lights, sorted using the established ground/depth rules.
6. Sparse near rain and very weak foreground mist with readable-region protection.
7. Resonance/interaction effects according to their current occlusion contract; always keep the actual UI above weather.

This list describes relationships, not a replacement of the renderer's queues. A depth buffer or per-object depth-aware composition is preferable to treating every far drop as behind every object. Ground masks must follow actual terrain boundaries and projection. Use current visual bounds for giant enemies, not old small-character assumptions.

## Mist and existing atmosphere

The two supplied mist PNGs are finite white coverage masks reused from the approved veil package. They have transparent edges and are not seamless tiles. Tint to desaturated sage/mineral green. Clamp sampling outside the texture to transparent, never repeat it. Use linear sampling for mist; nearest sampling for the small pixel effects.

Mist transmission is `T = product(1-alpha_i)` and combined coverage is `1-T`. Share a combined local cap of 0.12 with any already-present veil over the island; the foreground contribution stays at or below 0.035. These are tuning probes. Do not let each atmosphere system independently consume the whole allowance. Apply protection to actor faces, interaction labels, the beacon core and active resonance paths. The preview's feathered central clearance is only an art proxy; derive protection from live objects rather than shipping a fixed circular hole. Use feathered signed-distance masks at runtime.

Use premultiplied source-over in linear light. PNG files store straight RGBA coverage; premultiply once at upload or in the shader. Coverage is scalar data and must not receive an sRGB decode. Existing haze under islands may continue independently, but avoid duplicating its texture or multiplying owner fade twice.

## Surface response

- Loam: gentle darkening, sparse short impact ticks; no mirror sheen.
- Moss: slight darkening, minimal splashes and no uniform specular film.
- Exposed stone/roots: selected small wet highlights, following the surface projection and actual light direction.
- Existing water only: use the six-frame water-ring sequence; orientation and flattening come from the ground tangent plane.

The reference darkening maximum is about 5.25% at wetness 0.35. Small reflection strokes use opacity up to 0.112, confined to material and light eligibility. Preview highlights are illustrative, not a substitute for actual roughness/normal information. Do not scatter glints uniformly or spawn permanent geometry for puddles. Keep scene exposure and idle emission fixed across weather states.

## Particle assets

`asset_manifest.json` lists paths, fixed canvas sizes, pivots and samplers. These are **individual PNG masks, not sheets**. Unlike the enemy sprites, effect frames intentionally share canvases with transparent borders: those borders support filtering and stable impact registration. Do not crop each effect frame independently.

Rain streaks are vertical templates to orient with projected velocity. Splash frames 00–05 occupy 300ms total. Water-ring frames 00–05 occupy 600ms total and keep the same central pivot. Small wet-glint masks are material reflections; they are not additive lights. Mist masks use smooth alpha; other assets use sparse pixel coverage. Tint all masks through the shader using the profile's restrained palette.

## Budgets, visibility and reduced motion

At the reference 220,000 square pixels of visible top area: cap at 64 rain streaks, 8 simultaneous splashes, 4 mist patches and 6 motes per island. At most 22% of streaks belong to the near layer. Global starting caps are 256 streaks, 32 splashes and 16 mist patches; allocate fairly across visible islands and prioritize the focused island without starving others. Pool particles and reuse textures. These are visual budgets, not measured frame-time guarantees.

Below 100px projected island width, use static mist/material response and disable precipitation and splashes. Offscreen islands emit nothing. On shrink or disappearance, stop new emission and retire existing particles through the owner's visibility. Apply owner fade exactly once to the final island weather contribution. It must reach zero when the island vanishes.

Respect reduced motion from first render: no moving rain, motes, impact sequences or foliage sway. Keep optional static mist and wetness, and offer a weather-off setting. No lightning, flashing, camera movement or storm audio is part of this delivery.

## Preview and live acceptance

Open `previews/index.html` to compare calm, mist and light rain at the same camera, light and scenery positions. GIFs are 8-second real-time excerpts at 12fps; long-period mist resets on replay. The stills are settled-state examples, so the wetness difference is not a suggested instant jump. The offline renderer blends in display space and uses proxy depth/materials; match the intent in the engine's linear-light pipeline rather than copying pixel values blindly.

Acceptance in the app: test zero activity; dawn/dusk/night; one and many visible islands; tiny and large extents; foreground foliage and giant enemies; labels and resonance; reduced motion; pause/resume; island removal; and rain ending with gradual drying. Verify no impacts occur in the void and no duplicate canopy/ground impact is emitted. Confirm the weather changes no gameplay, worker, navigation or ecology state.

## Rebuild

The included offline build uses Python 3, ImageMagick 7 and macOS Swift/AppKit for correct alpha composition. These are preview tools, not runtime dependencies. Run `python3 tools/build_weather.py`. The font path in the script defaults to macOS Arial; replace it on other systems. The included scene references make the study self-contained. Run `python3 tools/validate_weather.py` afterward. The Rust reference can be checked with `rustc --test tools/weather_controller.rs -o /tmp/forest-weather-tests` and then running that executable.
