# Developer guidance

## Integration and anchoring

Replace only this biome's legacy pillar draw. Preserve its persistent instance ID, world ground point, island lifecycle binding, selection state and sorting key. Reserve the common foundation support footprint before adopting the new art. Do not regenerate flora, shift landmarks or change island geometry to accommodate it. Base art is straight-alpha RGBA, binary coverage, nearest sampling. Tint illumination after sampling in linear light; premultiply once if required by the renderer. Do not stretch a sprite to make a new growth stage.

For each full-stage image, screen_top_left = project(world_ground) - anchor_px * camera_scale. Use logical asset pixels before device-pixel scaling. Keep world positions continuous and use the application's final pixel snap. Anchors follow an occupied bottom pixel and differ between tightly cropped frames. Do not assume bottom-center is the same pixel in every stage.

For transitions, render the two body layers at their body_anchor_px and the shared_foundation at its own anchor_px. The body anchor may lie below the body image bounds; that offset is intentional. Render the foundation ONCE after the bodies, not once per stage. Full-stage PNGs are convenient flattened versions; do not draw them alongside the shared foundation. Blend outgoing/incoming bodies over 1.2 seconds with smoothstep. In production a complementary world-locked dither dissolve can avoid double silhouettes; the supplied GIF uses alpha compositing as a timing reference, not exact production shader behavior.

## Structural growth

Consume a normalized per-island work signal from the engine; do not infer activity from enemy count or island screen size. Clamp finite values to [0,1]. Preserve the current state through brief missing telemetry, then ease toward idle if stale. Use a six-second EMA: smoothed += (input-smoothed)*(1-exp(-dt/6)). Promote dormant to awakened above .35, awakened to ascendant above .72. Demote ascendant below .58, awakened below .25. Require five seconds continuously beyond a threshold before a transition. Reset dwell when the condition breaks. Only take adjacent stage transitions. Freeze a transition target until its dissolve completes, then reevaluate. Persist the settled stage across reloads.

The supplied growth GIF compresses stage holds into a 12-second demonstration; it does not demonstrate the production dwell timing. Ground support and surrounding instances stay fixed through growth and contraction. The entire pillar fades with its island's materialization layer; emission and particles must use that same island visibility multiplier.

## Independent activity response

Whirlwind activity uses a separate 1.5-second EMA. Enable the high-activity effect above .75 and disable below .60, fading its density over 1.5 seconds. This may occur at any structural stage; the high preview happens to show ascendant. Zero activity keeps the dormant core and a very faint local ground light, with zero mandatory particles. Do not multiply baseline light by activity.

Use deterministic per-island seeded spawn phases. No synchronized pulses across islands. Suggested low/high budgets are 3/18 live particles, hard cap20 per island and120 visible across the world; reduce distant islands first. Recycle particles and instance draw calls. Cap catch-up spawns after a pause, cull offscreen systems and retire particles when an island disappears.

## Whirlwind trajectory

Let u = age/lifetime in [0,1], theta = phase + TAU*1.5*u, r = 22 + 9*sin(PI*u). In world ground-plane coordinates use x=r*cos(theta), z=r*sin(theta), vertical_height=12+82*u. Apply the same camera projection used by the island. For the supplied screen-space test, x=ground_x+r*cos(theta), y=ground_y-vertical_height+.32*r*sin(theta). Scale the orbit height down for dormant and awakened if it overwhelms their silhouettes; retain the same world origin. Opacity = .48*sin(PI*u)^.7 at high activity. The curve begins and ends at zero coverage. Never inflate the effect radius with island diameter.

Dreamscape: dream petal and star sliver silhouettes with restrained #D5A7F5 core-colored motes. Suggested lifetime 6.4 seconds. Material fragments remain dimmer than the core. Keep at least half the orbit visually empty, without a continuous ribbon. The 120-particle world budget is shared across ALL biomes, including the first three handoffs. Reuse the existing scheduler; never allocate a separate global cap per package.

Split particles behind/in front using their ground-plane depth relative to the pillar, not their screen y after height is applied. The preview splits by sin(theta); production must also test other scenery depth. Draw UI and combat-critical feedback above the effect. Reduce front opacity if actors overlap, and avoid masking characters with bright particles.

## Emission and idle light

Each white-RGB mask uses alpha as coverage and has EXACT full-stage bounds. Use the same UVs, anchor and scale as its full-stage counterpart. Never crop masks independently. The masks select the localized core only, not gold trim or all bright facets. Interpolate emission between stage masks with the same transition weights. Never add both masks at full intensity. Body-only rendering still samples the full-stage mask at the full-stage anchor.

Suggested core gain .33 at idle, up to .56 during high activity; ground contribution .055 to .08 in this preview. These are normalized art-direction values, not physical units or engine exposure constants. Calibrate in the engine so the core remains visible at dusk and restrained at midday. Use the existing local-light path, surface/height occlusion and world visibility. A soft footprint light must not bleed across a cliff into void or light unrelated overlapping islands. Bloom is optional and small; avoid halos erasing the hard silhouette. Satellite emission remains below the Hearth reception peak.

## Resonance handoff

Keep the existing transport path and Hearth reception. On an actual confirmed energy-transfer event, allow at most two orbit motes to peel away from near the current core and hand them to that system. Rate-limit to one departure group per three seconds. Cosmetic travel must never emit work/completion events. The preview uses a timed departure toward the right solely to illustrate the motion; production must use the real Hearth direction and event stream. Do not spawn a second beam or duplicate the existing received-energy pulse.

## Accessibility and verification

Reduced motion disables orbit, spin and traveling particles. Keep a static core and a slow anchored stage dissolve. The HTML viewer respects prefers-reduced-motion and offers pause and 100%/200% controls; GIF files themselves autoplay in ordinary image viewers.

Before release check native and 200% rendering, all three stages at one unchanged ground point, day/dusk/night and zero activity, threshold chatter, activity spikes without growth, growth without a whirlwind, large actors and labels, overlapping cliffs, island fade-out and reload. Confirm the global budget and one foundation draw per island. This handoff is not a Rust engine patch and does not certify application integration.


## Biome-specific stage direction

Dormant: low crescent socket with small core, no floating fragments. Awakened: medium incomplete crescent with one floating fragment. Ascendant: A pale lavender stone crescent folded around a dark empty central oval, broken lower arc and two small suspended porcelain fragments, a tiny PINK LILAC star core inside the void. Clear crescent silhouette, no surrounding stars or mist.

The native sizes and core coordinates in asset_manifest.json are authoritative. Emission is confined to the reviewed aperture; pale trim is reflective material. Other biomes and the original three pillar packages remain unchanged.
