# Hearth UI V3 — Developer Handoff

## Objective
Implement the remaining four navigational surfaces and a shared world-to-UI interaction bridge. Reuse the existing Hearth P0 Quest Journal, P1 Tavern, and P2 Hall components rather than adding another window system. This is a UI presentation and information-architecture update, **not** a rewrite of harness or task semantics.

## Deliverables
- Quest Board: browse, claim and delegate **available** quest wrappers, with workspace filtering, assignee context and optional creation if your backend supports it. Archive retains quest history. **Direct terminal work must never require a quest.**
- Dispatch Hall: an **attention inbox** for harness user-input requests, approvals, errors, and reports. The existing pointing-hand toolbar icon's meaning is not confirmed: **do not silently rebind it** until the owning team maps its actual action. The design is a proposal for an actionable operational signal view.
- Library: searchable manual, chapters, keyboard shortcuts, descriptions of harness states, optional quests, and overworld combat. Content must come from real documentation, not the illustrative design screenshot.
- Workshop: accessible application settings for rendering, ambient life, combat visualizations, notifications, and preferences. Wire only features actually supported; persist to existing preferences store.
- World/UI bridge: shared selection, hover highlight, locate, focus, open terminal, and quest context actions. Never move camera on generic status events.

## P0 component reuse
Use `RpgWindow`, `RpgPanel`, `RpgCard`, `RpgTabs`, and `RpgButton` from Quest Journal/Tavern. This pack contains only supplemental themed skins/surfaces/icons. P0 assets are bundled unchanged under `shared_p0` for convenience. Avoid duplicate styling engines.

## Nine-slice rendering
- 48x48 assets in `assets/nine_slice` have 16px border/corners.
- `pieces/<name>` contains nine 16x16 PNGs in reading order. Use CSS `border-image` or actual nine-slice layout. Preserve corners; repeat edges at native pixel ratio or integer scale.
- Center may stretch behind native DOM text; don't resize the full sprite to fit a panel. Use `image-rendering: pixelated` on artwork, never on readable text.
- All runtime art dimensions multiples of 16. Our 1440x900 previews are references only.

## Data model and route requirements
### Quest Board
- Only surface available or claimable quest records from actual data. Backend remains source of truth.
- Filters: project/workspace/worktree/availability. Actions: view details, claim or delegate if allowed. Model active and historical quests in Archive; do not duplicate task status storage.
- Show an empty state when none available; do not fabricate missions.
### Dispatch Hall
- Normalize events: `agent_attention_requested`, `approval_requested`, `agent_message`, `tool_error`, `agent_report`. Present actionable items distinct from informational reports.
- Include originating terminal/worktree and severity; actions must route to actual agent/harness API; confirmations/approvals must not be synthesized.
- Resolve/dismiss only after real acknowledgments. De-duplicate via stable message IDs.
### Library
- Search docs client-side or via existing documentation index. Help must use semantic headings, keyboard nav, link targets, focus management, and accessible text contrast.
### Workshop
- Controls need typed validation and real persistence. `Reduced motion` should be respected by world, ambient life, and combat animation subsystems. `Pixel-perfect scaling` should not interfere with standard UI text.
### World bridge
- `hover(agent)` -> highlight sprite without camera movement; `locate(agent)` -> focus camera only after user click; `openTerminal(agent)` -> current terminal route; `selectQuest` -> show context, optionally highlight assigned agents.
- Selection can be local ephemeral state. Keep source object keys stable; clear stale selection on removal/unmount; ignore events from an older harness episode.

## Accessibility, responsive, and rendering
- Keep native DOM buttons, links, fields, code, and long descriptions readable and selectable. Don't bake UI text into the PNGs.
- Keyboard navigation, accessible tooltips, focus states, screen-reader labels, and ESC-to-close.
- At compact widths: stack sidebars as drawers, cards one column, keep action buttons visible. Don't reduce body copy below usable size.
- Hover states are not the only indication of selected, disabled, or attention status.
- Decouple UI renderer from 16px world pixel grid; use crisp sprites around text without pixelating text.

## QA / acceptance criteria
1. All four menus open from the appropriate existing toolbar/Hearth building route; unconfirmed mappings remain unchanged.
2. Quest Board and Archive use the same quest source and don't double-count.
3. Direct terminal activity without quest works normally and can surface signals.
4. Dispatch approvals stay source-authoritative; at least one pending-input scenario tested end-to-end.
5. Library is searchable and uses real docs.
6. Workshop settings persist and reduced-motion is enforced across systems.
7. World-to-UI actions highlight/locate the same agent ID in the current workspace graph.
8. Pixel-art chrome remains crisp at 1x, 1.5x, 2x zoom; readable text isn't artificially pixelated.
9. Active, empty, failure, reconnecting, and loading states have sensible native UI fallbacks.

## Suggested implementation order
1. Wire one shared route map from toolbar and Hearth buildings; do not remove existing navigation.
2. Add World/Interface bridge and agent attention inbox data adapter.
3. Build Dispatch Hall (high user-facing operational value), then Quest Board.
4. Build Workshop (reduced motion/performance settings), then Library.
5. Regression-test together with Quest Journal, Tavern, and Hall of Legends.
