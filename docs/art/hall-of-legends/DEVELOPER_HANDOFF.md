# P2 Developer Handoff — Hall of Legends / Leaderboard V2

## Design goal
Make the Hall of Legends feel like an earned place of recognition, while preserving the real performance data and its current ranking semantics. Reuse the P0 RPG design system and P1 Tavern window, card, keyboard and scroll components. The Hall is **a new screen using shared primitives**, not a new UI framework.

## Layout
- Header: `Hall of Legends` with compact aggregate statistics and a time-range control if the data source supports it.
- Featured top three: visually prominent medalized companion portraits and concise contributions, with ordering **2nd · 1st · 3rd** when sufficient width exists; standard 1–3 ordering on screen readers.
- Honour roll: compact responsive list/table for ranks 4+, with sortable columns only where that sort is actually supported.
- Right detail pane (desktop) or drawer (mobile): selected companion, project count, quest count, effort/payoff values, drilldown into contributing work. Show missing values honestly.
- Every portrait is an existing canonical character image; not part of this art pack. The leaderboard mock uses illustrative data from prior screenshots and must not be treated as live state.

## Data/semantics safeguards
- Preserve the existing ranking algorithm; do NOT re-rank based on a visual mockup or invent a formula. If the application uses weighted payoff, its authoritative score is the source of truth.
- Display the measurement period and units; respect ties, missing values, and updates.
- Don't implicitly interpret effort spent as successful outcome. Quest completion and direct agent work must follow the product's existing validated accounting rules.
- A companion can perform work **without a quest**. If independent agent episodes count toward recognition, define and display that in the metric description; don't omit or double-count them.
- Empty state: acknowledge no recorded activity rather than rendering an empty podium.
- Support permissions on any drilldown to project details or terminal logs.

## Shared UI and interaction
- Reuse P0 `RpgWindow`, `RpgButton`, `RpgCard`, `RpgTabs`, keyboard, focus, modal focus handling, scrolling and responsive behaviour.
- Nine-slice masters under `hall_assets/nine_slice` are 48×48 pixels with **16px corners**. Use `border-image-slice: 16` and repeat edges; do not scale the whole sprite as a single background.
- Use PNG sprites for medals, wreaths, rank markers and decorative frames. Keep all names, scores, filters and labels in selectable, accessible DOM text. Images are decoration.
- Retain canonical 256×256 portrait assets; use aspect-ratio 1/1 and `object-fit: cover` rather than stretching.
- Whole rank cards are keyboard selectable; Enter opens the details pane. Buttons use >=44px pointer targets even when the icon is 16px.
- Rank ordering accessible for screen readers: DOM order rank1, rank2, rank3 even if CSS visually positions 2/1/3.
- Highlighting a ranking entry may highlight the corresponding live companion on its island if present; **do not automatically pan the camera** on mere hover or selection. An explicit `Locate` action can focus an active companion if supported.
- Do not make appearance imply real agent state; ranking is historical, unlike current party status.

## Component breakdown
- `HallOfLegendsWindow`: P0 shared window.
- `LeaderboardSummary`: totals for selected time range.
- `LeaderboardControls`: period/project filter and sort, conditional on backend support.
- `PodiumCard`: existing portrait, rank medal, name, supported metrics, details action.
- `HonorRollTable`: ranks 4+ with progressive paging or virtualization for large rosters.
- `LegendDetailPanel`: selected companion with contributions and navigation actions.
- `LeaderboardEmptyState` and `LeaderboardLoadingState`.

## Acceptance criteria
1. 1440px layout shows all three featured portraits, compact ranks and a detail pane with no wasted large worktree rows.
2. At 768px use 1 or 2 columns and drawer details; <=600px stack cards and show all rankings in a single list.
3. Text remains crisp at all sizes, and decorative frames never stretch nonuniformly or blur.
4. Rank order, counts and scores match authoritative data exactly; no hardcoded preview values ship in runtime code.
5. Keyboard focus, screen-reader labels, and button sizes pass accessibility review.
6. At zero data, render one useful empty state (not three empty podiums).
7. A change in ranking updates the UI without replaying large effects or stealing user focus.
8. Maintain consistent P0/P1 styling and re-use existing menus/Hearth navigation paths.

## Suggested integration sequence
1. Import new optional ornamentation; validate the nine-slice skin on dynamic sizes.
2. Wire existing leaderboard model into `PodiumCard`, `HonorRollTable` and `LegendDetailPanel`.
3. Implement responsive layout and keyboard/focus semantics.
4. Add hover, selected, and podium visual variants; tie them to real ranks.
5. Validate 0, 1, 2, 3, 10 and 100+ companion records, ties, missing scores, and live updates.

## Assets
Only the PNGs in `hall_assets/` are new. The `shared_p0/reference` folder contains a limited copy of original P0 skin assets for convenience. Do not duplicate asset sources in your application when already imported.

## Important
This deliverable intentionally does not bundle actual character portraits; those live in the canonical character asset library. The preview uses portraits from that library solely for visual illustration.
