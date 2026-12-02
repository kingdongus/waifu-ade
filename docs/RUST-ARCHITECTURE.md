# Waifu ADE: architecture review and suggested improvements

A review of the Rust app under `app/`, with six suggestions. It was written at `1a45898`
(2026-11-14) and re-measured at `73fd6999` the same day, after weather, lifecycle, atmosphere,
uber effects and resonance flow had landed; the figures below are the later ones, with the earlier
in brackets where they moved. Each suggestion is meant to leave observed behavior unchanged and to
be landable on its own. Progress is recorded under each suggestion and in the table at the end.

## Where the code stands

| Crate | Lines | Tests | Role |
|---|---|---|---|
| `hc-client` | 1,800 | 21 | herdr-core socket client, checked against the OpenRPC schema |
| `companion-state` | 3,700 | 31 | read-only access to the state directory and agent transcripts |
| `companion-chat` | 2,000 | 22 | chat logic without a window |
| `companion-hub` | 13,200 (10,400) | 145 (98) | the world without a window: islands, terrain, Hearth, combat, lighting |
| `companions` | 27,000 (21,600) | 22 (17) | the GPUI binary |

The boundaries between crates are sound. Dependencies run one way, the four library crates need no
window to test, and every contract with the outside (core protocol, state formats, the mod's
generators) is pinned by a schema, a generated fixture or a golden test. Writes go through the
installed TypeScript helpers, so the app keeps no agent state of its own.

The weakness is inside `companions`. Over half the Rust code lives there with almost no fast tests
and almost no internal boundaries:

- `HubView` has 86 fields (80), `Main` 79, `ChatView` 62.
- 17 files under `hub/` opened with `use super::*` (70 files held the glob when test modules are
  counted, as an earlier version of this list did). They are parts of one `impl HubView`, so each
  can read and write every field. The newer features each have a state struct of their own
  (`Weather`, `Lifecycle`, `Atmosphere`, `uber::Effects`, `resonance_flow::Visuals`), but their
  code is still an `impl HubView` block. (The globs are gone since `c7f5eb23`; the `impl HubView`
  blocks are not.)
- `field` is 657 lines (591), `workshop` in `menus.rs` 495 (234), `hearth_field` 353 (314),
  `window` 333, chat's `row` 314.
- The self-test is one 852-line function (808) in `main.rs` with about 40 progress flags, driven by
  51 command-line arguments.
- The crate's safety net is the native smoke suite (`scripts/smoke-hearth.py`, 1,352 lines, several
  hundred cases). Each case opens a window, takes focus and asserts on printed debug lines after a
  fixed number of seconds.

The bugs found during the performance sweep came from this shape: a cache key that missed one input
(pills shared across projects, a stale bar height on resize), a hover claim that one building took
from the next, and six smoke cases that had failed unnoticed because their waits were shorter than
the animations they watched.

## 1. Split `HubView` into parts that own their state

**Problem.** Any method can touch any of 80 fields, so nothing states which inputs a piece of
drawing depends on. A cache key is then a guess about those inputs.

**Change.** Group the fields into structs with their own methods, and pass each method only what it
reads. The fields already fall into groups:

| Part | Fields today |
|---|---|
| Camera and fitting | `camera`, `restore_camera`, `viewport`, `menu_inset`, `fitted`, `auto_fit`, `measured` |
| World layout | `layout`, `layout_key`, `satellites`, `island_centres`, `member_arenas`, `obstacle_spaces`, `geometry_dirty`, `world_dirty`, `prepared_size` |
| Cast | `members`, `walkers`, `plans`, `companion_targets`, `names`, `statuses`, `busy`, `gone`, `questing`, `uber` |
| Pointer | `hover`, `spotlight`, `ui_target`, `drag`, `pan`, `suppress_click`, `down_shown` |
| Frame clock | `started`, `last_step`, `last_refresh`, `tick_n`, `frame_pending`, `frame_due`, `redraw_due`, `frame_times` |
| Notices | `asks`, `pending_asks`, `mail`, `mail_text`, `shown`, `seen`, `notified`, `rewards` |
| Draw caches | `images`, `scenery`, `pills`, `titles`, `sprites`, `field` |

`hearth`, `landscape`, `combat`, `spires`, `lighting`, `ambient` and `particles` are already structs
of their own. They need the second half of the step: their code moved from `impl HubView` to
`impl Hearth` and the like, taking the camera and viewport as arguments.

**How.** Start with the Hearth, because it is the most self-contained. In `hub/settlement.rs`,
88 of the field accesses are `self.hearth`, 14 are `self.camera` and 6 are `self.viewport`; little
else is touched. The steps:

1. Move the hover and hit-testing functions to `impl Hearth`, with a signature such as
   `fn hover(&mut self, pointer: Pt, camera: &Camera, viewport: &Viewport) -> HoverChange`.
2. Return what the Hub should do (redraw, open a panel) as a value in place of calling
   `cx.notify()` inside.
3. Replace `use super::*` in that file with explicit imports. The compiler then lists every
   remaining reach into the Hub.
4. Repeat for the pointer state, then the frame clock, then the cast.

**Gain.** The Hearth's hover logic becomes testable with a pointer position and a camera, with no
window. The hover overlap bug and the vanishing hit strips would each have been a ten-line unit test.

**Risk.** Low per step, since each is a mechanical move that the compiler checks. The risk is in
doing all of it at once; do one part per commit.

**Progress (2026-11-14).** Nine parts are done.

- **The Hearth.** `hub/settlement/pointer.rs` holds which building is hovered and what was last
  drawn outlined (`Pointer`: `enter`, `leave`, `forget`, `art_changed`). `hub/settlement/framing.rs`
  holds the home camera, the visibility test, the silhouette's hit boxes and `Drawn`, the one
  struct the retained settlement's redraw is decided from (it replaced five separate fields).
  `Hearth` itself gained `spot`, `set_navigation`, `sync_activity`, `animating` and
  `take_outdated`; the `HubView` methods of those names are now one-line callers. Neither new file
  uses `use super::*`. 12 unit tests, among them the two bugs fixed in `4829ebf`: a late leave
  taking the hover from the next building, and a strip vanishing at far zoom.
- **The frame clock.** `hub/clock.rs` (`Frames`) decides whether the world steps on a display
  callback. Six tests cover 60, 120 and 30 Hz displays, a late call and a hitch.

- **The field's pointer.** `hub/gestures.rs` (`Gestures`) replaced six fields (`hover`,
  `spotlight`, `ui_target`, `drag`, `pan`, `suppress_click`) and the logic in `mouse_move`,
  `mouse_up` and three listeners. A pointer move returns what it asks for (`Motion::Carry` or
  `Motion::Pan`); the Hub applies it. Eleven tests cover the pan and carry thresholds, a carry on
  a flattened island, the click that ends a carry, and the spotlight's four seconds.

- **The camera's following.** `hub/following.rs` (`Following`) replaced `fitted`, `auto_fit` and
  `restore_camera`, which were set in seven places: whether the camera is refitted when the field
  changes shape, a saved camera waiting to be put back, and what is saved with the workspace. Six
  tests. `camera` and `viewport` themselves stay fields of the Hub: about 160 places read them.

- **When the field is laid out again.** `hub/shape.rs` holds `Shape` (who stands where: projects,
  worktrees, the characters in each) and `Staleness`, which replaced `world_dirty`,
  `geometry_dirty`, `prepared_size` and `layout_key`. The key had been a string built with
  `format!("{:?}")` and compared as text; forcing a new packing was "clear the string". The shape
  is now compared against the groups without building anything, and recorded only once the field
  is packed in it. Seven tests, among them that a state change, news or a rename keep the shape.
  This is only the staleness record: the layout itself (`layout`, `satellites`, `island_centres`,
  the arenas) stays in the Hub, and inputs of the packing that are not in the shape (sprite
  bounds, island growth, an island's biome and its life) still rely on the caller asking for a new packing.

- **Reports.** `hub/reports.rs` (`Reports`) replaced `asks`, `pending_asks`, `statuses`, `seen`
  and `mail_text`: what the state directory says of the companions, read once a second. Which
  finished turns to mark as seen is a function of its own. Five tests, among them that a status
  left by an earlier session on a reused terminal is not this session's. `asks` went altogether:
  it was the set of terminals with a pending request.

- **The walkers.** Two functions in `hub/navigation.rs` take the maps they work on, so they are
  tested without a Hub. `place` is what `prepare` did for the cast: a walker for every companion
  on first sight, gone with its session, put on clear ground when its island has terrain. `walk`
  is what `tick` did to every walker: step it unless it is blocked, in an encounter or under the
  pointer, hop it while blocked, and refuse a step that would cross terrain. Seven tests; one
  seats three companions in six swamps and checks at every step that they stand on clear
  ground, that no step crosses terrain, and that steps were in fact refused. The maps themselves
  (`walkers`, `member_arenas`, `obstacle_spaces`) are still fields of the Hub.
- **When an island is planned anew.** `placement::plan_outdated` is the eleven-line condition
  `prepare` held inline (another biome, seed or number of clearings; two or more off while the
  islands ease, anything off once they rest), and `plan_signature` the token its scenery is kept
  by. Five tests.

- **Imports by name.** The 17 files under `hub/` that opened with `use super::*` now import what
  they use. (The "70 files" counted at the top of this document included test modules, where the
  glob is the convention; 17 was the number of files whose own code relied on it.) The compiler
  did the work: each file's glob was removed and the names it then missed were added from the
  Hub's own import list. Every one of them still imports `HubView` and extends it, so this shows
  the coupling; it does not remove it. The import changes cannot change behaviour: the same
  items are named. (The commit that made them, `c7f5eb23`, also carries review follow-ups to the
  walkers' test and the chat's pending rows.)

Not done: the Hearth's drawing (`hearth_field`, `sanctuary_*`) is still `impl HubView`, because its
listeners are the Hub's; the world layout itself, `members` and `plans` are still fields of the
Hub, and `prepare` is still about 130 lines.

## 2. Derive cache keys from the drawing's inputs

**Problem.** `PillKey`, `TitleKey`, `TabsKey` and `BarKey` are written by hand beside builders that
can read anything through `&mut Context<HubView>`. A builder that starts reading one more value
shows stale content until someone notices.

**Change.** Make the key the builder's only input. `retained.rs` already passes the key to the
builder; the remaining gap is that the builder also receives the Hub's context. Narrow it:

- The builder takes `&K` and a small handle that can only register listeners (clicks dispatch back
  to the Hub by name), not read Hub state.
- Anything the drawing needs must then be a field of the key, or the code does not compile.

Apply the same rule to `hub/pixels.rs` rasters and the scenery cache: one struct per cache holding
every input, hashed or compared as a whole.

**Gain.** A stale cache becomes a compile error. This also resolves a leftover from the sweep
review: `tabs_key` clones a `Member` per chat tab and stats `companion-observe` every frame, which a
narrower key would make visible and cheap to fix.

**Risk.** Low. It depends on step 1 only for the Hub's pills and titles.

**Progress (2026-11-14).** Done for three of the four retained parts.

- **Pills and titles.** `worktree_pill` and `project_title` take their key and a `retained::Wire`,
  which can only turn an input event into a `HubEvent`. They can no longer read the Hub.
- **The tab bar.** `Main::tab_bar` is an associated function of `TabsKey`, the repository path and
  a `chrome::Wire` that only attaches listeners. Making it compile showed what the bar had been
  reading outside its key: a terminal tab's fallback title (from the tab's folder), a chat tab's
  name and plate colour from the roster, and the Ubermode session. All are in the key now, and a
  chat chip's key holds only what is drawn in place of a whole `Member`.

Not done: the bottom bar (`Main::bar_buttons` in `toolbar.rs`) still reads the window, because its
items hold focus handles, a scroll handle and the skin's own cache. The raster cache in
`hub/pixels.rs` needs nothing: its key is already one enum (`Source`) holding every input. The
scenery cache is unchanged. The tab bar's key still checks for the
`companion-observe` helper on disk every frame.

## 3. Take the self-test out of `main.rs` and make it a script of steps

**Problem.** `selftest` polls every 100 ms and decides what to do from about 40 booleans and the
elapsed time. Adding a case means adding a flag, an argument and a branch to one function. Cases
wait a fixed number of seconds, so they are slow when the app is fast and wrong when an animation
takes longer than the wait.

**Change.**

1. Move the function and `Args`' test-only fields into `selftest.rs` behind the `selftest` feature.
   Release bundles then carry none of it.
2. Describe a case as a list of steps: `Wait(condition)`, `Click(target)`, `Press(keys)`,
   `Hover(target)`, `Shot(path)`, `Expect(condition)`. One small interpreter runs the list.
3. Let `Wait` and `Expect` test a condition on app state (the Beacon's stage, the hovered building,
   the open panel) with a timeout, in place of sleeping.
4. Have the app write one JSON line per case result. `scripts/smoke-hearth.py` then compares fields
   and stops matching substrings of debug output.

**Gain.** Cases finish as soon as their condition holds, which shortens the suite and removes the
class of failure fixed in `4829ebf`. A failing case reports which condition was not met. The 40
`println!` calls in `main.rs` that exist for the script go away.

**Risk.** Medium, because all 396 cases pass through it. Port the cases family by family and keep
the old path until the last family has moved.

**Progress (2026-11-14).** Sub-step 1 only, and only its first half: the driver and its screenshot
helper moved unchanged to `selftest.rs` with explicit imports, which took `main.rs` from 2,923 to
2,049 lines. It is still compiled into every build and still one function.

Waiting on a condition has a first form. `--exit-when K=V,..` ends the self-test once the Hub's
debug line has all the given words, and `--exit-after` becomes the time allowed. The state must
have been lacking before and must last three readings (0.6 s): a state that already holds at
launch is not the state after the change a case makes, and one matching reading may be a value
passing through. The app prints `exit-when: met at 5.1s`, or which words it timed out waiting for,
and the script fails the case on the latter before any other check. A case opts in with
`until=[...]` in `scripts/smoke-hearth.py`. Two cases use it, each with 20 s allowed: `live-change`
(8.8 s from launch to exit where it took about 11.5) and `removed` (6.6 s where it took about
13.5). Writing the first condition showed what these cases wait for: not the Beacon's target
stage, which changes at once, but `beacon_visual_stage`, which settles seconds later; the fixed
waits had been a guess at that.

Known limits: the condition is matched against the words of a debug line meant for people, so
renaming a field there turns a condition into a timeout (which the case then reports by name);
and the line is built five times a second while a case waits.

What the suite is made of now (860 cases, 5,577 s of set waits, measured 2026-11-14) limits what
conditions can win. The 25 longest cases (45 s to 265 s each, about 1,500 s together) record a
timeline of frames while a population cycle plays: their length is their content, and they
cannot end early. 538 cases use the default 4.5 s, about 2,400 s together: each does a timed
click or key press and looks at the result, so shortening them means turning the timed steps into
steps that wait for their effect, which is the rewrite below. Cases that only wait for a state to
settle, as the two ported ones do, are few.

Not done: the other cases still wait by the clock (the cases that set `seconds` do so because they
wait for something; each needs its condition named). Steps as data and the JSON result line are
not started. Cases with timed hover or click sequences cannot simply end early: their steps have
to become conditions first.

## 4. Move decisions out of the long drawing functions

**Problem.** `field`, `hearth_field`, `window` and chat's `row` each mix three jobs: deciding what
is shown, computing where, and building GPUI elements. Only the third needs a window, but all three
can only be tested through one.

**Change.** Split each into a plain function that returns a description, and a short function that
turns the description into elements. For `field`:

- `fn field_plan(&self) -> FieldPlan` returns the sorted actors with positions, the labels with
  their boxes, the pills and titles with their keys, and the visible layers.
- `fn field(&mut self, plan: FieldPlan, ...) -> AnyElement` only builds elements.

`companion-hub` already works this way (`panels.rs`, `rpg_ui.rs` hold the pure parts), so this
extends an existing pattern; where a plan needs no GPUI types, it belongs in that crate.

**Gain.** Draw order, label placement and visibility become unit-testable. The plan is also the
natural place to count elements, which is what a frame costs (about 6 µs each).

`workshop` in `menus.rs` (495 lines) is a fifth candidate.

**Risk.** Low to medium. The pixel-diff scripts from the sweep can confirm that output is unchanged.

**Progress (2026-11-14).** A first slice, not the plan types.

- `hub/placement.rs` holds decisions `field` used to make inline: the draw order of companions in
  a clearing, a pill's width and its place beside the spire, a title's height, a blocked
  companion's hop and lift, and the "near the view" test for effects. Eight tests.
- `settlement::scene` returns the settlement's ordered draw list for a Beacon stage and a hovered
  building; `hearth_field` draws it. Three tests run it against the bundled art for every stage.

- `field` is split by what it draws. One companion (sprite, outline, shadow, badges, hit box, its
  encounter, label and link anchor) is `HubView::actor`, which takes a `Clearing` and returns an
  `Actor`; the lineage links are `lineage_links`; letters and glows are `mail_layer`. `field` went
  from 652 lines to 313 (it was 657 at `73fd6999`; the placement functions had taken five);
  `actor` is 275. This is a move, not a plan: `actor` still decides and
  builds elements in one pass, and still records screen positions and draws on the combat budget as
  it goes. It also still clones a companion's key three times and its `Member` twice per frame for
  its listeners, which is now easy to see and worth removing.

- `hearth_field` is split the same way: one building's hit area and label is
  `HubView::building`, which takes a `Site` (what all buildings of one drawing share). `hearth_field`
  went from 284 lines to 138 (353 at `73fd6999`); `building` is 153.

- `workshop` in `menus.rs` (about 495 lines) is one method per section of the Workshop (toggles,
  lighting, graphics, projects, harnesses, roster) and about 15 lines itself. The condition its
  blocks repeated, "in the open section, or found by the search", is `shown`, with a test.
- `floating.rs` holds what `Main::window` decided inline: a window's box and title bar heights
  for a page and a dock (`frame`, `dock_clearance`), a chat's title and the worktree editor's.
  Six tests. `window` itself is still about 315 lines of element building.

- Chat's `row` (314 lines) is a dispatcher over three: `row_separator`, `row_yours` and
  `row_reply` (211 lines, the reply with its effects and links). The chat's layout was already
  decided apart from its drawing, in `companion-chat`.

- `placement::Stance` is how one companion stands in its clearing in a frame: the body box of
  the frame drawn, its hop and lift, how far down the flattened island it stands, and from those
  its feet, the point a jump and the rewards aim at, and where links attach. `actor` computes it
  once and draws from it. Four tests. This is the first real plan value: the numbers are decided
  before any element is built. Three other places still work out a companion's anchor by hand,
  each with its own fallback box (`mail_anchors`, the off-screen link ends, the debug line);
  they and the walkers' `foot` share the sprite's inset by name.

Not done: plan types for the rest. A full `FieldPlan` (labels, order, visibility) is the remaining
work; `window`'s drawing, `row_reply` and `render_inner` (270 lines) are long but single-purpose.

A window is drawn where `floating::frame` puts it, but the box kept for it (while dragging, and
when a saved window is put back) is clamped to the page alone, on purpose: the dock comes and
goes, and an untouched window keeps its size when the dock that made it shorter slides away. (A
drag starts from the box as drawn, so a window moved while a tall dock shortens it keeps the
shorter size; that is as it was.) A review pass
suggested one rule for all three; `scripts/smoke-view-session.py` showed why not (a saved panel
came back 28 px shorter).

## 5. Give `Main` the same treatment, after the Hub

**Problem.** `Main` owns the window, the tabs, the panels, the menu dock, the bars, the inbox, the
vitals and the refresh timers, and `impl Main` blocks are spread over about 20 files.

**Change.** The same grouping as step 1: tabs, panels, bars and chrome, and background refresh each
become a struct that `Main` holds. Do this last among the structural steps, because `Main` changes
less often than the Hub and has caused fewer bugs.

**Risk.** Low per step, as in step 1.

**Progress (2026-11-14).** Two parts. `poll.rs` (`Poll`) replaced five fields and two blocks of
conditions that paced the board read and the observer helper: one run at a time, five seconds
apart, twenty while nothing happens, a forced run queued behind a running one. Six tests.
`quest_watch.rs` (`QuestWatch`) replaced four fields of `Main`
and a method in `panels.rs`: it takes each reading of the quests and says who is on one and which
were completed since the reading before. Five tests, including that what is already done at the
first reading is not rewarded. Tabs, floating windows, the broadcast form and the worktree and
project editors are still fields of `Main`.

## 6. Mod parity: decided, the Rust client stands alone

**Decision (2026-11-14, the owner).** The Rust app and the Herdr mod do not have to be bit-identical.
That requirement existed only to get the mod ported to Rust. The port is done, so from here on
deviations are acceptable, and work on the app may proceed as if only the Rust client existed.

**What this means in practice.**

- A change to the Rust app needs no matching change in the mod, and no check against the mod's
  JavaScript. Backports to the mod are out of scope.
- The golden fixtures under `app/fixtures` (built from the mod by `scripts/build-chat-goldens.ts`
  and `scripts/build-hub-goldens.ts`) are now regression fixtures for the Rust code. When a Rust
  change alters an output on purpose, update the fixture to the new Rust output; do not regenerate
  it from JavaScript, and do not change the Rust code back to match.
- `companion-hub`'s generators no longer have to draw the same numbers as V8. `js.rs` and the
  `libm` calls may stay while nothing forces a change (replacing them would regrow every existing
  island), but new code need not follow JavaScript number semantics.
- The state directory formats are a separate matter and still binding: the TypeScript CLI and hooks
  write them and the app reads them (`companion-state`, `app/fixtures/state`).

The module comments in `companion-chat/src/lib.rs` and `companion-hub/src/lib.rs` say the same.

**What the decision allows beyond this.**

- **Ported shapes can go.** Code in `companion-hub` that keeps a JavaScript shape so that it reads
  1:1 against the mod may be written as ordinary Rust when it is next touched, as long as its
  output stays the same. The crate-wide `clippy::manual_clamp` allowance exists only for that
  shape. A plan type added for suggestion 4 need not mirror anything in the mod.
- **The golden build scripts have no further use.** `scripts/build-chat-goldens.ts` and
  `scripts/build-hub-goldens.ts` regenerate fixtures from the mod's JavaScript, which is now the
  wrong source. They should be deleted (or refuse to run) so nobody overwrites Rust-owned fixtures
  with mod output. `scripts/build-state-fixtures.ts` stays: it pins the state formats.
- **`mod/` cannot simply be dropped.** The app reads its art from there at run time: portraits
  (`ui.rs`), walk sprites (`hub.rs`), quest icons (`journal.rs`), and the ecosystem and satellite
  assets in `companion-hub`. Retiring the mod's JavaScript would first need the art moved under
  `app/assets` and those paths changed. That is a packaging task of its own, not part of this list.

## What I would leave alone

- **The crate split.** It is the best part of the design.
- **The vendored GPUI patch.** It is small and documented; the cost comes at upgrade time and is
  already described in `app/vendor/README.md`.
- **The write path through the TypeScript helpers.** Porting it would duplicate tested logic for no
  user-visible gain.
- **A full rewrite of the Hub's drawing into retained views.** The sweep measured where retention
  pays (static interface) and where it costs (many overlapping text labels were 9% slower); see
  `docs/PERFORMANCE.md`.

## Order, size and state

| Step | Effort | State on 2026-11-14 |
|---|---|---|
| 1. Split `HubView`, Hearth first | several small commits | Hearth state, frame clock, pointer gestures, camera following, layout staleness, state reports and the walkers done; imports are by name; the world layout itself remains |
| 2. Keys as the only builder input | small | pills, titles and tab bar done; bottom bar and scenery cache remain |
| 3. Self-test as steps and conditions | largest | moved to its own file; exit on a condition exists and two cases use it |
| 4. Plans for the long drawing functions | medium | placement functions, the settlement's draw list, and `field`, `hearth_field`, `workshop` and chat's `row` split and `window`'s decisions done; plan types remain |
| 5. Split `Main` | several small commits | quest bookkeeping and read pacing done; the rest remains |
| 6. Mod parity | a decision | decided |

Steps 1 and 3 give the most: the first makes the Hub's logic testable without a window, and the
second makes the tests that do need a window fast and exact.

The `companions` crate went from 22 to 117 unit tests in this pass. Each change was checked with the
crate's tests in both feature configurations and, once, with the native smoke cases that touch
the changed code (17 in all: Hearth hover and leave, Beacon stages, tabs, pills, rewards, carrying
a companion, panning).

Two review passes ran over the commits. The second found that the exit condition could be met by
the state at launch or by a value passing through, and that its timeout could name nothing; those
are fixed as described under suggestion 3. The first found no correctness bugs. Four of its five cleanup points were
applied: the self-test's outline report comes from what the settlement draws, the draw order sorts
in place as it did before, the Hall of Legends point reuses the building spots, and `take_outdated`
says by its name that it records the drawing. The fifth stands: `QuestWatch::demo`, the self-test's
reward, is compiled into every build.

## Found on the way

- **The branch did not build without the `selftest` feature** at `73fd6999`: two self-test debug
  lines called functions that exist only with the feature, and one example lacked its
  `required-features`. CI runs `cargo test -p companions` without the feature, so it was failing.
  Fixed in `4f2b53ee`.
- **Strict Clippy failed across the workspace** at `73fd6999`: about 45 findings in code from that
  commit, in `companion-hub`, `companion-state` and `companions`, so CI's `-D warnings` steps
  failed. Fixed: most were mechanical (nested `if`s, `is_multiple_of`) and applied by
  `cargo clippy --fix`. None of the fixes changes a value. An earlier version of this note said two
  findings would change generated numbers; that was wrong. The `FRAC_1_PI` finding was a colour
  channel of 0.318, and the float with excess digits already rounded to the same `f32`. The
  weather's motion does use 6.28 and 3.14 for 2π and π; those are kept as written and the lint is
  allowed there, because the exact constants would move every particle slightly. With this, every
  step of `.github/workflows/ci.yml` for the Rust app passes locally: format, strict Clippy for
  the libraries and for `companions`, 291 tests, and the build.
- **A forced board read asked for during a read is dropped: not the bug it was taken for.** A
  review pass suggested that after an action the board could show the state from before it, and
  that queueing the read would help. No action forces a board read (they force the observer);
  only launch and opening a panel do. So a change that queued such reads (`d0838404`) fixed
  nothing, kept the Hall of Legends in its loading state for one more read after a failed one,
  and was taken out the same day. What remains true: while the observer fails or has no quests,
  the board file is what is shown, and it is re-read only every five seconds, so an action's
  effect can take that long to appear there. Fixing that would mean forcing a board read after
  actions; not done.
- **A biome change left the obstacle map stale.** Changing a project's biome in the settings
  marked the world as changed but did not ask for a new packing, and the packing is the only
  place that rebuilds `satellites.obstacles` (project to biome), so clearings and routes kept
  avoiding the old biome's obstacles until a companion joined or left or the window was resized.
  Fixed (2026-11-14, on the owner's word): a biome change asks for a new packing. Two review passes
  read the code this way and the smoke cases that pick a biome pass; the stale map itself was not
  reproduced in a running app before the fix. Side effects of the fix, all the ordinary effects of
  a packing: a camera that follows the window is refitted, the islands' satellites settle again,
  and (only for a project that has companions on the field; another project's biome is taken in
  as before). A clearing moved off a new obstacle keeps its old saved home, so the search for a clear
  spot runs again at each later packing. Passing the packing a biome lookup in place of the
  cached map would remove this kind of staleness altogether; not done.
- **A Workshop search of only spaces counted as a search** that finds everything: every block of
  every section but the projects was shown at once. Fixed (2026-11-14): spaces alone are no
  search, as on the other pages. Still as it was: the projects block is shown in its section
  only; no search finds it, where every other block can be found.
- **`chat-width-wide` cannot pass on this Mac.** It asks for a window 1800 points wide and the
  built-in display is 1728; it fails on builds from before this work too.
- **An idle Hub draws at 60 frames a second with the settings as shipped.** `HubView::animating`
  was a fifteen-line condition; it is now `MOTION`, a list of what moves by name, asked in order
  until one does, and printed by the self-test as `moving=`. It shows that weather, the drifting background and the Hearth in view
  each keep the Hub drawing with nobody on the field. Nothing was changed about that; it is
  written up in `docs/PERFORMANCE.md`.
- **Two quirks of the cast and its plans** (not changed). A companion still in the layout whose
  session is gone gets a new walker at every preparation, so it snaps back to its starting
  spot until the layout catches up. And an island's plan is judged outdated by one rule (two or
  more off, exact at rest, clearings matched by position only) while what is made from the plan
  is kept by another (`plan_signature`: steps of two, and the worktrees' paths), so a plan can be
  remade while its signature stays the same, or stay while a worktree in the same place is
  swapped for another.
- **A status that names no session is read two ways** (not changed). For news and for marking
  a turn seen, a status file with an empty `spawn` counts as the current session's; for the
  state shown of an opencode companion it does not. Such a companion can show news with no state,
  and never shows as working. The three readers now sit together in `hub/reports.rs`, where one
  rule could serve all of them.
- **The once-a-second reads run on the main thread** (not changed): one status file per
  companion, `seen.json`, one approval file per companion. A slow or locked state directory
  stalls frames. The board read already runs in the background; these could too.
- **A read that never answers blocks every later one** (not changed). Nothing but its answer
  clears "running", so a hung `companion-observe` or a board file locked for good stops updates
  until restart. Whether the helper has a timeout of its own was not checked.
- **`scripts/smoke-hearth.py` needs Python 3.12 or later** (it nests quotes in f-strings). The
  system `python3` on this Mac is 3.9; `/opt/homebrew/bin/python3` works.
