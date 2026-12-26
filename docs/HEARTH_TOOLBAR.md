# Compact Hearth toolbar

The native toolbar uses the exported `assets/v2/ui/hearth_toolbar` artwork, imported unchanged into `app/assets/ui/sprites/toolbar`, alongside its asset manifest and layout profile. Existing routes, counts, global Key Items scopes, and saved collapse preference are preserved.

- Fifteen 48px targets: Hearth left; nine centered actions (Quest Board through Memories); Machine, Waifudex, Bestiary, Library and Workshop right. Centering uses equal 112px utility columns. At widths <=680px, a single scrollable row uses the matching 28px exports; larger windows use 32px exports.
- The six-pixel lip uses three horizontal slices with fixed four-pixel caps. The centered tab has a 56×44 target and a 56×22 body; only its chevron changes on collapse. Collapse is immediate, leaves a six-pixel edge, and removes the icon row from input/focus traversal.
- Arrow keys and Tab navigate controls; Enter/Space activate; Escape inside the toolbar collapses it. Focused narrow-row controls scroll fully into view. Existing world/modal Escape handling is unchanged.
- Zero-count badges are hidden, and Broadcast never shows a badge. Other counts remain application-owned, with a visual 99+ cap and the full count in the accessible label/tooltip. Open panels retain an ivory accent. Hover uses that accent and a cached brighter glyph; pressing dims the glyph. Focus has an independent ivory outline.
- UI artwork is independent of world lighting/zoom. Matching 1x/@2x exports are selected by display density, resampled with linear filtering at fractional scales, and positioned on device pixels. Images use the existing bounded retained renderer cache; no icon atlases or mipmaps are introduced. RGB remains sRGB and the existing upload path handles premultiplication.

## Native validation

`scripts/smoke-hearth.py` includes every toolbar destination, narrow-window arrow/Tab navigation, Escape, collapse/reopen, rapid toggles, reduced motion, and persisted collapsed state. These checks use isolated data and simulated companions; Broadcast opens its panel but sends no real messages.

Native captures were reviewed on the available 2x macOS display, including expanded/collapsed and compact layouts. Physical 1x/1.25x/1.5x displays, system high-contrast mode, and 200% system text scaling remain manual checks. Hover feedback is immediate rather than the reference's 120/160ms fades; geometry does not animate. Native tooltips and accessible names provide control labels; keyboard focus has a visible outline, but does not force a tooltip open.
