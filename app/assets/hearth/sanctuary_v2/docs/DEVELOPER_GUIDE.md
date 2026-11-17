# Hearth v2 developer guidance

This package replaces the Hearth environment and destination artwork. It provides importable sprites and an authored reference layout. It does not assume a specific Rust engine or change application state, persistence or action ownership.

## Import the native exports

Use `runtime_manifest.json` and `runtime/` for the environment. Replace its legacy static Beacon drawing with `beacon_growth/manifest.json`; see `beacon_growth/README.md` for the five aligned growth stages and layered rendering option. Each entry gives a transparent RGBA PNG, native dimensions, an explicit ground anchor and an optional existing action key. Canvas dimensions are multiples of 16. Transparency is binary and every visible base-art pixel belongs to the fixed 16-color palette. Emission masks are technical white coverage maps.

The large PNGs under `sprites/` are preserved sources. They contain additional shades and, in eight cases, unwanted background haze. The supplied geometric source masks remove that haze during the reference import. Their simplified contours are intended for the delivered native sizes; inspect and refine them before making substantially larger exports. This processing, nearest-neighbor reduction and palette mapping are already baked into `runtime/`; do not apply the source masks to runtime sprites a second time.

Decode sRGB color correctly. Keep alpha straight until the renderer's normal premultiplication step. Use nearest sampling, uniform scaling and pixel-snapped final positions. Add a 1–2 texel extruded gutter if packing an atlas. Never sample across neighboring atlas entries. No sprite in this package is advertised as seamless or freely rotatable.

Placement is `top_left = projected_ground_anchor - sprite_anchor * uniform_scale`. The supplied `anchor_px` refers to the complete padded native PNG, not to an automatically trimmed bounding box. Texture trimming must update anchors by the same trim offset.

## Layout and existing actions

`layout.json` is an authored 1280 × 900 projected logical canvas. Its ground positions already include the desired visual terrace offsets. Do not subtract elevation again when reproducing this layout. One logical pixel is one native sprite pixel at scale 1. Scale the whole layout uniformly to fit the app camera; the app's high-resolution interface remains separate.

All 11 existing action keys are represented: `agents`, `archive`, `settings`, `progress`, `dispatch`, `guide`, `quests`, `home`, `work`, `codex`, `unlocks`. These keys were taken from the earlier Hearth asset manifest; adapt to the application's current routing names if they differ. The supplied source names are artistic descriptions, not proposed handler names.

The initial visual integration can replace art and placement while retaining existing action handlers and navigation. Keep hit targets at least 44 × 44 device-independent pixels and expand small monuments' interactive regions beyond their opaque pixels. Resolve ambiguous pointer targets by the same visual depth order used for rendering. Expose labels on hover/focus, and keep keyboard navigation and the regular menu available.

## Two terrain integration paths

### Fixed foundation for the first integration

Use `sanctuary_island_foundation` as the single ground-and-cliff backing layer. It contains a raised rear shelf, central steps, sparse ground detailing and the entire underside. Do not stack another full terrain fill, cliff skirt or staircase directly on those same features.

The foundation's elevation is decorative. Keep a simple walkable top polygon in logical coordinates and explicitly exclude the underside. Do not derive navigation from PNG alpha: the alpha includes cliffs, roots and upper ruins. Provide a walk polygon manually from the visible top boundary. Existing agent navigation can remain planar for this first pass.

The source foundation touches its left/right frame in places. The native export remains intentionally non-tileable. Do not use it as a repeating texture or repeatedly stretch it to simulate workload changes. The central Hearth has a stable authored footprint; the satellite growth system can remain independent.

### Procedural terrain matching the art

Use `terrain_recipe.json` as starting data, then compare against the fixed foundation. Treat the following as algorithm guidance, not already integrated application code.

1. Build a stable, low-frequency outline from a radial contour. For angle `a`, start with `r = 1 + 0.065 sin(3a + phase0) + 0.035 sin(5a + phase1)`. Map it into an ellipse with radii 490 × 220 logical pixels, then apply two local inward bites. Use a fixed seed for the Hearth; never regenerate on frame time or activity updates.
2. Quantize projected contour vertices to a 2px logical grid. Resolve duplicated vertices and validate winding before triangulation. Low-frequency shape carries the island; avoid per-vertex white noise and regular repeated teeth.
3. Divide the top into three large authored regions: rear sanctuary shelf, main court, and shallow front approach. Suggested heights are 24, 12 and 0 logical pixels. Subtract height once during projection. Ground-connected objects, shadows and collision use the same underlying region and ground anchor.
4. Keep the Beacon clearing and destination approach corridors out of the noise/decor pass. Use an approximately 65px clear radius around the Beacon; no tall objects, rubble collision or bright texture there. Spawn positions require additional agent-radius clearance from borders and buildings.
5. Make the underside from 5–9 broad overlapping rock prisms, each with a distinct top width and bottom termination. Use 70–150px hanging depths. Illuminate upper-left faces with violet stone; recesses use aubergine and ink plum. Sparse vertical faults should separate masses, not become evenly spaced stripes.
6. Fill top regions mainly with mineral green and muted violet. Use region-sized patches, then sparse 2–4px clusters. Never fill the surface with evenly distributed high-contrast single pixels. Stone patches near structures should share their material colors.
7. Connect destination approaches with a small authored path graph. Widen to 24–36px, relax sharp corners, rasterize onto the same logical pixel grid, and place sparse paving patches within it. Do not rotate the supplied paving PNG into arbitrary angles; use unrotated placements or render procedural stones in the projected surface.
8. Add retaining-wall and stair sprites where authored terraces meet. If stairs become walkable, represent them as continuous height ramps with a shared nav connection; otherwise keep them decorative and do not let agents visually walk into risers.
9. Use `fractured_cliff_face` and `broken_terrace_retaining_wall` as sparse front-facing overlays, not tiling strips. Their upper-left lighting does not support arbitrary rotation or mirroring. Hide joins with irregular overlap and a small number of roots/lichen clusters.

Cache terrain meshes/textures by seed and geometry version. Keep per-frame work for lights, animated entities and effects. Profile the actual renderer before choosing batching or light-buffer resolution.

## Depth and camera

Suggested passes: void; terrain underside and top; paving/contact shadows; rear aperture; world objects sorted by projected ground Y; foreground occluders; light/effect composition; labels and controls. The supplied layout uses explicit layers for the fixed reference, then Y order within the object layer.

Do not depth-sort by sprite center or opaque bounds. Use the ground anchor. If an agent must pass through an arch or between its supports, split the runtime drawing into rear and foreground occluder pieces or author a depth mask. The delivered whole arch is intended to sit behind the playable clearing, so that split is not required for the reference layout.

At distant zooms, reduce effect density and hide nonessential labels. Preserve the Beacon, island silhouette and each destination's interaction through the UI. Test fractional zoom for shimmer; consider snapping the scene to a logical render buffer, while allowing a smooth high-resolution camera/UI layer.

## Lighting

Use the fixed palette for base materials. Dynamic illumination can introduce intermediate blended colors, but should remain within the teal/ivory/violet families. The source sprites already contain upper-left directional shading; use a restrained ambient multiplier rather than a second strong directional-light model.

`lighting_motion.json` contains initial values, expressed as artistic tuning parameters rather than engine units. Start with neutral base visibility, then deepen recesses locally. Do not blanket-dim the entire island until workers disappear. Keep the current characters readable with contact shadows and, if needed, a subtle selection/focus rim independent of success state.

Choose tiny emission regions explicitly. The Beacon's central core is the main emitter; aligned masks for all five growth stages and their layers are supplied in `beacon_growth/runtime/emission_masks/`. Use the stage-specific `core_px` for light and wisp targets. Archive trim, books, laurel and pale stone highlights are material, not automatically emissive. Other buildings still use small procedural emitters or future authored masks. Do not use a brightness threshold across every sprite.

The aperture opening stays dark and transparent. Do not fill it with a teal disc. Any future activated portal is a separate event-driven effect behind the stone frame, with its own mask.

## Motion and activity

Buildings and terrain remain static. The Beacon now has five body forms, a common foundation and two separate crown-fragment assets. Use `beacon_growth/README.md` and the reference controller to map the existing live aggregate satellite workload onto reversible growth and recession. Keep the world ground anchor fixed. Animate crown separation with the supplied layers; do not scale the entire foundation or warp buildings.

At idle, use a small number of slow motes, mostly near the island edge or Beacon. Avoid continuous beams. The current workload signal controls Beacon form, with smoothing and hysteresis. Core modulation can add gentle activity feedback; it is not progress percentage. Combat remains tied to actual worker activity and should use restrained local contrast.

For a confirmed success, guide one wisp from its source island along a stable curved path toward the stage-specific Beacon core. Give it a teal trail and a small ivory head. On arrival, pulse the core, then dissipate the trail. This pulse does not increase or lock the growth stage. Deduplicate by the authoritative work episode/event ID. A quest wrapper and its underlying task must not produce two rewards.

Waiting for user input pauses the cosmetic encounter and shows a stable attention marker. Failure/cancellation fades the local encounter without the completion wisp. Use accessible UI labels and shapes as well as color. Reduced-motion mode replaces movement with a short static highlight; no camera shake is needed.

## Interaction states

Reuse the same base sprite for idle, hover, focus and notification. Draw a thin sage/ivory ground marker or compact label rather than swapping to an orange-lit building. Hover should not be brighter than a work success. Keep notification counts in the high-resolution UI layer, offset from doors and workers. Buildings' internal glyphs are illustrative; they do not replace accessible text.

## Acceptance captures

Capture the same camera and exposure for: idle Hearth alone; full archipelago overview; one active worker; several simultaneous workers; confirmed success arrival; waiting for input; and reduced motion. Include one view on a contrasting background during art QA to reveal edge mattes.

Check that all 11 actions remain reachable; the Beacon clearing stays usable; rear architecture does not block foreground interaction; no source halo appears; the island does not look uniformly tiled; silhouettes survive overview zoom; and lighting preserves worker contrast. Compare these with `previews/hearth_composition.png` and the action map. Runtime navigation, lighting performance and animation behavior require verification in the Rust app.

## Reproduction

Run `python3 tools/author_package.py` to rebuild environment masks, native exports, manifests and contact sheets using ImageMagick 7, then `python3 tools/build_beacon_growth.py` for the aligned Beacon layers and masks. `python3 tools/render_layout.py` assembles the gathering-stage reference; `--beacon-stage 0` and `--beacon-stage 4` produce the two extremes. `python3 tools/validate_package.py` checks both the environment and Beacon exports. The scripts use the system Arial font on macOS for preview annotations; substitute an available font path on other development platforms. The runtime PNGs and JSON manifests require none of those authoring tools.
