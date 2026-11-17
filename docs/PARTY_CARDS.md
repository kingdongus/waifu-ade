# Shared Party cards

Source art: `assets/v2/ui/hearth_party_cards_refined`, imported into
`app/assets/ui/sprites/party-cards`. Existing roster portraits are used at full
resolution; handoff reference portraits are not imported.

`party_cards.rs` supplies the shared card shell and live-member adapter to Party,
worktree popups, Beacon contributors, and Dispatch. Hall of Legends uses the same
shell with historical rank/quest/payoff data and contribution navigation. Inline
message authors, session-history rows, search results and tab icons remain compact
avatars rather than roster cards.

Cards use a fixed 232 × 448 logical-pixel trading-card layout (30% narrower
than the original maximum). They shrink in width only for exceptionally narrow
containers. Names wrap in a reserved header, with a green unread dot beside the
name. Portraits use square contain-fit slots with a named fallback. Extra details
scroll inside the fixed body; action buttons stay aligned at the bottom. Live cards retain the existing Inn Rest and asynchronous Dismiss paths.
Portrait activation opens chat in live roster views; Dispatch retains signal
selection, with chat/terminal actions in its details. Hall retains contribution
selection. Project/worktree groups and management actions remain intact.

HP and MP come from `Resources::read`, not activity or simulated game state. Five
hearts use continuous partial fill. Missing, expired or invalid readings display
Unknown; valid zero remains an empty meter. Exact percentages remain available on
hover and in accessibility labels, honoring the earlier UI preference. Running and
done counts describe observed children, not quests; missing telemetry is unknown.

Uber cards use a crimson seam, restrained motion, and an explicit UBER badge. Rendering, scrolling,
collapsing or dismissing a panel does not change Uber state or its power assertion.
Historical cards do not invent session status, resource readings or Uber state.

Native smoke coverage lives in `scripts/smoke-hearth.py` under `party-cards-*`,
`party-long-names`, `usability-worktree-popup`, and the existing Hall/Dispatch cases.
Manual platform coverage still needed: VoiceOver reading order, forced colors and
system text enlargement. Provider resource edge cases are covered by the existing
companion-state vitals tests.

## Refined construction

Revision 2 replaces the generic panel with dedicated card shell, framed nameplate,
portrait surround and action materials. They use the supplied 2× textures with
24/20/16 source-pixel slice insets and 12/10/8 logical-pixel borders respectively.
The nameplate and square portrait share the card's outer width and overlap by four
pixels at the seam. Hover and pressed actions use the matching dedicated light.
Stats/counts use serif typography, 19×18 hearts and hover-only exact percentages.

The user's compact uniform-card requirement takes precedence over the handoff's
larger content-driven reference measurements: cards remain 232×448, with a fixed
name slot and scrollable detail area. The green dot retains unread-reply semantics.

## Motion and edge effects

The `party_card_motion` study and `hearth_card_effects` profile are implemented by
`card_effects.rs` and the portable sampler in companion-hub. The native renderer
uses procedural chamfered paths, so the optional PNG masks are not layered on top.
Whole-edge geometry is cached by size; changing opacity never rerasterizes assets.
Normal, ivory hover/focus, crimson Uber, and combined states share the same shell.
Hover uses a 0.14-second exponential time constant. Uber uses the approved 4-second
0.82–1 pulse, steady underlight, pale corner incisions, and 16 deterministic ember
slots plus 10 for hover/focus. Existing card dimensions and spacing are retained.

Visible Uber cards share a 104-slot cap. Focus/hover gets priority, then remaining
slots are distributed evenly. Effects use up to 24 logical pixels of bleed, divided
at neighboring-card gutter midpoints and intersected with the scroll viewport.
Dense grids intentionally clip embers to their available gutter. No effect owns a
hitbox or alters semantics; Rest/Dismiss, keyboard focus, and the UBER badge remain
native. Hover covers descendants, including the action row.

App or macOS accessibility reduced motion removes particles, pulse, and hover interpolation. Backgrounded
windows and hidden/offscreen cards do not advance local visual time or catch up on
resume. Rendering never changes Uber flags or power assertions. Native fixtures
`card-fx-*` cover all four states, reduced motion, many cards, and scroll clipping;
shared worktree/Hall/Dispatch cases cover integration.

A native 20-card fixture rendered eight visible Uber cards with exactly 104 slots;
frame drawing measured p50 5.8 ms / p95 6.9 ms on the development machine. These are
local smoke measurements, including scene rendering; first-use asset loading can
produce higher outliers. Offscreen cards were excluded from the effect budget.
