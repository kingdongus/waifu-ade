# Native Bestiary integration

The app uses the handover's fourteen habitat stages and the existing PartyCard nine-slice chrome (its checksum matches the supplied card shell). Sprites, normal/hit dimensions, anchors, names, and difficulty remain bound to `app/assets/combat/enemies.json`, the same roster used by live encounters. `entry_ids.json` freezes display numbering; filter and search never renumber entries. Append new identities rather than reusing numbers.

## Identity decision

Several supplied biome rosters replace most identities currently in the game. `roster-binding.json` records the exact differences. No creature replacement or count migration by name/index is performed. All 420 live creatures remain available, with their current normal/hit art. The handover's difficulty tier continues to be presentation only; this UI does not change combat selection or difficulty.

## Progress storage and cutover

`companion-state::metaprogression` upgrades the save-local SQLite database to version 2. Before migration SQLite creates `metaprogression-v1-backup.sqlite3`. Migration snapshots existing totals as legacy counts and marks previously discovered entries seen. Older clients reject the new version; database triggers also reject old counter/reset writes that bypass the ledger. Restart the app for cutover; no separate server exists in this local-save architecture. Separate save directories are independent profiles.

The existing authoritative successful harness-episode boundary supplies the stable defeat receipt and UTC event timestamp. Its terminal/spawn/episode identity also identifies the enemy life. The associated persistent character ID receives the credit, rather than any nearby rendered character. Failures, hit previews, repainting, or opening the menu cannot record a defeat. No historical success backlog is synthesized.

The immediate transaction validates roster identity, deduplicates both event and enemy-life identity, rejects conflicting payloads, remembers duplicate aliases, and writes the event and total atomically. Legacy receipts remain effective. Actor labels are retained for removed actors; current roster names/portraits take precedence. New events are ordered by occurrence time and stable event ID for first-defeat history. Legacy entries never acquire a fabricated first-ever date or slayer. Sum of credited slayers and unattributed kills equals lifetime total.

Explicit metaprogression reset clears counts/discovery and marks historical events uncounted; receipts remain to prevent replay. Importing unrelated old saves is not implemented by this UI and must not merge totals by addition.

## Presentation

Discovery, global/biome completion, search, difficulty and undiscovered filters share one consistent database snapshot. Failed reads retain the last snapshot and expose Retry; an initial failure never becomes zero. Opening a revealed entry marks it seen persistently. Merely viewing an unknown silhouette does not mark a future discovery read.

The two sprite poses share a scale computed from both states' ground-anchor extents. Nearest-neighbor rasters preserve aspect ratio, including airborne anchors outside the trimmed image. Preview hit swaps for 160 ms (120 ms for reduced motion), cancels on selection/close, and writes no progress. The normal state is static.

Desktop rail, collection, and detail scroll independently. Narrow layouts use a horizontal biome rail and replace the collection with detail; Escape restores the card focus and preserved collection scroll. Previous/Next follows filtered order with boundaries and stays in a fixed footer at the bottom left/right of the detail pane. Difficulty filters and specimen details use repeated skull icons; the all-difficulties control reads All. Unknown names are excluded from search and accessibility labels.

Waifudex names now use measured text width to reduce font size instead of wrapping. Its Recorded defeats statistic reads new character-attributed events; legacy kills stay unattributed.

## Validation

Rust tests exercise migration, concurrent duplicate writers, conflicting identities, chronological first defeat, unknown credit, seen state, reset/replay protection, hidden-name search and both-state geometry for all 420 creatures. Native smoke fixtures cover empty and populated collections, full discovery, data failure, combined filters, desktop/narrow details, hit/reduced-motion previews with unchanged totals, keyboard/back navigation, reset, long Waifudex names and a real successful-episode path with persisted actor credit. All fixtures use temporary save directories; no fabricated progress ships in the application.
