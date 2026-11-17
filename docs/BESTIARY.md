# Bestiary and metaprogression

The Bestiary sits beside the Waifudex in the right-hand toolbar and is available from the command palette. It defaults to the full enemy catalogue grouped by biome, ordered by tier and stable ID. A biome dropdown, skull-rating buttons and an undefeated-only switch combine to filter the collection. Ratings use one to five skull icons. Undefeated enemies show “???” and a pure-black alpha-preserving silhouette; the first recorded kill reveals the name and normal artwork. Resetting counts conceals them again. Counts begin when this feature is installed; historical completions are not backfilled.

A kill means an explicit successful harness encounter, using the same completion eligibility as combat victories. Failures, cancellations, unknown outcomes, waiting and historical events do not count. Tracking is independent of camera visibility and the combat-visuals setting. Encounter choices are retained when first observed, so quest effort changing at completion does not change the credited enemy. Failed writes remain queued for retry while the app runs and are reported in the Bestiary.

## Stable catalogue contract

`app/assets/combat/enemies.json` owns the display name, tier, normal/hit sprite paths and dimensions. The Bestiary and combat use this same catalogue. **Keep biome IDs and enemy IDs stable when replacing art or renaming enemies.** These IDs are persistence keys, not display labels. The existing descriptive IDs should remain even when their original names no longer match the artwork. If IDs truly must change, add an explicit data migration. Removed entries retain their stored counts, so reintroducing the same ID restores them.

## Storage and reset

`$WAIFU_HOME/metaprogression.sqlite3` (the app's usual home) contains versioned metadata, `(biome, enemy)` kill totals and unique combat receipts. SQLite transactions serialize simultaneous completions and resets. Receipt identity includes the terminal, spawn and episode, preventing duplicate credits across polling/reconnection/processes.

Workshop → Metaprogression → **Back to zero** asks for inline confirmation. It currently resets only bestiary kill counts; companions, quests, key items, settings and other existing progression systems remain unchanged. The general `metaprogression::reset` entry point is intended to grow as more metaprogression moves into this store. Receipts and a reset timestamp survive reset, preventing queued older successes from repopulating counts.

Validation covers durable deduplication, biome-separated IDs, reset/replay boundaries, native biome layouts, successful and unsuccessful combat, disabled combat visuals, simultaneous completions, and the reset confirmation/cancel flow.

The Bestiary access icon uses the handoff's stone-skull normal/hover PNGs in
`app/assets/bestiary/assets/icons`, at 28/32 logical pixels with 1×/2× densities.
The toolbar selects hover artwork on pointer hover or keyboard focus; the window
header uses normal 32px artwork. `menu_icon_profile.json` records the source export
contract. A normal 32px copy in `mod/companion/icons/menu` serves generic panel
icon consumers. Difficulty-rating skulls remain separate. Source SVGs and preview
sheets are retained in the external handoff archive.


Revision-two enemy art replaces all 420 slots. `entry_ids.json` retains collection
numbers through the supplied one-to-one replacement map. Progress schema 3 migrates
kill totals, legacy totals, defeat-event identities and read markers atomically,
with `metaprogression-roster-v1-backup.sqlite3` retained before migration. See
[the roster integration notes](ENEMY_ROSTER_REVISION_2.md).
