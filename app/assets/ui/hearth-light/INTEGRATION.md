# Native Hearth light materials

Source: `~/Downloads/assets/v2/ui/hearth_ui_light`.
The supplied PNGs are copied unchanged to `../sprites/hearth-light/`; the retained
source manifest's `assets/` paths map there. `ui_profile.json` records authored
source insets and intended logical border widths.

The native shared RPG skin now uses these materials for windows, panels, cards,
buttons, filter tabs, headers and search fields. Existing icons, fonts, window
ownership, queries and actions remain application-owned. Harness, roster and
world-setting switches retain their compact single-line layouts; setting help
remains searchable and is available on hover.

Rendering: 8dp panel/frame and 10dp button borders, scaled exactly once to the
window's device scale. Nine-slice cell boundaries snap consistently. Bilinear
sampling uses premultiplied alpha internally and returns straight RGBA to GPUI;
GPUI performs the existing BGRA upload/compositing path. Frame/hover centers are
skipped. No UI mipmaps or per-control blur surfaces are created. The existing
bounded, retained-view-owned image cache is reused. Hover and pressed materials
are prepared when a control first paints, not on pointer entry.

Selected filters expose selection and retain a fixed teal inlay on hover/press.
Pressed brightness applies only to material; text does not move or dim. Disabled
material blocks click/keyboard/accessibility callbacks. Existing disabled controls
continue to own their native semantics. Focus uses the existing visible native
outline/border. World lighting does not affect these menu materials.

Native checks and remaining acceptance scope:
- Native captures: populated and empty Quest Board; narrow 430dp and desktop
  windows; focus/selection, menu search and scrolling; settings switches.
- Raster tests cover 100%, 125%, 150%, and 200% scale, stable corner dimensions,
  transparent frame centers and small-target safety. Native captures use this
  Mac's existing Retina scale; they do not establish every OS display-scale mode.
- Native interactions remain immediate, including reduced motion. The reference's
  optional edge bloom and 120/160ms hover easing are not enabled: the existing
  control renderer uses cached instantaneous state layers.
- Existing drawer/scroll behavior is retained for narrow windows instead of the
  reference's stacked HTML sidebar. Existing text scaling is retained.
- OS high-contrast mode and a complete screen-reader/200% text audit are not
  claimed by these checks. Renderer timing is not separately instrumented from
  the existing application frame diagnostics.

Follow-up coverage: all non-chat floating windows now share the material frame
and header, including Key Items, Inn, Party, Broadcast, instructions and worktree
utilities. The older utility-button helper and form fields share the material
cache too; their caller-selected compact sizes remain authoritative. Key Items
cards and Party cards use recessed panels. Chat retains its character-specific
window border; its utility actions use the shared button materials.
