# Production acceptance

- Rootmind sits beneath the left tree/arcade in side profile. No brain remains at the island center.
- Upper roots tuck behind the terrain lip; no added stone cap, floating seam or visible image rectangle. Visible brain is 5–6% of island width.
- Sprite, pulse paths, roots, particles, tooltip and hit target share the same world transform at every zoom.
- Pulse is gentle; roots and rocks do not move. Droplets originate from the underside and dissolve within the gutter.
- Hover and keyboard focus brighten roots in ivory, without recoloring the entire brain or flashing.
- Rootmind and menu open the same general Memories browser. Card/chat shortcuts preserve actor-specific behavior.
- Click is not triggered after dragging the map. Touch does not leave persistent hover. Keyboard activation works and focus is visible.
- Reduced motion removes pulse animation and all particles, leaving steady light and immediate interaction cues.
- Hidden/offscreen maps stop effect work; resuming creates no backlog or burst.
- Windows and menus correctly occlude effects. Droplets do not paint outside the map viewport.
- Test 1×/2× display density, fractional map zoom, narrow windows, and light-background alpha inspection.

These checks belong to the application integration; the package preview does not claim to validate the native game's camera, input routing or persistence.

For the menu, also complete the acceptance cases in ../menu/IMPLEMENTATION.md and ensure every memory access surface follows MEMORY_ICON.md.
