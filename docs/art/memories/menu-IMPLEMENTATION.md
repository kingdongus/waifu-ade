# Memories browser implementation

## Structure
Use a two-pane window matching the approved stone UI. Start at a 30% / 70% roster-to-content split. Suggested desktop minimum: roster 240 logical px, detail 420px; below approximately 760px switch to roster → list → detail navigation with Back. Keep actor, search, sort and scroll state on every transition. At larger sizes constrain body text to a readable 60–85 character line length rather than stretching every paragraph across the full pane.

Header: shared Memories icon at 32px, title “Memories”, existing minimize/close controls. Under it is a search field labeled “Search memories across all actors…”. The roster includes “Actors”, total actor count and a separate “Find an actor…” search. The first searches memory content across owners; the second filters actor names only. Explicit accessible labels must distinguish them.

Roster rows: existing actor portrait at 40px, name, memory count beneath. Suggested minimum row height 64px; allow names to wrap instead of shrinking portraits. Selected actor has a persistent ivory edge and subdued sage/plum surface. Hover is quieter than selection; keyboard focus adds a clear outline. Use stable actor IDs, never actor names as keys. Include actors with zero memories; their detail shows “No memories yet” without implying a load failure.

Right pane header remains visible in both list and detail: actor portrait at 48px, actor name and personal-memory count. The concepts use “learnings” as supporting copy; “memories” is the canonical navigation label. No new database category is implied.

## Memory list
Each memory is a title row with optional learned/updated date beneath and a small navigation chevron. No excerpt and no unique artifact illustration. Suggested minimum height 64px, title 18px serif, date 13px muted sans-serif, thin separators. “Latest first” uses real timestamps when available. If timestamps are absent, omit dates and this sort option and preserve backend order. Missing titles need a derived display heading (first meaningful text line, or “Untitled memory”); do not mutate stored text just to create a title.

Selecting a memory replaces only the right-hand list area with details. Keep the owner header and actor selection. Persist a snapshot of the current ordered/filtered memory IDs for previous/next navigation; do not silently jump into another actor's memories. An incoming update should not move the reader to a different memory.

## Detail
Show “All memories” Back link, memory title, owner/date metadata when present, a thin divider and the full memory text. Use the app's existing safe text/Markdown renderer. Body copy starts around 17px with 1.6 line height; title around 28px rather than scaling to the large lettering in the concept image. Title and body wrap, with independent content scrolling and comfortable padding 24px.

Previous / Next controls navigate the current actor list context; disable Previous at the first item and Next at the last. The reference image shows the visual treatment of both controls, not a requirement that Previous be active at 1 of 24. Empty lists have no navigation. Returning to the list restores its search, order, scroll and focused row. Reading an item does not modify or delete it. Edit/forget controls are outside this approved concept and should not be inferred from the Key items package.

## Search across actors
Global memory search temporarily shows results in the right pane with the heading “Search results”. Every result must show its owner portrait/name alongside memory title; do not imply results all belong to the currently selected actor. Search title and body case-insensitively, using the existing storage/search service. Opening a result shows its actual owner; Back returns to the same result set and scroll position. Do not show the actor-local previous/next controls while in a global search detail unless their meaning is explicitly changed to search-result navigation. Recommended initial behavior: Back to results only. Clearing global search restores the prior actor/list context.

Roster search and global memory search are independent. Filtering the roster must not change memory ownership or silently scope global search. Keep an already-selected actor visible in the right pane even if roster filtering hides its row, with their name still in the owner header. No automatic selection changes on each search keystroke. Allow clearing either search without losing the other state.

## Entry points and selection
One browser route, parameterized by optional actorId and memoryId. General toolbar and Rootmind open the general browser with actorId=null. Restore the last actor selection if valid; otherwise show a “Choose an actor” empty detail state. Never treat null as “all actors share one brain”. Card/chat Memories buttons pass their stable actorId and go directly to that actor's list. If the requested actor has disappeared, show an unavailable-owner message with a return-to-roster action; never substitute a different actor silently.

## Materials
Reuse assets/ui/frame_light.png and panel_recess.png with 16px source slices and 8px drawn borders. button_stone.png and button_light_ivory.png use top/right/bottom/left slices 16/18/16/18 and 10px drawn borders. Fill the stone panel/button center; apply the ivory light as a border overlay. Keep row interiors quiet: do not wrap every row in a thick stone frame. No decorative particles behind reading text.

Palette: surface #1d1d2e; text #eee9dd; muted #bdb7ca; ivory #e3d7a3. The lavender brain icon is the identifying accent, not a new status color. Match existing title/body typefaces where available. Only use the illustrative concepts as visual references, never as UI screenshots with clickable hotspots.

## Loading, errors and accessibility
Treat loading, empty, unavailable and failed as distinct states. Keep the actor header and selection while a memory list loads; show a readable loading message. On failure provide Retry and preserve context. Ignore stale async responses after the user changes actors. Deleted memories show an unavailable message with Back; do not display another memory under the old title.

Use semantic lists of real buttons/links, explicit current selection and visible focus. Portraits next to names are decorative; icon-only controls have accessible names. Enter/Space opens rows, Back restores focus, and the window follows the app's established Escape behavior. Ensure scrolling doesn't steal normal text selection or reading keys. At100actors, use the existing list virtualization if needed; retain stable IDs, focus and accessible counts. No performance benchmark is claimed by this art package.

## Acceptance
Verify roughly100actors, zero-memory actors, long/wrapped names and text, absent dates, duplicate actor names, global search across owners, roster search independence, previous/next boundaries, stale loads, unavailable records, Back restoring context, keyboard access, zoom/text scaling and narrow windows. Confirm toolbar, Rootmind, card and chat controls use the SAME Memories icon while preserving their actor-specific destinations.
