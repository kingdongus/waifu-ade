# Hover and Uber implementation

## State composition

Bind Uber to the authoritative character flag. It remains independent of Working/Resting/Finished, HP, connection/presence and card visibility. Merely closing or scrolling the Party window must not change Uber or system sleep prevention.

Hover target = `focusWithin OR (pointerWithin AND NOT disabled)`. Moving from portrait into a child button must not drop the card highlight. Keep button-level hover/press/focus styling as well. Disabled pointer interaction suppresses hover, but any valid keyboard focus stays visible; Uber remains visible regardless. On touch, do not latch a fake hover after a tap.

Normal: no effect. Hover: ivory outer edge and nameplate/portrait edges. Uber: crimson outer/inner seam, pale corner incisions, underlight and embers. Uber-hover: render both colors, ivory above crimson; add the extra ember slots. Do not recolor the character, flood the stats or move/scale the card. Overlay layers must ignore pointer input and accessibility traversal. Keep semantic UBER text and normal focus outlines.

## Timings and formulas

`effects_profile.json` is the tuning contract. `tools/effects.js` is a pure sampler with coordinates relative to card top-left; its particle positions already include the outward gutter offset. Pass logical width/height and monotonic active animation time.

The approved preview uses `gain += (target - gain) * min(1, dt / .14)`. The portable helper uses the frame-rate-independent equivalent `1 - exp(-dt/.14)`. Here .14 is a **time constant**, not a promise to complete the fade in 140ms: ~63% of the difference is covered in 140ms, ~95% in 420ms. Retarget from current gain on interrupted pointer/focus changes.

Uber pulse is `.91 + .09*sin(time*pi/2)`: four-second period, .82–1 multiplier. Multiply the crimson outer (.82), inner (.38), and corner (.85) alpha by that pulse. Underlight remains steady. No flash events or lightning occur on cards. Enabling Uber exposes the badge/light and starts the loop; disabling removes crimson and particles immediately while retaining hover/focus. This matches the approved state comparison's scope; no unapproved activation burst is added.

Base ember slots: 16. Hover adds 10, with their opacity multiplied by hover gain. Seed is `fract(i*.61803398875)`, lifetime 2.2 + seed*1.1 seconds, rising 60 + seed*65dp with sinusoidal lifetime alpha. The helper contains exact placement, sizing and colors. Do not allocate particles every frame or use fresh random noise every frame. Production may offset the seed per stable character ID so several cards do not synchronize; keep the demonstrated ranges. Offscreen cards need no local simulation/draw work.

## Renderer order and clipping

1. Existing stone/portrait/content rendering.
2. Crimson seams, sparse corner cores and below-card underlight.
3. Small embers in side gutters.
4. Ivory outer/section edge highlights for pointer/focus.
5. Native semantic text and control focus rings above any potentially overlapping effect.

The comparison uses an overlaid canvas, but all geometry avoids content interiors. Production can use UI render layers or an atlas. Compose each mask at final size, then apply the profile's colored soft blur; do not repeatedly blur sliced corners/edges independently. Keep the base card stationary and preserve all hit targets.

Reserve up to 24dp visual bleed, with the outer compositing layer clipped to the scroll viewport. Do not clip particles to the card interior. In dense rows, clip each card's effects to a safe local gutter/cell and never paint over adjacent card content. Higher windows, dialogs and menus occlude all card effects. The comparison's 28dp spacing is for reviewing four columns, not permission to change the production grid spacing globally.

## Performance and lifecycle

Suggested initial production cap: 104 visible particles across the Party window. Prioritize focused/hovered visible Uber cards, then distribute remaining slots among others. Keep steady crimson cues on all Uber cards even when particle budget is exhausted. Preallocate/pool particles, cache masks at their current size, recompute geometry on resize rather than each frame, and batch atlas draws. This budget is a starting integration constraint, not a benchmark claim.

Stop work for hidden windows/offscreen cards. Freeze local visual time when the app is backgrounded and resume without catch-up bursts. Pausing the comparison freezes animation time; hover/focus stays responsive. The small preview continues a simple requestAnimationFrame loop for controls, so do not copy its scheduling literally as production power behavior.

Reduced motion: zero particles, no pulse, no interpolated hover; retain steady crimson, ivory focus and UBER label. Apply OS/app preference changes live. Source state and power management are never changed by the preference.

## Integration points

This package layers onto `hearth_party_cards_refined`. It adds no new card action, status, counter semantics, character artwork or OS power calls. Native Rest/Dismiss and card focus behavior stay application-owned. The focusable article in the reference helps keyboard inspection; production should keep its existing focus model and use focus-within rather than adding a redundant tab stop solely for decoration.

Keep the procedural reference if your renderer handles stroked paths efficiently. Use the exported masks if it prefers sprites. Do not draw both, which doubles brightness. The exported corner diagonals are normalized to the card chamfers; the original procedural comparison source is retained in art for provenance. Complete ACCEPTANCE.md after wiring into the real app.
