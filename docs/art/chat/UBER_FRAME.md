# Uber chat frame and wine-red drips

Active Uber changes the outer stone frame to wine red and emits dense descending droplets outside it. Transcript, portraits, message surfaces and composer text remain unfiltered and still.

## Reusable files
- previews/uber.css: frame-only pseudo-element tint, external glow, particle styling and reduced-motion rules.
- previews/uber.js: 64 pooled emitters, randomized respawning, toggle binding, reduced-effects review control and hidden/offscreen pause.
- assets/effects/wine_drop.svg / .png: 8×20 isolated reusable droplet, wine #8e2948 with restrained #bd5872 highlight.
- assets/ui/frame_light.png: same nine-slice stone frame; do not tint the whole window.

CSS frame tint: sepia(.85), saturate(2.5), hue-rotate(298deg), brightness(.75), applied only to the border pseudo-element. Native renderer should tint its separate frame layer to match previews, not capture/filter the transcript. Frame and external glow stay static; no flashes, lightning or pulsing text.

24 emitters per side and16 along the lower edge:64 pooled elements. Every respawn independently samples width2.5–6.5px, aspect ratio2.4–2.9, lifetime1.6–4.4s, rest0.15–0.8s and peak alpha0.5–0.9. Side velocity8–28px/s; lower velocity2–6px/s to fit the external lower gutter. Randomness uses a fresh session seed with a deterministic PRNG, making tests reproducible; parameters are sampled at birth, never every frame. Initial ages are staggered. Each later cycle draws fresh parameters.

previews/particle_model.js is the reusable pure sampler. Position = velocity × active age. Fade in during first12% of life and out during last35%; also fade within6px of available exterior travel. Size, velocity and lifetime are independent; spatial clipping may end visible travel before lifetime expires. No particle can cross into transcript or exceed the reserved exterior gutter. No DOM nodes are created during respawn. This replaces the previous fixed-size CSS animation cycles.

## Bounds and input
Reserve 16px external horizontal gutter and 20px bottom gutter for the effect. Preview body has22px side padding (17px at <=380px) and28px bottom padding. In production place effects in a noninteractive window decoration layer, clipped to the window/workspace bounds. Do not paint over adjacent windows, menus, tooltips or text; higher UI occludes them. Effect layer must never intercept dragging, resizing, selection or clicks. Keep existing resize handles above the decoration layer. All particles are aria-hidden and pointer-events:none.

## State
Bind .uber-active to the current actor's authoritative Uber state. It is independent of Working/Ready: an idle actor with Uber enabled still gets this frame. When toggled off remove the active style and particle layer immediately. Preview starts enabled to demonstrate the effect; production uses persisted actor state. Only the existing application Uber command changes system-sleep behavior.

Reduced motion: retain red frame, hide all droplets. No replacement flashing indicator. OS preference changes apply immediately via media query. The preview also offers a review-only Reduced effects checkbox. Stop requestAnimationFrame when document/window is hidden or frame is offscreen; resume the existing active age without spawning catch-up particles. Destroy listeners/observers on window teardown. Inactive windows must not keep a rendering loop alive.

## QA
Verify active/inactive frames, reduced-motion state, offscreen/hidden pause, resize/drag hit areas, 320px width, no transcript tint, unchanged scrolling/selection, and multiple overlapping chat windows. Preview check confirmed64 particles, noninteractive layer, hidden particles when inactive/reduced, and no horizontal overflow at320px. Native compositing and desktop window decoration clipping remain integration checks.

One animation clock updates the bounded64-element pool; inactive, hidden, offscreen or reduced-motion windows schedule no frames. Native implementation should batch the same sampler into the renderer. Cache bounds via resize notifications rather than querying layout on each frame. Tests: tools/test_particles.js.

## Complete animation settings and integration

[effects_profile.json](../effects_profile.json) records the complete final settings, including assets, tint, nine-slice geometry, emitter placement, random ranges, fades, timing and lifecycle. The runnable reference is `previews/uber.css` + `previews/uber.js` with the pure `previews/particle_model.js` sampler. The JSON is an implementation specification; the preview does not load it at runtime.

| Parameter | Final value |
| --- | --- |
| Pool | 64 total: 24 left, 24 right, 16 bottom |
| Width / height | Uniform 2.5–6.5px; height = width × independently sampled 2.4–2.9 |
| Downward velocity | Side 8–28px/s; bottom 2–6px/s |
| Life / invisible rest | 1.6–4.4s / 0.15–0.8s, sampled independently |
| Peak opacity | 0.5–0.9 |
| Life fade | First 12% fades in; final 35% fades out |
| Boundary fade | Final 6px of permitted travel |
| Motion | Constant downward speed; no horizontal motion, acceleration or rotation |
| Clock | One frame clock; clamp delta to 0.05s; no catch-up after pause |
| State transition | Immediate frame and visibility change; no activation burst or exit trail |

All ranges use independent uniform draws, sampled once at spawn and again at each respawn. Initialize age uniformly across life + rest so the effect starts populated. Keep the rest interval invisible. The sampler uses:

```
u = age / life
travel = velocity * age
alpha = 0 when u < 0 or u >= 1
otherwise alpha = peak * min(1, u / 0.12)
                 * min(1, (1 - u) / 0.35)
                 * clamp((maxTravel - travel) / 6, 0, 1)
```

Placement is relative to the chat content box. Left emitters start at 3% height, right at 4.4%, both step 3.8%; bottom emitters start at 4% width and step 6.1%. Side elements sit 11px outside their corresponding edge; bottom elements start 4px below. Use the exact travel formulas in the profile, including particle height. Clip the effect layer to a box expanded 2px top, 16px sides and 20px bottom. These are maximum decoration extents, not permission to draw over other windows.

Implementation sequence:
1. Reuse the existing stone frame in a separate decoration layer; apply the supplied frame-only filter and shadow. Source slice is 16px; displayed border is 7px with inset −7px. Native renderers should visually match this treatment against the supplied comparison screenshot.
2. Allocate the fixed particle pool and use the supplied SVG or PNG. Use normal alpha blending, the supplied drop shadow, and the sampler above. Keep all distances in the same UI scale; do not double velocities at high display density.
3. Bind to the actor's authoritative Uber flag. The reference toggle and Reduced effects checkbox are demo controls. They do not implement the application's sleep-prevention command.
4. Pause the clock for inactive Uber, reduced motion/effects, hidden windows and offscreen windows. On resume preserve ages and clear the previous timestamp. Destroy the clock, listeners, observers and layer when the chat closes.
5. Check multiple overlapping windows, drag/resize, text selection and scrolling in the real host. Keep decoration below resize handles, menus and foreground windows.

The frame asset plus tint is the reusable Uber frame; no separate baked red PNG is needed. The preview controller is a standalone-page reference, not a drop-in lifecycle component. Production must implement the teardown above.
