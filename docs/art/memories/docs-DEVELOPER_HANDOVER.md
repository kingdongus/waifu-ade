# Rootmind integration

## Placement and identity
Attach ONE Rootmind to the left underside of the Hearth, below the tree and small arcade. Its hemisphere is seen from the side; the far half is embedded in the rock. Use references/approved_concept.png for placement, not as a production world sprite. Preserve the island's central tapered underside. Do not center the brain or mirror it to create paired lobes.

Revision 4 replaces the large capped attachment. The cutout contains ONLY dusty mauve brain and thin sage roots: no stone, masonry, pedestal or baked particles. The existing Hearth supplies all angular cool slate rock. Hide the upper root seam behind its cliff lip. Do not draw over a scene with the brain already baked in.

All effect coordinates use the untrimmed 768×512 canvas. Attachment anchor is (337,112); hit ellipse center (385,230), radii (180,120); effects occupy 768×700. Use one shared transform for art, masks, particles and hit area. Visible brain width is approximately 340 source units. Start at 5–6% of visible island width: scale = islandWidth × .055 / 340. The entire transparent canvas is wider than the brain! At a 1500-unit island, the body is about 83 units wide and the full canvas 186 units wide. Never use the old 384-unit default draw width. The full-scene v4 reference establishes scale and location, while the isolated asset is a production interpretation.

## Render layers
1. Existing rear island rock/background.
2. Base root/brain sprite, stationary.
3. Pale pulse highlights through the cerebral folds.
4. Falling droplets and trailing motes.
5. Ivory root highlight on hover or keyboard focus.
6. Foreground island lip/root occluder, if needed at the attachment seam.
7. “Memories” tooltip and visible keyboard-focus indicator in the UI layer.

The supplied vector renderer draws pulse, hover and then particles; these occupy separate regions and are visually equivalent to the order above. Overlay layers ignore pointer events. Higher windows/dialogs occlude all world effects. Reserve the 188 px lower effect gutter in 768-space; never clip falling drops to the 512 px base canvas. Clip to the map viewport. No pulsing scale, translation or deformation: the roots and stone must remain fixed.

## Soft pulse
Use monotonic active visual time in seconds. pulseAlpha = .19 − .09*cos(2*pi*t/5.6), giving .10–.28 over 5.6 seconds. Render the fold paths with 16 px lavender (#edbce 6) stroke blurred 5 px, plus a 2.2 px ivory (#fff 1d 2) core at that alpha. These dimensions are in 768-space. Ordinary alpha blending is sufficient; avoid adding a large whole-brain bloom. Existing base highlights remain visible at the pulse trough.

## Dripping thoughts
Two emitters: (278,397), (351,435). Each has a 4.6 s cycle, offset by one half of the cycle. A droplet exists for 3.1 seconds then rests. u=age/3.1; fall 145*u² px, with ≤4 px sideways drift. Fade in during the first 10% of life and out as (1−u)^1.1. Drop sizes 3.5–4.5 px, pale pink-ivory (#f 7e 3f 4); one tiny trailing mote appears after 35% of each drop's life. At most 2 drops+2 motes. tools/effects.js contains the exact deterministic formulas.

These are ambient light particles, not a queue of memories. Drops do not imply forgetting, exporting or deleting anything, and particle rate must not represent actor count or memory quantity. Keep their rate calm and constant. Do not add random per-frame noise or a stream of sparks.

## Hover, focus and activation
Target hover gain 1 when pointer is over the brain/root interaction region OR it has keyboard focus. Otherwise 0. Use gain += (target−gain)*(1−exp(−dt/.16)). .16s is a time constant:63% in 160ms,95% in 480ms. Retarget smoothly when pointer changes direction; do not restart a canned animation.

Hover adds root-path ivory light:12 px stroke at .65*gain blurred 5 px,1.6 px core at .7*gain, plus 5 px fold stroke at .28*gain blurred 2 px. Show the “Memories” tooltip. Retain a visible keyboard-focus outline; glow alone is insufficient. Touch activation opens Memories directly without latching synthetic hover. Keep the target stationary. If the map is zoomed so small that this becomes a poor target, keep the menu shortcut available; do not make an enormous invisible target that steals map gestures.

Rootmind click, Enter and Space dispatch the SAME application-owned action as the Memories menu, with no actor preselection. Card/chat Memories shortcuts continue opening their specific actor. Suggested action contract: memories.open({actorId:null, source:'rootmind'}). Adapt names to the real application's action system; the preview uses an explanatory dialog, not an API implementation. Do not change any actor state or memory by hovering/clicking the island object. Respect map drag-versus-click thresholds.

## Motion preference and lifecycle
Reduced motion: steady pulse alpha .19, no particles, immediate hover/focus light. Keep label, hit target and navigation fully functional. Follow OS/app preference changes live. The preview checkbox is a review override, not a proposed production setting.

Pause visual time when map/window is hidden or Rootmind is offscreen. Resume without catch-up bursts. Use one clock, cache masks/textures, pool at most 4 particles and batch draws. The reference stops requestAnimationFrame when paused/reduced and settled, and when the page is hidden. Production must also cull an offscreen world object. Avoid regenerating SVG DOM every frame in production; the preview does so for portability, while native code should use cached paths/masks and the pure sampler.

No attention flash, learning-event animation or Uber connection is included. Do not bind pulse speed to work status, memory count or system sleep prevention. This is a quiet permanent part of the Hearth.

## Memories browser and shared icon

The menu concepts and implementation contract are now included under ../menu/. Use the same `memories` icon from ../assets/icons on the toolbar, actor cards, chats, window heading and Rootmind access label. Follow MEMORY_ICON.md; actor-specific entry points retain their actorId while Rootmind opens the general browser.
