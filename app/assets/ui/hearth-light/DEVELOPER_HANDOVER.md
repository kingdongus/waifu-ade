# Developer handover

Replace menu decoration with the light Hearth material system. Preserve the current Quest Board queries, filter state, actions, persistence and window ownership. This package supplies art and a browser reference; it does not assume the native application's widget APIs.

## Authority and integration order

1. Review the approved concept, then open the executable reference. The actual PNG assets, manifests and component recipes are the import contract; the concept's incidental ornament is not mandatory geometry.
2. Add one shared nine-slice primitive. Apply it first to the outer frame and empty-state panel at the current window size.
3. Apply the shared button and selected inlay to existing filters and action controls; implement all states together.
4. Style header and search field from the shared panel texture. Keep the existing quest/menu icons and fonts where equivalent.
5. Wire existing actions without replacing their logic. Verify populated and empty lists, long names, error states and scrolling in the actual application.
6. Extend the same primitives to other menus only after the Quest Board passes acceptance.

The reference uses HTML/CSS `border-image`; copy the relative asset paths and slice values or map them to the engine's equivalent. CSS in `previews/components.css` is a concrete rendering reference, not a requirement to embed a browser. Preview JavaScript is demonstration-only and must not replace application handlers.

## Nine-slice mapping

Read source dimensions W,H and source insets t,r,b,l from `asset_manifest.json`. Source grid coordinates are:

```
xs = [0, l, W-r, W]
ys = [0, t, H-b, H]
```

For a destination rectangle x,y,w,h and destination border widths dt,dr,db,dl:

```
xd = [x, x+dl, x+w-dr, x+w]
yd = [y, y+dt, y+h-db, y+h]
for row in 0..2, col in 0..2:
    draw image rectangle [xs[col],ys[row],xs[col+1],ys[row+1]]
    into [xd[col],yd[row],xd[col+1],yd[row+1]]
```

Skip the center cell for `frame_light` and light overlays. Fill it for button and panel. Enforce minimum dimensions before drawing so destination strips never invert. Insets are source texels; destination widths are logical UI pixels and are deliberately smaller. Scale to device pixels exactly once, snap shared boundaries consistently, and calculate UVs with the renderer's pixel-center convention to avoid seams. The button light uses identical source and destination grids as its base. Selection inlay is fixed-size and drawn separately.

## Draw order and rendering

1. Existing world and any existing modal backdrop.
2. Window dark fill, then transparent-center frame.
3. Header, sidebar and content surfaces.
4. Button base; apply pressed/disabled surface adjustment here only.
5. Selection inlay, then hover light at the current state weight.
6. Live labels, counts, input caret, existing icons.
7. Keyboard focus outline and application-owned overlays/tooltips.

Decode color textures as sRGB. Use straight input alpha; convert to premultiplied alpha once if the compositor requires it. For tinted masks, use alpha as linear coverage and tint with the renderer's color-space convention. Never multiply the same alpha twice. For atlases, use at least two extruded texels around each entry and prevent adjacent-cell sampling; disable UI mipmaps unless mip-aware gutters are implemented. Avoid allocating blur surfaces per control per frame. Optional glow is small and unnecessary for correctness.

UI lighting is independent of the world's time, exposure and Beacon workload. Hover must remain legible in daylight, darkness and paused scenes. Do not route this UI effect through world point lights. No change to task state, Beacon growth or success signaling is needed.

## Interaction contract

| State | Required behavior |
|---|---|
| Rest | Stone face and quiet edge; no light overlay |
| Hover | Ivory-gold edge coverage at 0.9, 120ms enter / 160ms leave |
| Keyboard focus | Full edge coverage plus 2dp ivory outline offset 3dp; not color-only |
| Selected | Persistent teal inlay and corresponding programmatic selection state |
| Selected + hover/focus | Retain inlay, add hover/focus treatment |
| Pressed | Base brightness 0.86, light 0.65; do not move/resize the label or frame |
| Disabled | Block input through native disabled semantics; muted face, readable text; no hover |
| Error | Existing error message and icon plus restrained rose accent; never gold success-like pulse |

Disabled overrides pointer/press behavior. Focus remains independent from selection. Apply the most specific state rather than multiplying every state's opacity. Do not lower the whole widget's opacity: that weakens label contrast. When reduced motion is requested, state changes are immediate and optional glow animation is disabled. No looping pulse.

The preview supplies static hover/pressed samples, native hover and keyboard focus, filter toggles, search feedback, compact-layout toggle, minimize/restore and close/restore. These are local demonstrations. Its journal button intentionally reports an unconnected action. Do not copy the diamond placeholder as the final quest icon.

## Layout and accessibility

Use `ui_profile.json` as initial design tokens. Preserve the app's font scaling. Text is soft ivory; secondary text uses a brighter lavender than the stone edges to maintain readability. The 16-color world palette is not a text accessibility constraint. Verify contrast on textured surfaces, not only a single sampled background color; target 4.5:1 for normal text and 3:1 for large text and meaningful control boundaries.

The reference uses a 248dp sidebar and 24dp gap; below 760dp it stacks filters above content. This is a recommended fallback, not a mandate to change native window policy. If the application enforces a desktop minimum width instead, document that minimum and maintain scroll access at 200% text size. Long project names wrap without colliding with the selection marker. The game's scroll view, clipping and row virtualization remain authoritative. Avoid stretching a single panel image across the full scrollable document: decorate the viewport/container.

Provide accessible names for icon controls and a visible label for search. Use the app's established listbox/tab/toggle semantics for mutually exclusive filter groups. Maintain logical keyboard order, Enter/Space activation, and visible focus. If the real window is modal, use the existing focus trap, Escape behavior and return focus to its opener; the reference is intentionally a nonmodal document and does not implement a trap. Keep errors, selection and status understandable without hue alone. High-contrast mode should fall back to system surfaces and visible borders.

## Adapting to other menus

Use the same base stones and hover light for Dispatch, Party and other menus. Semantic status colors belong to their content, not broad recoloring of every frame. Keep badges, portraits, HP/MP, icons and data behavior from the existing UI. Add new component-specific assets only where these primitives do not suffice. A new icon family is explicitly deferred.

## What developers must provide

An adapter for the current renderer and state model, existing icons and licensed fonts, real quest data, current window actions/drag/resize, native scrolling, locale strings, focus management, and captures from the actual application. None of those are inferred from the visual mockup. Report actual performance and native-scale results as described in acceptance.
