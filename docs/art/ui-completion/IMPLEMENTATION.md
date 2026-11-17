# Completion Pack V3 — Rust integration

The 113 supplemental sprites live in `app/assets/ui/sprites/completion`. Shared P0 assets and the existing bounded, device-resolution RPG renderer are reused. The supplied preview images are references, never UI controls. Text, search fields, links, scrollbars and keyboard focus remain native.

## Routes

| Destination | Entry point | Existing action/data reused |
| --- | --- | --- |
| Quest Board | Hearth board, new toolbar icon, command palette | Available and retryable quests from the observer/board; existing quest details, assignment selector and acceptance flow |
| Quest Journal | Existing journal toolbar button, Board shortcut | Full quest lifecycle and history; same store as Board |
| Dispatch Hall | Former Needs you button, command palette | Live blocked/error sessions, actual pending permission requests, and persisted companion notices |
| Library | New manual toolbar icon, command palette | Searchable, versioned `docs/RUST-MANUAL.md` |
| Workshop | Existing settings button/building, command palette | Existing settings file, project management and biome selection; cosmetic wildlife/combat switches added |

Broadcast keeps its original action. Shared instructions remain separate from the manual. The Archive building still opens saved conversations, matching this Rust app's existing behavior; quest history remains in the Journal.

## Interaction and state

- No new task, quest, approval, or notification database. Request IDs and companion `terminal:spawn` identities are checked; stale notices cannot open a replacement session.
- Dispatch shows requests and reports separately. Only the originating chat/harness can answer an approval. Dismissing a notice does not resolve a pending request.
- Hovering/selecting a Dispatch row highlights a sprite using the supplied target-ring asset without panning. Locate is an explicit camera action. Removed sessions and closed/folded panels clear the highlight.
- Search and sidebar selection are local view state. Native text selection/copy works in the Library and signal details. Escape restores the launcher's focus. Compact panels replace the sidebar with Browse; content remains scrollable.
- Board card clicks inspect; accepting, choosing an assignee and dismissing still use existing quest details. Full Journal remains available from the Board.
- Wildlife and combat preferences default on for old settings. They affect drawing/movement only, never harness execution or recorded outcomes. Reduced motion takes precedence. Write failures are shown in Workshop.

## Rendering and validation

Each menu is an independent retained GPUI view, invalidated on data, dimensions or input changes. It shares the existing raster cache with its own ownership token. World animation does not repeatedly repaint its static chrome. On desktop, Dispatch's detail column scrolls independently from its list.

`smoke-hearth.py ui-*` covers native desktop/compact layouts, Board search/detail routing and scrolling, Library keyboard search/Escape/drawer, Workshop persistence, and a pending request opened in its real terminal view. The read-only test core rejects writes; request fixtures remain unanswered. Existing journal/Hall/chat/world checks protect shared components. Pure tests cover request/notice identity and settings compatibility.

Validation on macOS: workspace and GUI unit tests pass (143 total; 3 live-core tests remain opt-in), release Clippy is clean, and the asset check passes. Native tests exercised 1440×960, 600×620 and 430×620 windows. The pending-approval case opened the terminal with its request intact; no terminal input or approval response was sent. Static menu views rendered only on data/input changes while Hub frames continued.
