# Rust client: progress log

## Retained interface, 60 Hz world

The steady state (anything alive on the field, default settings) cost a
whole-window GPUI frame at the display's rate, mostly spent rebuilding
interface that had not changed. Worktree pills, project titles, the tab bar
and the bottom bar's buttons are now retained views built from keys
(`hub/retained.rs`, `chrome.rs`); the Beacon is redrawn only when it would
look different; the backdrop's paths are tessellated once per size; the world
steps at 60 frames a second at most (the owner's choice: a 120 Hz display no
longer doubles the work). Labels stay as they were: retained, they cost more.

Process CPU in the 15-second workloads fell by 45–48% in the ordinary Hub
scenes, 31–33% in the 48-companion effect scenes, 44% with the journal open
and 19% during island resizing. See `docs/PERFORMANCE.md` for the method,
the per-frame figures and what remains.

Validation: 178 Rust tests, strict Clippy and formatting pass. Pills, titles,
labels and both bars match the previous build pixel for pixel in the compared
scenes. Of the 396 native smoke cases 390 passed; the six that failed did so
on the previous build too, and are settled below.

### Six smoke cases that failed before the sweep

- `live-change`, `removed`, `beacon-stage-shrink`: the layered Beacon recedes
  over several seconds (2.2 s time constant, 0.45 s a stage) and the cases
  ended first. They run longer. `beacon-stage-shrink` also pointed at the old
  art's extension; it now hovers the ascendant crown.
- `beacon-silhouette-distant`: far out, a strip of the Beacon's silhouette one
  art row tall was under half a device pixel and its hover box rounded away.
  Strips now cover every device pixel they touch. They overlap by a pixel, so
  leaving one strip no longer re-claims the pointer for the Beacon while
  another is still counted (that took the hover from the next building).
- `archive-panel-leave`: opening the Archive hides the Hub, and the record of
  what the Hearth last painted outlined stayed set. It is cleared with the
  hover.
- `combat-start`: a compact clearing can leave no room for a foe beside the
  sprite and its label, depending on where the companion had walked. The Hub
  reports such encounters (`combat_crowded`) and the case asks for a foe
  wherever there is room.

## Native performance sweep

Completed after the all-biome wildlife import. Chat history is windowed with
shared wrapped rows and full-history selection/copy; tabs retain their views and
hidden chats stop cosmetic work while keeping permission heartbeats. Static
island layers and Hearth drawing are retained independently of the animated
parent, fixing nested GPUI cache invalidation. World motion now uses a 16 ms
clock without changing sprite frame rates, effects or artwork.

The 1,000-message benchmark used 90% less CPU and 44% less peak memory. The crowded
Hub produced 2.5 times as many animation redraws with 17% less CPU; retained world
layers use modestly more memory. See `docs/PERFORMANCE.md` and
`scripts/bench-rust-ui.py` for measurements, limitations and reproducible fixtures.

Validation: 139 Rust tests pass, with three live-core tests opt-in. Strict Clippy,
formatting and asset checks pass. Native fixtures cover long-history copy/scroll,
live replies and reader position, camera pan/zoom, sprite drag release, building
hover, reduced motion, wildlife, menu toggling and scrolling panels.

## Complete wildlife roster V2

All 14 biomes and the Hearth now have their two ambient species: 30 total,
including the original six unchanged. Imported all 480 PNGs and the art handoff.
Animated residents replace the old static wildlife and its contact shadows.
Data-driven habitat tags add biome-appropriate ground, hover and perch positions.
Stable per-creature phase offsets avoid synchronized loops; habitat rebuilding
preserves identity, RNG and safe animation/movement state. Signatures can play
even without a movement destination. Population and movement caps remain intact.

Validation covers every atlas/strip/frame, all 15 zone pools, bounded movement,
real scene clearance, paused clocks, phase staggering and habitat removal.

## Ambient life V1 — quiet island residents

Imported all six native critter atlases and source frames. The Hearth has a cat
and sparrows; Desert and Crystal Cavern islands have their corresponding ground
and flying species. Seeded homes, scenery tags, short safe routes and long pauses
keep their presence subtle. Population is independent of agent work, capped at
three per island, with at most two translating at once.

The existing world image cache now accepts two-dimensional atlases. Contact
shadows, authored anchors, pixel alignment and per-animation timing are preserved.
Critters capture no input; offscreen/reduced-motion clocks pause, tiny flying
creatures disappear at distant zoom, and nearby companions take visual priority.
Empty-Hearth animation retains the building/terrain caches and does not trigger
additional state polling. See `docs/AMBIENT_LIFE.md` for contracts and checks.

Validation: 136 Rust tests and 18 isolated native scenarios passed, including
idle Hearth/Desert/Crystal, small and distant views, reduced motion, combat,
camera pan/zoom, building hover, chat and drag release. Strict Clippy, formatting
and asset checks pass; three live-core tests remain opt-in. Pointer smoke checks
now target the last painted sprite and verify a real grab, avoiding stale fixed
coordinates when a companion walks during startup.

## Hall of Legends — RPG recognition UI

Imported the P2 Hall's frames, medals, podiums and surfaces into the shared P0
renderer. The Hall now has a featured podium, compact honour roll, search,
project filtering and a responsive contribution detail pane. Small windows use
one list with a full-width detail view; live updates preserve selection by ID.
Locate, Chat and quest links reuse existing navigation. Toolbar/building access,
keyboard activation, Escape/back and independent scrolling remain available.

Ranking and accounting are unchanged: completed quests, then average payoff,
effort and name. Missing estimates stay unknown; dismissed completions retain
credit. No time range or new combat-derived score is invented. Art is cached at
device resolution with nearest-neighbour sampling, while portraits and native
text keep their own resolution. The Hall only rerenders when its inputs change.

Validation: 131 Rust tests passed (three live-core tests remain opt-in), strict
Clippy and asset checks pass. Native fixtures cover empty/small/101-record data,
wide/narrow layouts, filtering, live changes, scroll and navigation. See
`docs/HALL_OF_LEGENDS.md` and `scripts/smoke-hearth.py`.

## Overworld combat — cosmetic agent encounters

Imported 104 biome enemies and 25 animated effect sheets. Active companions now
face a deterministic enemy, with slow attacks/casting, contact shadows, permission
and waiting cues, local tool-error markers, and explicit success/neutral endings.
Authored motion recipes move existing walking sprites; drag/click behavior and
world layout remain intact. Reduced motion uses static art. Offscreen culling,
sheet/frame caching and per-island VFX caps keep animation bounded.

A separate durable episode feed distinguishes actual harness completion from
idle/UI status. Direct prompts work without quests; queued input and tools keep
their encounter. Restart/reconnect cannot replay old victories. Combat uses the
existing completion-wisp renderer without changing Beacon accounting or awarding
quest rewards. See `docs/COMBAT.md` for signal contracts and native checks.

Validation: 332 TypeScript checks and 128 Rust tests passed (three live-core tests
remain opt-in). Isolated native checks cover Desert/Crystal, crowded and narrow
views, 1x/2x zoom, reduced motion, spawn/error/wait/success/cancel/replay states,
letters, companion clicks, drag release and automatic boundary drops. The drag
checks assert that the world camera does not move. Format, strict Clippy and asset
checks pass; small pre-existing UI lint/format issues were cleaned up for CI.

## Quest Journal V2 — RPG UI foundation

Imported the art team's nine-slice skins, repeating materials, status icons and
design tokens. Windows, cards, buttons and tabs use cached device-resolution
chrome; native text, controls and hit targets remain independent of the art.
The journal uses Active / Completed / Failed tabs, search, project/workspace
filters, and sorting by update time, posting time or impact within each project.
Completion timestamps are not exposed by the observer, so no fabricated completion
sort is offered. Initial selection follows real data; live updates do not change
a user's chosen tab. Filters survive closing and reopening the panel.

Wide windows show a workspace rail and two card columns. Narrow windows use
selects; the smallest use a compact filter drawer and one column. Only the list
and workspace rail scroll. Hover, focus and selected chrome retain their size;
controls have keyboard activation, accessible labels and 44px minimum targets.
Quest details retain the existing actions and now offer selectable Markdown/code.
No agent, quest-lifecycle, or world-camera behavior was changed.

Validation: imported-asset manifest and pixel-grid checks, filter/sort/default
selection tests, and isolated native keyboard, mouse, scroll, legacy-data and
360/768/1440 viewport checks. The scroll check asserts the world camera is unchanged.

## Wayfinder — command palette

⌘K and the tab-bar button open a gold-framed search overlay on every tab. Search
live companions, projects/worktrees, quests, menus, rest, and add actions. Names,
project/worktree context and portraits distinguish results. Arrow keys scroll the
selected result into view; Enter executes; Escape/outside click restores prior focus.
Search never sends input to an agent or executes a command until selected. Fast
Enter reads the current input synchronously, and stale session identities are rejected.
The final UX pass also reserves a Pin gutter and enlarges Tavern action targets.

Validation: ranking tests, native keyboard/mouse/normal/narrow/tab scenarios,
327 TypeScript tests and 107 Rust tests (3 live integration tests remain opt-in).

## Rest at the inn

Chat and Tavern/Party cards open a deliberate restart flow. Resume uses an exact
native conversation ID; a fresh conversation or harness switch shows an editable
handoff first. Busy companions and running child agents must finish first.

The backend preflights configuration before stopping, archives the original chat,
and gates the new process until its labels, history and quest assignments are ready.
Worktree files, character, window/tab and unsent chat draft are preserved. An old
quest supervisor cannot fail a transferred assignment. Native conversation IDs are
recorded by all three bridges; legacy sessions use correlated transcript metadata.

Validation: resume/switch/failure/stale-preview/quest-transfer tests, isolated gate
execution, native resume and handoff screenshots (including 600×620), and Escape.

## Key items — project inventory

The Rust chat has a Key items strip and Pin actions on messages. A project inventory
holds editable notes, message snapshots and file references. Only items explicitly
checked “Give to new companions” enter Claude, Codex or OpenCode launch context.
Memory lives in `~/.config/waifu/key-items`, outside worktrees. Atomic revision-checked
writes protect concurrent edits; removals can be undone. Drafts survive closing the panel.
The gold inventory follows the existing floating-panel layout and scrolling behavior.

Validation: 321 TypeScript tests, project-isolation/conflict/budget Rust tests, native
screenshots at normal and 600×620 viewport sizes.

The standalone Rust/GPUI client of herdr-core (plan: `.ideation/rust-client-plan.md`,
local only). Rust is the primary app. Herdr mod backports are out of scope;
existing parity fixtures remain useful regression checks. Newest entries first.

## 2026-11-11: Ubermode: a companion keeps the Mac awake

A per-companion toggle (⚡ in a chat window's title bar, "⚡ Ubermode" in a chat tab's row and in the
sprite's right-click menu), kept in `app-settings.json` as `uber` (session keys; forgotten once the
session leaves the field). While any companion in Ubermode is on the field, the app holds one
`/usr/bin/caffeinate -i -s -w <app pid>` (`awake.rs`): no idle sleep, no system sleep on mains power,
ended with the app even after a crash. The sprite gets a warm aura and a spark; the camera controls
get "⚡ Awake" (who, on hover; a click centres on the first). Self-test: `--terminal T --uber-demo`
(on at 4 s, off at 8 s; checked against `pmset -g assertions`).

## 2026-11-11: Notices: companions message the user

`waifu notify <pr|needs-you|done|subtasks|info> "title" [--body] [--url] [--key]` (src/inbox.ts, on
main) stores a notice in `<state>/inbox/inbox.sqlite`; when to send one is the companion's choice (the
prompt says: only when it changes what the user should do next). The app (`inbox.rs`) reads the inbox
every 2 s: a notice that arrives or is updated while it runs is a toast (Jump to, Open link, Dismiss;
needs-you stays until handled), and every notice not dismissed is listed at the top of "Needs you"
(Jump to, Open PR, Dismiss, Dismiss all), counted in its badge, and drawn as a letter over the
sender's sprite while unread. Jump to centres the Hub on the sender and opens its chat (its tab, if
it has one); a sender no longer running opens in the Archive (`ArchiveView::show_spawn`). A chat in
view marks its companion's notices read; sending it a message dismisses its needs-you notices.
Self-test: `--notice-jump S` presses Jump to on the newest notice at S seconds.

## 2026-11-11: "Jump to" a companion; bold lineage links

A chat's header (the floating window's title bar, and a chat tab's row beside "Pop out") has
"Jump to": the Hub comes to the front and centres on that companion's sprite (`Hub::focus_member`,
zoomed in to at least 80 %), which stays selected for 4 s. A selected companion (hovered, held,
or just jumped to) is outlined, and its lineage links, to its parent and its children, are drawn
with bigger, opaque dots (`lineage_dots(.., bold)`). Self-test: `--terminal T --jump-to` prints
the sprite's screen point against the view's centre and the number of links touching it.

## 2026-11-11: Chats open at the bottom, with "Jump to bottom"

Chats and the Archive's logs open at their newest lines (a chat window opened or raised, a tab
opened or shown again, an Archive log loaded) and show "↓ Jump to bottom" while scrolled away.
A chat at the bottom follows what grows there (new lines, a reply typing itself out, a resize);
one read further up stays put when lines arrive, until the reader sends or jumps. The Archive's
log follows its tail (`FollowMode::Tail`); find pauses that to reveal a match. The Hearth no
longer keeps a building outlined after the Hub is hidden under a tab (a click on the Archive).
Self-test: `--chat-scroll-top` (with `--terminal T`).

## 2026-11-11: The Archive reads every agent session

The Hearth's Archive opens a tab (`Tab::Archive`, `archive.rs`) with every Claude Code transcript
and Codex rollout on the machine (`companion_state::transcripts`): sessions on the left, newest
first, with the companion's portrait when one ran it (Companions / All sessions), and the log in
full on the right: prompts, replies with light markdown, and tool calls folded into one line per
run ("Ran 3 shell commands, read 1 file · 1 failed") that opens to each call and its output.
Typing filters the list by title, companion and folder; Enter searches inside every log; the
log's own find highlights matches and steps through them (⏎ / ⇧⏎), opening a folded run that holds
one. Titles come from Claude's `ai-title` and Codex's `session_index.jsonl`, else the first prompt.
A session is a companion's when lines it said (from its chat log, live or archived) are in the file,
two of them when the log has two, or when its worktree is named `<character>-<spawn>`; the answer is
cached in `<state>/archive-index.json` by file size and time, so only the first opening reads files
whole (about 2 s for 2 GB here). Nothing is written to the agents' files. Self-test:
`--archive-pick N [--archive-search TEXT] [--archive-find TEXT]`.

## 2026-11-11: Worktrees removed outside the app

A companion may remove its own worktree (after a merge) and keep running in the missing folder.
The Hub now checks the companions' folders once a second and marks such a clearing "⌂ gone · …";
☢ on it (Hub or Party) opens "Worktree gone" (`WorktreeMode::Gone`) instead of a failing inspect:
nothing to delete, and the companions still there can be dismissed; the window closes once they
are. The Hearth's title keeps its bottom above the Hall when a zoomed-out title outgrows its
scale. Self-test: `--nuke-demo T` (shows ☢'s window for terminal T's worktree, acts on nothing).

## 2026-11-11: The Hall of Legends

A sixth Hearth building, the Hall of Legends (`Target::HallOfLegends`, the pack's
`hall_of_legends` art), stands at the top of the plaza above the Beacon; a click opens
the Leaderboard. Finished quests' coins and skulls now fly into it: the Hub computes
its drawn middle at the current zoom and stage (`hall_of_legends_point`) instead of
Main measuring the toolbar's leaderboard icon. The title moved above it; two flower
bushes made room and two trees moved outward. Smoke: `hall-of-legends`.

## 2026-11-10: Eleven more terrain materials

Imported terrain batches 02 and 03 unchanged: Cave, Ancient Ruins, Cyberpunk
City, Abyssal Seafloor, Ashen Cathedral, Clockwork Garden, Crypt, Dreamscape,
Flesh Garden, Poison Swamp and Volcano. The 781 individual tiles, 66 atlases and
11 manifests are registered in `materials.json`; no renderer changes are needed.
Forest remains the only project biome using a Hearth-derived fallback. Optional
path overlays are available as assets, without adding new workspace paths.

The existing terrain checks now cover all biome outputs and verify that each
registered pack loads its authored pixels rather than silently using a fallback.
The preview example exports every biome, and native smoke fixtures accept biome
overrides for checking each imported pack with its existing foliage.

## 2026-11-10: Shared pixel terrain

Imported the art team's first 16px tile packs for Hearth, Desert and Crystal
Cavern. `app/assets/terrain/materials.json` maps biome IDs to packs and sets the
terrain grid to two world units per source pixel. Other biomes use their existing
palettes with the same renderer until their own packs arrive.

`companion-hub::terrain` composes seeded ground variations, quiet workspace
clearings, pixel silhouettes, layered cliff materials, decals and ground-anchor
shadows. The Hearth uses the supplied paving textures and ring plaza, retaining
its six radial approaches. Original tile files are unchanged. Island geometry,
logical camera coordinates, movement and click bounds are unchanged.

The native client generates terrain off the UI thread and caches it by island
geometry/material (Hearth by appearance stage), splitting it into 128px chunks
for viewport culling. Walking and camera movement do not regenerate terrain.
Buildings, foliage and characters retain their detailed source images and aspect
ratios. A shared nearest-neighbor image cache draws physical-resolution images
at device-pixel boundaries; UI text stays outside this pipeline. Each world
layer's scaled image cache has a 64MiB LRU target, retaining recent live frames.

Verification: terrain/material/road-connectivity tests and all existing model
goldens; native three-biome overview, individual islands, both pan axes,
continuous zoom, building click/padding, small viewport and reduced motion.
The native three-island scene keeps about 1.2MiB of canonical terrain, with four
initial generations (including the initial empty Hearth stage) and no additional
generations during camera input. `scripts/smoke-hearth.py terrain-overview`
and its `terrain-pan-x`, `terrain-pan-y` and `terrain-zoom` cases exercise the
native scene against an isolated core.

## 2026-11-13: One Hearth scene

The ruined sanctuary is the only Hearth, in the app and isolated native fixtures.
The composition, reversible layered Beacon, navigation and verification are
specified in [Hearth V2](../docs/RUST-HEARTH-V2.md). Retired layouts, assets,
selection settings and renderer branches have been removed. Unknown saved
layout preferences are discarded without affecting other preferences.


## Status

| Phase | State | Finished |
|---|---|---|
| 0: spike, go/no-go | done: GO | 2026-11-09 |
| 1: foundation (`hc-client`, `companion-state`, CI) | done | 2026-11-09 |
| 2: chat window MVP | done (gaps listed) | 2026-11-09 |
| 3: terminal pane | done (gaps listed) | 2026-11-09 |
| 4: the Hub | done: world, view, chats over it, mail flights, news, biome choice via the app's settings | 2026-11-09 |
| 5: panels | done: bottom bar, all seven panels, the quest window, the Party HUD with vitals and children, the worktree editor, the field's +/☢ and the sprite menu | 2026-11-09 |
| 6: write path and decoupling | **in progress**: the write path runs through the installed helpers (observe, quest, add, project-add, dismiss, worktree-admin); decoupling from Node is open | |
| 7: release | **in progress**: release build with precompiled shaders, `Waifu ADE.app` bundle (scripts/bundle-app.sh) with the assets under Resources, CI uploads it; signing/notarisation are the owner's | |

## Upstream to port

Features the TS/mod side gained after the port began, to carry into the Rust UI.

| Upstream commit | What | Affects | Port in |
|---|---|---|---|
| 42896d2 | Codex: the observer logs a running turn (prompt, queued relays, progress) before it ends | observer output gains `progress` and `children[].session` (ignored by the schema); chats fill without a change here | done (nothing to port) |
| 4f75cbc | Lineage: `parent` in spawn records and quests, `companion.parent` label; Hub draws parent→child links | state format (done in phase 1), Hub | 4 |
| ecd05c6 | Broadcast one message to every companion (Hub panel, `waifu broadcast`) | Hub bottom bar, CLI | 5 |
| 9613079 | Broadcast field created in init, not while rendering | Hub broadcast panel | 5 |
| ad337a8 | Sprites glow when hovered or held; blocked ones stand, hop and glow red | Hub sprites | 4 |
| 4489b07 | Random character picks avoid doubles (busy anywhere → project → worktree → roster), `src/cast.ts` | spawning (`waifu spawn`/`add`, Hub +, quests) | 6 (covered: the app spawns through the helpers, which use `cast.ts`) |
| bc54f78 | Broadcast as a small pop-up reaching top-level companions by default (`broadcastReceivers`), Everyone checkbox | Hub broadcast panel | 5 (done) |

## HANDOVER (2026-11-09, phases 4 and 5 done, 6 in progress)

Everything below is committed on `rust-client`.

### State of phases 4–6

**Done:**
- `app/crates/companion-hub`: the Hub's world in pure Rust, golden-tested against the mod
  (`tests/goldens.rs`; `scripts/build-hub-goldens.ts` writes `app/fixtures/hub/*` and the runtime
  assets `app/assets/biomes.json`, `app/assets/walk-bounds.json`; CI checks them with `--check`).
- `app/crates/companions/src/hub.rs` (the GPUI Hub view) compiles, is wired, and runs against the live
  core: islands with generated terrain and scenery, clearings with pills (the main checkout in green),
  walking sprites with name/state labels, hover/held glow, the blocked hop and red outline, lineage
  links, pan/zoom/fit controls, the Interstice backdrop. `HubView::member(key)` and `debug_state()`
  serve the title bars and the self-test.
- `main.rs`: the Hub fills the window; chats are floating windows over it (`FloatingChat`:
  title bar with portrait, `Name · project · worktree · terminal`, the live state chip, fold, close;
  drag by the title, resize by the corner mark; `clamp_window` keeps them on screen), opened from
  `HubEvent::Open` via `cx.subscribe_in`. The sidebar is gone. `--terminal T` opens one chat once
  the core's snapshot names the terminal. `--hub` is accepted (the Hub is always on screen).
- `ChatView.size` is set by the window that holds it; the list width and the terminal pane's 45 %
  come from it, not from the viewport.
- Self-test: `--selftest --no-heartbeat [--terminal T] [--mail-demo] --shot PATH --exit-after N` prints a
  `hub:` line (members, islands, walkers, frames, mean frame time, zoom, mail and news counts, the
  letters' and anchors' positions) and, with feature `selftest`, a screenshot. `--mail-demo` flies one
  letter between two companions of a project at 1 s; `COMPANION_MAIL_DEBUG=1` logs the feed intake.
  Note: the mod's `since` rule ignores relay events older than the Hub's own start, and startup takes
  about 2.5 s, so a planted event must be dated after that. Seen live, read-only, against a copy of the state dir: 7 companions on
  3 islands, mean frame 0.4–0.6 ms in a debug build; Mimi's chat open over the field.

- Mail flights: `companion-hub::mail` ports `receiveMail`/`advanceMail`/`mailFrame` and the art
  geometry, golden-tested against the mod's own scenarios (`app/fixtures/hub/mail.json`). The view
  reads `relays/events.json` about once a second, flies letters (`icons/mail.png`) with glows at
  both ends, and ticks at 33 ms while any are in the air.
- News: `companion-state::seen` reads and writes the mod's `<app home>/companion/seen.json`
  (merge on write, newer mark per terminal). The Hub reads status files once a second, marks the
  finished turns of chats in view (unfolded, active window) as seen, and labels the rest
  "✦ New reply" through `state_label`; the title-bar chip follows.

- Per-project biome choice and reduced motion live in the app's own settings file,
  `companion-state::settings` (`<app home>/companion/app-settings.json`), applied to the Hub at once.
- Phase 5 (started): the bottom bar with the mod's seven buttons and counts, and every panel as a
  floating window (`panels.rs`; pure parts in `companion-hub::panels`, golden-tested: completions,
  the ranked leaderboard, quest previews, state words):
  Quest journal (counts, foldable sections seeded from the board's preferences, cards with portrait,
  state, previews, estimate icons, poster and assignee; read-only), Leaderboard (ranked rows, per-project
  drill-down), Party (a plain roster for now), Broadcast (the pop-up: field, reach count, "show who",
  Everyone, per-recipient outcome; sends through `terminal.send`), Needs you, Shared instructions
  (edits `<app home>/companion/instructions.md`), Settings (scene motion, biomes per project).
  `--panel <kind>` opens one in the self-test.
- Phase 5 finished and the write path (phase 6) begun, all through the helpers `waifu install` puts in
  `<app home>/helpers/` (`companions/src/helpers.rs`: `run_helper` blocks on a background task, parses
  JSON, turns a non-zero exit into its first stderr line):
  - `companion-observe` every 5 s while anyone works/is blocked or a quest is starting/active, else
    every 20 s (`Main::refresh_observe`; `companion-state::observe` is the tolerant schema). It gives
    each quest its attempt, `canJump`/`needsYou`, the completion summary for the leaderboard, the
    workspaces' names and branches, and per companion its subagents and vitals. Without the helper the
    board file and the field stand in (`Main::quests`).
  - Quest window (`Content::Quest`, one per quest, opened from a card): title, portrait, state, poster,
    assignee, estimates, project, summary, details, outcome/status, worktree; Assign to (Random or a
    roster pick), Accept/Restart (`companion-quest accept <id> <rev> <character>`), Go to companion
    (opens the chat), Dismiss (`companion-quest dismiss <id> <rev>`). Section folds are saved with
    `companion-quest preference`.
  - Party HUD proper: per project (`+` = `companion-project-add <terminal> <spawn>`), per worktree
    (`name · branch`, `+` = `companion-add <terminal>`, ✎ rename, ☢ delete), cards with the portrait
    by state, hearts and the mana bar (`vitals.js` rules: valid 0–100, "old" after 30 min), the
    subagent summary, Dismiss (`companion-dismiss <terminal> <spawn>`, closes that chat).
  - Worktree editor window (`Content::Worktree`): rename (`companion-worktree-admin rename`), or the
    delete review (`inspect` → plan with token/phrase/branch/changes/terminals → `delete` → `status`
    polled once a second until done/failed, as party.js does). The window cannot be closed mid-job.
  - The field: `+` by the project title and on each pill, ☢ on non-main pills (from a local Claude or
    Codex companion, `Member::agent`), the sprite's right-click menu (Open chat / ☢ Remove). The Hub
    emits `HubEvent::{Menu, Add, ProjectAdd, Nuke}`; `Main` runs the actions and shows "…" while busy.
  - Busy keys and notices live on `Main` (`busy`, `notices`); `run_action` guards double launches.
  - Self-test: `--quest <id|first>` opens a quest window, `--menu-demo` the sprite menu; the self-test
    counts as a watcher even when another app has the focus (`SELFTEST`).

**Still to do (phase 6 remainder and 7):**
- Decoupling from Node: the write path shells out to the TS helpers (the same programs the mod runs),
  so `waifu install` and a Node runtime are still required. Porting `src/commands.ts`
  spawn/add/dismiss, `src/cast.ts`, `src/workspace-admin.ts` and the observer to Rust is the
  remaining phase-6 work; the UI side is done and would not change.
- `waifu install` must be run once for the `companion-spawn` helper; until then "Add project" uses the fallback.
- More tab shortcuts (⌘1…9, ⌘W) and reordering by drag; ⌃⇥ / ⌃⇧⇥ and ⌘⇧] / ⌘⇧[ exist.
- Keyboard focus and tab stops in the panels (the mod's `track_focus`/`tab_stop`), the Esc that drops a
  held sprite, Enter in the rename field (the Save button works).
- Toasts: the mod raises Herdr toasts for failed removals and spawns; here the notice stays in the panel.
- Sprite labels truncate but do not ellipsise like the mod's `truncate()`.
- Signing and notarisation of `Waifu ADE.app` (the owner's identity); a Homebrew cask or a GitHub
  release that publishes the CI artifact; a proper icon (the bundle uses the quest-journal menu icon).
- The release bundle has not been run on this machine (no full Xcode here: `xcrun metal` is missing,
  so only CI can build `--no-default-features`); the layout and the Resources lookup were checked
  with a dev binary placed in the bundle.
- Screenshots in the self-test need a display that draws: with the screen locked or the window fully
  occluded, GPUI paints no frame (`frames=1`) and `--shot` shows the first frame only; the `hub:`
  and `main:` lines still report the state.

### How to work on this

- Toolchain on this machine (installed 2026-11-09, nothing is on PATH by default):
  `export PATH="$HOME/.cargo/bin:$PATH"` (rustup stable 1.99, clippy, rustfmt) and
  `export ZIG="$HOME/.local/share/zig-aarch64-macos-0.17.1/zig"` (Zig 0.17.1 for libghostty-vt).
  CI downloads Zig with a pinned SHA-256.
- The app is **Waifu ADE** (binary `waifu-ade`, crate `companions`). Its data is in `~/.config/waifu`
  (`WAIFU_HOME`), its state in `~/.local/state/waifu` (`COMPANION_STATE_DIR`); `waifu install` puts the
  helpers there. The CLI moved both out of the Herdr app's folder on its first call after the change.
- Build the app: `cd app && cargo build -p companions` (`--features selftest` for screenshots; that
  feature pulls extra crates, so the first build of it needs the network). Dev builds optimise the
  dependencies (`profile.dev.package."*"`), so typing is usable in them; for daily use run `--release`. The default feature
  `runtime-shaders` compiles GPUI's Metal shaders at launch (~2.5 s) so no Xcode is needed; the
  release bundle is `scripts/bundle-app.sh` (`--release --no-default-features`, needs Xcode's
  `xcrun metal`; `BUNDLE_NO_BUILD=1` lays out an existing release binary). The app finds its assets
  in `COMPANION_REPO`, else the bundle's `Contents/Resources`, else the checkout it was built from.
- Library tests (no Zig/GUI): `cargo test --manifest-path app/Cargo.toml --workspace --exclude companions`.
- Golden generators (run after mod/TS changes, CI checks them):
  `node scripts/build-state-fixtures.ts`, `node scripts/build-chat-goldens.ts`, `node scripts/build-hub-goldens.ts`.
- Testing against the user's live core: **only ever attach their companions read-only (observe)**,
  run with `--no-heartbeat` and `COMPANION_STATE_DIR` pointing to a *copy* of the state dir. For input
  tests, create a throwaway terminal (`hc run --bg --name X`, `hc label X companion.character=...
  companion.spawn=s-test companion.agent=claude`) with a temp state dir, and `hc kill` + `hc rm` it afterwards.
- Drawing costs (GPUI): every frame rebuilds the whole scene, and a cached view's replay re-inserts each
  primitive into GPUI's bounds tree, which was the largest single cost. Paint many primitives inside
  `window.paint_layer` (one kind per layer, or kinds in GPUI's order: shadows, quads, paths, sprites) so
  the layer is ordered once. The Hub's field is a cached view (`FieldView`): call `redraw` when it
  changes; setters Main calls while drawing set `field_stale` instead (a notify during a draw counts
  only on the next frame). Measure with `--selftest --exit-after N` on a release build (`ps -o time`)
  and `sample PID 8`; `--particles` and `--zoom Z` help.
- Particles: `companion_hub::particles` (a `Look`, emitters by key, `burst` for events), stepped in
  `HubView::tick`, drawn by the motes canvas. New effects add a look and an emitter or a burst there.
- Owner's working agreements: pull `main` at every phase boundary and note upstream changes in
  "Upstream to port"; keep this log current; commit on `rust-client`.

## Log

### 2026-11-10: Selectable chat text; code blocks wrap and copy

Chat text is selectable: each line (replies, your messages, code) is one GPUI `StyledText` run recorded
with its layout (`DrawnLine`); a press on a line starts a selection, a drag extends it to the nearest
line, the selection is shaded in the runs, and ⌘C (the message field's Copy action, captured on the chat
root) copies it. A press on a link opens it instead. Lines are measured while painting, when scrolling
boxes clip, so nothing out of view is hit. Lines with effects and table cells keep the old per-segment
drawing. Code blocks wrap and scroll inside their box and have a Copy button. Self-test: `--select-demo`
drags across two lines and presses ⌘C (copying prints); `--click-link` now only clicks a link in view.

### 2026-11-10: ☢ on the main checkout removes the project

The CLI refuses to delete a main checkout, so ☢ there did nothing. Now it (in the Hub and the Party
panel) opens "Remove project": its local companions are dismissed (farewells, chats archived) and
nothing on disk changes; the window closes when every dismissal is done, or shows what failed. Party's
✎ opens the in-place rename at the click too. Self-test: `--remove-demo` (shows, dismisses nothing).

### 2026-11-10: Sortable tabs

Chat tabs drag to a new place (GPUI's drag and drop: `TabDrag`, a `TabGhost` follows the pointer); the
Hub stays first, and a drop on it lands first after it. The tab in front stays in front (`reorder`,
tested).

### 2026-11-10: Links that actually open

The first pass resolved only web links, and the chat's Files list had no click at all. Now
`links::resolve` also opens local files (absolute paths and `file://`, a host and `%XX` escapes allowed)
that exist and do not run when opened; link words split by inline code find their link; a link that
cannot open no longer hides a URL with the same words. The Files list opens a file as text or reveals it
(`companion-examine`, as in the mod). Terminal OSC 8 links go through the same resolver. All opening goes
through `open_link`, which the self-test prints: `--click-link` sends a real click (⌘-click in a terminal
tab) to the last chat link drawn or the terminal's first link.

### 2026-11-10: Rename in place; renamed clearings update

✎ on a worktree's pill opens a one-line editor where it was clicked (the name field and ✕; ⏎ saves,
Esc or ✕ aborts, errors under the line) instead of a window (`Main::rename_overlay`). A renamed worktree
now shows its new name: the Hub rebuilds its layout only on a change of shape, and its in-place refresh
updated the companions but not the clearings' names. Self-test: `--rename-demo`.

### 2026-11-10: Farewells

A companion dismissed, or removed with its worktree (the deletion plan's terminals), waves goodbye in a
toast ("{name} waves goodbye…") and its chats close, floating or tabbed (`Main::farewell`).

### 2026-11-10: Drifting backdrop, background animation, quest badges, rewards to the leaderboard

- The Interstice's silhouettes travel slowly left to right (`scene::drifting_frame`, `DRIFT` per layer,
  none under reduced motion); its cells are infinite and seeded, so new ones come in on the left. The
  mod's backdrop and the golden-checked `interstice_frame` stay still.
- The Hub keeps animating while another app has the focus; Settings' "In the background" can pause it
  (`pause_unfocused`). Read marks still need the focus.
- A session on a quest (starting or active, by its attempt's terminal and spawn) wears the quest log's
  icon over its head (12 world px, at least 7 px on screen).
- A quest turning completed sends one coin per level of payoff and one skull per level of effort from its
  companion to the leaderboard button, staggered, on arcs like the letters', and the button glows as they
  land (`companion_hub::rewards`, drawn by `Main::reward_flight` over the page; the button is measured
  while the bar paints). Sprites: `app/assets/rewards`, cropped by `scripts/build-reward-icons.ts`.
  Self-test: `--reward-demo`; the `main:` line shows the page box and the button's centre.

### 2026-11-10: Clickable links; a toast after deleting a worktree

Chat links open in the browser (targets found again in the raw message, `companion_chat::links`); in a
terminal, ⌘ underlines the link under the pointer and ⌘-click opens it (OSC 8 or a URL in the text,
soft-wrapped rows joined). Only http(s) and mailto open. A finished worktree deletion closes its window
and shows a toast (gpui-component's notifications, posted from `Main::render` through `Main::toasts`); a
failure keeps the window and its error. Self-test: `--toast-demo`. On your side of a chat, every bubble is
the width its lines wrap to, and one from the companion's own session (a sender with no character: a
background task finishing) is framed in her nameplate colour.

### 2026-11-10: Islands grown as an archipelago

Islands were packed in rows across the field (the mod's `packCircles` with a width), and the app picked
that width for the view's proportions: tidy rows. Now `scatterIslands` (battlefield.js, world.rs
`scatter_islands`) places each island at the free spot nearest the middle of those already placed, with
distances across weighted by the view's aspect (0.5–3), plus a seeded gap (64–128), angle and per-spot
bonus of up to a third of its footprint (`island_shape`, the clearings' scheme). `layout` takes the view's
height; the app's width search (`layout_for`) is gone, and the mod passes `battleH` (fixtures use its
650). Goldens regenerated; clearings unchanged.

### 2026-11-10: Particles, and a Hub that draws cheaply

Settings has **Particles** (off by default, hidden while motion is reduced): glowing motes in each
island's accent leave the lower edge of the plateau's rim (the bright band, `islands::RIM_DROP` under the
outline) and fall slowly down the rock face with a sideways sway, for 2.6–4.6 s. They are drawn over the
field, in their own layer. The base is meant for more effects: `companion_hub::particles` keeps one pooled `Vec`
(cap 1500, no allocation while running), interned looks, emitters matched by key (unchanged ones keep
their state, new or moved ones start prewarmed and a moved one's particles go, vanished ones let their
particles finish), bursts, emitters out of the view's reach idle and refill on their return, and sprites
written into a reused buffer. Twelve unit tests cover sampling, steady counts, the cap, culling, moves,
refills, sync and fades.

Drawing them showed that a Hub frame cost about 6 ms of CPU, mostly GPUI ordering each primitive in its
bounds tree. Two changes fix it: the field (islands, sprites, labels, links, letters) is its own cached
view, drawn anew only when something on it changes; and the backdrop, each island's terrain, the
lineage dots and the motes paint inside paint layers. Main draws whenever the Hub does, so floating chat
windows are cached views too (drawn anew when they notify or change size). Release build, four islands,
13–14 companions, CPU of one core (runs vary by a couple of points):

| | before | after |
|---|---|---|
| particles off (12.5 fps walking) | 11.2 % | 10.0 % |
| particles on (30 fps) | 21.1 % | 12.5 % |
| 400 / 1500 particles | | 13.9 % / 16.3 % |
| a chat window open, particles off / on | 22.3 % / – | about 10 % / 9–15 % |

The timer runs at 33 ms while motes fall; walking keeps its own pace (every ~66 ms), so in between only
the backdrop and motes are drawn. Self-test: `--particles` (on whatever the settings say, never saved),
`--zoom Z`, and `field_renders` / `particles` / `particle_us` on the `hub:` line. A review pass added the
move and refill handling, synced emitters only on a new layout or plan (not by a key string every frame),
widened the sprite cull for halos drawn larger than their world size when zoomed out, and marked the
field stale when a member changes in place.

A **Density** slider under the toggle (10–400 %, `particle_density` in the settings file) scales every
emitter and burst through `System::set_density`; dragging updates the field at once, letting go saves.

Also fixed: the chat's file-link parser cut strings by byte (`path[..7]`) and crashed the app on a link
text with a multibyte character at that spot (seen live: `…`).

### 2026-11-10: Clearings grown, not gridded; exact float parsing

Clearings take their size (15 % smaller, then ±12 %), gap (24–64) and packing from a hash of the worktree's
path, plus a seeded bonus of up to 80 px per candidate spot, so equal clearings stop lining up on a grid
(battlefield.js `campShape`, world.rs `camp_shape`; same in the mod, goldens regenerated). The new geometry
exposed a latent mismatch: `serde_json` reads decimals to the nearest float only with `float_roundtrip`, and a
clearing's edge one bit off decided whether a ground patch fit at y = 100. The workspace now enables it; the
golden comparison also allows 1e-9 instead of comparing rounded values exactly. The earlier rename commit had
left `ci.yml` and `scripts/bundle-app.sh` behind; they now build and upload `Waifu ADE.app`.

### 2026-11-10: Waifu ADE, and its own folders

The app is named Waifu ADE: binary `waifu-ade`, window and bundle `Waifu ADE`, bundle id `com.waifu.ade`,
CI artifact `Waifu ADE.app`. Its data left the Herdr app's folder: helpers, shared instructions, seen marks,
app settings, worktree names and jobs, pasted images now live in `~/.config/waifu` (flat; images keep
`attachments/companion/`, the path recorded in chats), the state in `~/.local/state/waifu`. The CLI does the
move once (src/paths.ts) and leaves links at the old places; the mod reads Waifu's folder through
`waifu-home.js`, and Herdr's folder keeps only the mod and a link to the images its previews use. The app
itself names no Herdr path any more; until `waifu install` has put the helpers in the new folder, the tab
bar says so. Seen live: the move ran on the first agent hook after the merge; the old app build, still
running, wrote one seen mark to the old place afterwards, merged by hand.

### 2026-11-10: Typing latency

Typing felt sluggish. Measured with the self-test's `--press` (43 keys into a chat draft; each key draws
the frame it dirtied) and per-render timing in the chat (`renders=… avg_render_ms=…` in its `state:`
line):

| build | floating chat | chat tab | idle redraws/s |
|---|---|---|---|
| debug, before | 54 ms/key | 36 ms/key | ~15 (chat and Hub alike) |
| release, before | 6.5 ms/key | 4.7 ms/key | ~15 |
| debug, optimised deps | 9.7 ms/key | 10 ms/key | ~2.5 (tab) |
| release, after | 5.9 ms/key | 5.5 ms/key | ~3.5 (tab), ~15 (Hub in front, by design) |

The chat's own render is 1 ms (release) / 2 ms (debug); the rest of a keystroke is the window's layout
and paint. What was wrong: the daily driver was the plain debug binary, where GPUI and text shaping run
unoptimised. `[profile.dev.package."*"] opt-level = 2` keeps our crates fast to rebuild and the
dependencies fast to run. The idle redraws came from the Hub's 80 ms walking tick (every window draw
re-renders every view) and from the core notifying on any terminal's event; now a chat redraws on a
core event only when its own terminal's record changed, the Hub only when the field's members changed,
and while a chat tab is in front the field does not walk or draw (it still reads the files once a
second for the tab chips). With the Hub in front, 12.5 frames/s is the walking rate, as in the mod.
**Run the release build for daily use** (`cargo build --release`, or the bundle).

Same day, the quest window lost its actions: its body was sized to the window, so with long details the
Assign-to picker and the buttons were clipped, not scrolled. Now the details scroll and the actions sit in
a footer that is always in view: Dismiss on the left in red, then Go to companion, Assign to (a dropdown:
Random, then the roster by name, one per quest window) and the gold primary Accept/Restart on the right.

Review round: opening a chat (window or tab) focused a handle no element tracked, so after ⌥→ typing went
nowhere until a click; the field's own handle is focused now, and the self-test's `--press` no longer
focuses for it (verified: real keys and Enter reached a throwaway terminal from a window and from a tab).
A hidden field's member changes now reach the tab chips (Main observes the Hub); the "down" banner
follows the core both ways; ⌥←/⌥→ pass through in a terminal tab (the shell's word jumps), ⌘⇧[ / ⌘⇧]
switch tabs everywhere; ⌘⏎ no longer submits; core events compare the chat's terminal by reference.

### 2026-11-10: Keyboard input put right; ⌥←/⌥→ between tabs

Enter in the chat inserted a newline instead of sending: GPUI resolves key bindings before any element's
key listener runs, and the kit's text field binds Enter, Tab, ↑/↓, Esc and ⌘V itself, so the chat's
`capture_key_down` handler never saw those keys (it must have been broken since phase 2; the self-test
sent through a method, not a key). Now the field is told `submit_on_enter` and reports `PressEnter`
(Shift+Enter still breaks the line), and the other keys are actions (`ChatHistoryUp`, `ChatComplete`,
`ChatStop`, `ChatPaste`, …) bound in `main()` on the field's own "Input" context after the kit's
bindings, so they win; a handler with nothing to do propagates and the field's binding takes the key.
Enter also sends the broadcast and saves the worktree name, as in the mod. ⌥←/⌥→ switch tabs through
GPUI's keystroke interceptor, which runs before bindings and handlers (a root key listener did not, and
Option+arrows would be word movement in a field). Self-test: `--press KEYS` dispatches real keystrokes
(outside the root's update, which redraws), after focusing the field. Checked on a throwaway terminal
with an empty state dir: Enter delivered the line (`got: hello from enter`), Shift+Enter and Esc did not.

### 2026-11-10: Tabs

A tab bar across the top (`tabs.rs`): the Hub first, then one tab per companion opened "in a tab"
(the sprite menu's "Open in a tab", or ⧉ in a floating chat's title bar, which moves that chat in with
its history and draft). A chat tab shows the chat at the page's size, or, with the Chat | Terminal
switch, the agent's own terminal session full-size (the terminal view's watching mode until a click or
a keystroke). "Pop out" returns the chat to a floating window. One chat per terminal wherever it lives:
opening a companion whose chat is in a tab activates the tab. The page under the bar is measured by a
ruler, so window boxes and the sprite menu are placed in page coordinates. Review round: the terminal
is opened when a tab is activated, never from render (which looped); switching back to Chat folds the
chat's own terminal pane; floating windows count as shown only while the Hub page is up; the chips
shrink before the mode controls leave the bar; `Main::chat` also finds tabbed chats, so the self-test's
`--tab chat|terminal` still drives them. Seen against a live companion, read-only: both modes.

### 2026-11-10: Projects in Settings, pinch zoom, the field laid out for the screen

Settings → Projects (above the biomes): a folder picker (`prompt_for_paths`), the agent dropdown and
a "Main checkout" checkbox on one row, "Add project" (`companion-spawn`, a new helper `waifu install`
writes; older installs fall back to the `companion-add` helper's exec line with `spawn`), and per
project "Remove", which dismisses every local companion through the cards' own `dismiss`. The kit's
widgets take the Hub's palette (`Theme::change(Dark)` then `Theme::update` with gold primary, dark
panels), so dropdowns and checkboxes no longer paint light-theme colours.

The islands were stacking: the mod lays them out for the view's width over the zoom at the last resize,
the port passed the pixel width. Now `layout_for` tries a few widths and keeps the one whose aspect is
nearest the view's, so a 16:9 screen gets a row of islands; the camera refits on a new shape or a resize
until the user moves it (`auto_fit`), and the Fit button hands it back. Trackpad pinch zooms around the
fingers (`on_pinch`). Review round: theme edits through `update` so tokens and the base layer follow; a
no-op camera change keeps auto-fit; the layout key is quantised to 16 px; `~` expands; a project with
only remote companions shows "remote only" instead of a dead button.

### 2026-11-09: Phase 7 begun (release build and bundle)

CI's hub golden check had failed on every `rust-client` push since phase 4: `islands.json` differs by
a few last-bit numbers on x86-64 (V8's math library is built with fused multiply-add on arm64, not
there), reproduced with `docker run --platform linux/amd64 node:24`. The `--check` now compares values
within 1e-9, as the Rust goldens do, instead of the text.

`runtime-shaders` is now a default feature of the `companions` crate rather than a fixed dependency
feature: dev builds keep compiling shaders at launch, the release bundle precompiles them.
`scripts/bundle-app.sh` builds `--release --no-default-features` and lays out `Waifu ADE.app`
(Info.plist from `app/bundle/`, icon from the menu icons, `mod/companion/{portraits,walks,icons,fonts}`
and `app/assets` under Resources); `ui::repo()` looks there when the binary runs from a bundle. CI's
macOS job builds the bundle, runs its `--help`, and uploads it as an artifact (unsigned). Checked here
with a dev binary in the bundle layout: `repo=…/Companions.app/Contents/Resources`, the Hub and the
panels up against the state copy.

### 2026-11-09: Phase 5 done, phase 6 begun (the write path through the helpers)

`origin/main` merged (bc54f78: broadcast pop-up, `broadcastReceivers`; already matched here). Hub,
state and chat goldens current.

The observer helper feeds the panels (`companion-state::observe`, `helpers.rs`, `Main::refresh_observe`):
quests with their attempt and session facts, the completion summary, workspace names and branches,
subagents and vitals. Quest window with accept/restart (with a character), dismiss and jump; Party HUD
with portraits, hearts and mana, subagent counts, `+`/✎/☢ per worktree and `+` per project; the worktree
editor (rename; delete with the inspect → confirm → poll protocol); the field's `+`/☢ buttons and the
sprite's right-click menu; dismiss from the card or the menu. `Member` carries the agent label so the
launcher of a worktree is a local Claude/Codex companion, as in party.js.

Seen against a fresh state-dir copy and a scratch app home with the installed helpers (read-only: the
copy's answers were removed first, so the observer's Codex sync could not type into a real form):
`observed=true children=7 workspaces=7`, 14 quests from the helper, the quest window and the panels
open. Screenshots could not be taken this time (the display drew no frames; see "Still to do").

Review round (write path): a forced re-observe asked for while a poll runs is kept and run next
(`observe_again`), and helpers have deadlines (180 s actions, 60 s observe) so a hung one cannot pin a
busy key or stop polling; the quest list is computed once per change (`quests_cache`), not per frame;
the Assign-to choice is per quest window; a finished removal spends its plan (no second "Yes, delete");
the heart icon index is an integer (`-0` made a missing file); an empty dismiss warning leaves no blank
row; rename pre-fills only a chosen name; `Member::can_launch` is the one launcher rule.

### 2026-11-09: Phase 4, the Hub view wired (continued after the credit stop)

Toolchain reinstalled (rustup stable 1.99.1, Zig 0.17.1; see "How to work on this").
`hub.rs` declared and compiled: a new `companion-hub` dependency, one borrow fix in the scene
tick (arenas and blocked keys gathered before walking), unused imports gone. `Main` rebuilt
around the Hub with floating chat windows (fold, drag, resize, close, live state chip) and
window-sized chats; `--terminal` waits for the core's first snapshot. Clippy `-D warnings`
and rustfmt clean. Hub goldens current.

Seen live (read-only, state-dir copy): 7 companions on 3 islands, walkers moving, mean frame
0.4–0.6 ms (debug). Release build, same field, 30 s: 5–8 % of one core (target < 10 %), ~115 MB resident, mean frame
0.26 ms at the 80 ms scene tick.

Mail flights and news ported (see "Done"); the relay feed and the seen file are the mod's own,
so the app and the mod agree on who has news. Seen live: four "✦ New reply" labels matching the
mod's Hub, and a planted delivery flying between two sprites.

Phase 5 started: bottom bar and the seven panels as floating windows over the field; the pure parts
(completions, leaderboard ranking, quest previews) are golden-tested against the mod. Seen live with a
scratch app home: the Quest journal with the real board (17 quests), the Leaderboard's ranking, the
Broadcast pop-up, Settings with the biome catalogue.

Third review round (panels): the board is read on a background task (a helper may hold its lock for
seconds); an unreadable settings file is reported and never overwritten with defaults; the Hub lays its
world out for its own measured box, not the window (there is a bar below it now); the shared
instructions save is whole-file (tmp + rename), capped at 32,000 characters, and refuses to overwrite
edits made elsewhere since the load; the broadcast field clears only if it still holds the sent text; a
quest's "Needs you" requires the attempt's own spawn, as the helper does.

Second review round (mail and news): the file refresh is timed (once a second) rather than counted in
ticks, so the 33 ms mail timer does not multiply it; the Hub pauses walking, flights and polls while the
window is inactive (the mod's `viewWatched`); seen marks are keyed by the session the chat shows, written
only when they change, and `mark_seen` replaces `seen.json` only while it still reads as it did, merging
and retrying otherwise (the mod's expected-text protocol); one anchor lookup type instead of three closures.

Review findings folded in: window moves/resizes and the Hub's pan and sprite drags run on
window-level mouse hooks while active (a floating chat occludes the view beneath, so hover-gated
handlers would lose the pointer and the release); wheel events over a chat stop at the window;
one window per terminal (a respawn takes it over) with the title following the field; the mod's
five-step cascade; a `herdr-core: …` banner whenever the line is down; frame times bounded.

### 2026-11-09: Phase 3 done (terminal pane)

Merged `main` at the boundary (`4489b07`). No state-format change; fixtures and
goldens current; Rust 39/39, TS 287/287.

**The pane** (`companions/src/terminal.rs`): `terminal.attach` →
libghostty-vt → GPUI, above the chat with a header (name, the program's title,
fold).
- Drawn from Ghostty's render state: resolved colours, `inverse`, `faint`,
  bold/italic, underline/strikethrough, wide cells, block/bar/underline cursor,
  clipped to the pane. Font: `COMPANION_TERM_FONT`, else MesloLGS NF when
  installed (Nerd/powerline glyphs, emoji via fallback), else Menlo.
- Input through Ghostty's key encoder (refreshed from the terminal's modes on
  every key: application cursor keys, kitty keyboard), ⌘V as Ghostty-encoded
  (bracketed) paste, ⌘C copies a mouse selection, the wheel scrolls back.
  Query replies go back as automatic input (kind 6 when negotiated).
- **Observe first.** The pane attaches read-only (with 2,000 lines of history),
  so looking never resizes the agent's terminal under another client. Clicking or
  typing reattaches as the active viewer, sends RESIZE (the core does not take the
  grid from the attach request alone) and display facts, and flushes keys
  typed meanwhile. An observed grid taller than the pane shows the rows around the cursor.
- Output is event-driven: `hc-client` `Stream::take_receiver` hands the inbound
  side to a reader thread, which wakes a GPUI task (no polling). Fixed on the
  way: a stream whose receiver was handed off read as closed and would have skipped its CLOSE.
- Mod rules for the chat: "auto" opens the pane while the agent reports
  `blocked` with no question waiting in the chat and folds it afterwards (only
  if auto opened it); slash commands open it with "… sent to the agent's
  terminal above · Back to chat"; a toggle in the hint row.

Verified live: Miso's 200×120 Claude Code terminal observed in a ~45% pane, anchored
on her prompt, and her grid unchanged afterwards. On a throwaway labelled
shell: typed commands ran, `stty size` inside it reported the pane's 22×123,
colours/powerline/Nerd glyphs/cursor drew correctly, and an OSC 7501
`state=blocked:kind=permission` report opened the pane by itself and
`state=idle` folded it. The terminal was removed afterwards. Unit tests cover key
mapping and the encoder's cursor-key mode.

**CI**: the macOS app job installs Zig 0.17.1 (pinned SHA-256) and runs the app's tests.

**Not yet (to do):**
- IME/compose input, mouse reporting to programs (clicks go to selection;
  the wheel always scrolls back), selection beyond the visible screen, Shift+click.
- Hyperlinks (OSC 8), images (kitty graphics), bell.
- The pane's height is fixed (45%), with no drag handle; no font settings UI.
- Terminals spawned by herdr-core get `TERM=xterm-ghostty`, and this shell had no
  terminfo for it (`tput`/`clear` failed). That's the core's environment, not the
  client's; worth checking whether Herdr installs the terminfo.

### 2026-11-09: Phase 2 done (chat window)

Merged `main` at the boundary (`ad337a8`). Upstream changed none of the chat
files the port mirrors; fixtures and goldens are still current; TS 286/286 and
Rust 36/36 tests pass.

**`companion-chat`** (pure Rust, no GPUI) ports the mod's chat logic:
prompt display (`<hc>` and cross-session relay envelopes, pasted-content
wrappers, attached images), the rich-text layout (`wrapSpans`,
`layoutBlocks`, `layoutTable`, `layoutRows`, `visibleRich`), face rules,
the reply row, text effects, turn labels, slash commands, file references,
the activity line, and box fonts.
`scripts/build-chat-goldens.ts` loads the **mod's own JavaScript** (with the
test fakes) and records its outputs. The Rust tests match all of them exactly:
16 envelope cases, 1,345 face combinations, 64 effect frames, 15 laid-out
rows (incl. over-long tokens, CJK, an over-wide table, effects across a wrap),
the typewriter, slash catalogs and file references. It also exports the
roster (`app/assets/roster.json`) from `sprites.js`.

**`companions`** (the app, GPUI): a companion list (live from the core) and
the chat. It reads the state dir like the mod (filtered to the current spawn)
and renders with the characters' box fonts, pixel frames, nameplates, turn
separators, your prompts (incl. companion senders with face and plate, image
thumbnails), her replies (bold/heading in her lightened plate colour, code,
links, list markers, tables, code blocks, file-reference lines, activity line),
the live portrait (talk frames while typing, blinks when idle, hearts while
working), typewriter, `<wave>/<rainbow>/<shake>/<pulse>`, and the reply row
("Thinking…", "Waiting for your input…", ...). Input: ⏎ send
(`terminal.send`, draft kept until delivered), ⇧⏎ newline, ↑/↓ and ⌥↑/↓
history, Esc (stop typing, close slash menu, interrupt via
`terminal.interrupt`), slash completion (Tab/⏎/arrows), ⌘V images from the
clipboard into `~/.config/herdr-app/attachments/companion/<uuid>.png` (no
Swift helper), right-click copies. Asks: Allow / Always / Deny / Answer in
terminal, and multi-page AskUserQuestion with single/multi select; answers
are written byte-identical to the box's. Heartbeat every 2 s
(`--no-heartbeat` for tests).

Verified live, with a `--selftest` driver and screenshots
(`Window::render_to_image`, feature `selftest`):
- Miso's real chat, read-only from a copy of the state dir: matches the mod's look.
- A throwaway labelled shell terminal + temporary state: a sent message ran in
  the shell; the pending bubble, blocked face and ask panel appeared; Allow
  wrote `{"answer":"allow"}`, which `ask.ts` accepts; a reply appended mid-run
  typed out with talk frames and animated effects. The terminal was removed afterwards.

Bugs found and fixed on the way:
- The typewriter could finish instantly when the clock ticked before the
  new row was laid out. It now waits for the layout.
- `build-state-fixtures.ts` treated all of `app/fixtures` as its own and
  would have deleted the chat goldens. It now owns only `state/` and `expected/`.

**CI**: Linux job adds the chat-goldens check and excludes the GUI crate;
new macOS job `rust-app` lints and builds the app.

**Not yet like the mod (to do):**
- Portrait cross-fade (220 ms) between expressions: swaps instantly.
- Terminal pane and toggle; slash commands don't open the terminal (phase 3).
- Codex questions: the answer file is written, but in the mod the TS observer
  then types it into Codex's form, and nothing does that without the mod yet.
- File references are shown, not clickable (mod: examine view); code blocks
  have no copy button or scrolling (first 14 lines).
- Question panel: no free-text answer, no keyboard navigation.
- Quest log, party HUD, vitals meters, worktree and instructions panels (phase 5);
  "seen" marks for the Hub's news badges.
- Double-click reply → tool details.
- Startup takes ~2.5 s (runtime shader compilation): precompile for release.

**Upstream quirks found** (the port reproduces them on purpose, since goldens
must match): file-reference detection turns inline code like
`python3 server.py` into a "file", and an ellipsis `...` into `..`. These are
worth fixing in `src/file-refs.ts`; the goldens would then be regenerated.

### 2026-11-09: Phase 1 done

Pulled `main` at the boundary (now at `ecd05c6`). No state-format change.
`scripts/build-state-fixtures.ts --check` still passes.

**`hc-client`** (`app/crates/hc-client`, std only + serde):
- Endpoint rules from herdr-core's docs (`HC_SOCKET`, `XDG_RUNTIME_DIR`,
  `/run/user/<uid>`, state dir, `HC_SESSION`). The config.toml `socket` override is not read yet.
- Framed protocol: plain `hello` → framed; calls with timeouts; typed RPC errors
  carrying herdr-core's `data.kind`; stream channels with credit; frames that
  race their opening reply are parked, not dropped.
- `events.subscribe` → `EventStream` (JSON lines split across frames) →
  `TerminalTable`, applying every event in herdr-core's table (created,
  restarted, removed, lost, finished, keep, status, turn, title, labels incl.
  `record`, size, foreground, doc) plus `missed` resync and stale-seq filtering.
- `terminal.attach` → `Attachment`: input, automatic input (kind 6 only when both
  hello and attach confirm it, else DATA), resize, focus, facts; drop = CLOSE.
- `Session`: reconnects with backoff, takes a fresh snapshot each time, and treats
  45 s without a heartbeat as a dead line.
- Typed `Terminal`/`Status` (status is an object, `{state, app, kind, msg,
  progress}`, which the phase-0 probe had wrong) and `CompanionLabels` incl. `parent`.
- Tests: 10 unit, 3 against an in-process fake core (events split across
  frames, early first paint, credit/input/resize/close, reconnect after a core
  restart), 4 schema checks against the vendored `hc-0.1.19.openrpc.json`.
  3 opt-in live tests (`-- --ignored`) pass against the real core: every live
  record parses; observe-attach first paint 2.2 ms; typed round trip on a
  throwaway shell 2.1 ms (shell removed afterwards).

**`companion-state`** (`app/crates/companion-state`, serde + rusqlite bundled):
- Typed records for chat items (all block/span kinds, attachments, activity,
  sender, queued/ended), status, spawns (incl. `parent`), asks (incl.
  questions and Codex call ids), relays, subagents, vitals, and the SQLite quest board.
- Readers with the TS side's tolerance (broken lines skipped, v1 lines
  upgraded, missing files = nothing). `file_key` matches `fileKey` exactly.
- Writers for what a chat client owns: answers (create-only, byte-identical to
  the box's) and the alive heartbeat.

**Contract between TS and Rust**: `scripts/build-state-fixtures.ts` writes
`app/fixtures/state/` with the real TS store functions (typed, so `tsc` checks
it) and `expected/` with what the TS readers return. `tests/fixtures.rs` must
read `state/` into exactly `expected/`; an unknown field fails it. Verified by
mutation: an injected field fails the Rust test, and the generator's `--check`
reports stale fixtures. It caught a wrong guess right away: `ALIVE_MS` is 6000, not 5000.

**CI**: new `rust` job: fixture freshness, `cargo fmt --check`, `clippy -D warnings`, tests.

Totals: 24 tests passing, 3 live tests opt-in, clippy clean.

### 2026-11-09: Phase 0 done (GO)

Spike in `.ideation/phase0-spike/` (local). Results are in the plan. Stack:
`gpui-pre` 0.3.12 + `gpui-component` 0.9.1, crates.io `ghostty-vt` 0.8 (Zig 0.17),
our own GPUI terminal element. Gotcha: `gpui-pre-platform` needs feature
`font-kit` on macOS or no text renders.
