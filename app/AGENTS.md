# The Rust app

Read the root `AGENTS.md` first. This file covers the Cargo workspace under `app/`.

## Toolchain

- Rust 1.95 or newer (`rustup`); formatting is `rustfmt.toml` here (140 columns).
- **Zig 0.17**, for the terminal emulator (`libghostty-vt`). The build script finds it through
  `$ZIG` or as `zig` on `PATH`. Without it every `cargo` command fails in `ghostty-vt-sys`
  with an error that does not mention Zig: check this first when a build fails for no reason.
- Xcode Command Line Tools. Full Xcode only for `scripts/bundle-app.sh`.

```sh
export ZIG=/path/to/zig        # if zig is not on PATH
cargo build --release -p companions                      # the app: target/release/waifu-ade
cargo build --release -p companions --features selftest  # the same, able to drive itself and take screenshots
cargo test --release --workspace
cargo clippy --release --workspace --all-targets -- -D warnings   # also with --features selftest
cargo fmt --all
```

Build and test in release: debug builds of the drawing code are too slow to judge anything by.

**`target/` is kept bounded, not shared.** Cargo never removes old output, so a long-lived
checkout grows by a release build (~2.5 GB) with every toolchain, feature or dependency change;
the main checkout once reached 50 GB. `scripts/prune-target.sh [limit-gb]` runs `cargo clean`
when `app/target` is over 15 GB, and `scripts/bundle-app.sh` calls it before building. It skips
(and says to quit first) while Waifu ADE runs from `app/target`: the app loads assets lazily from
`target/bundle`, and removing them under it draws blank art. Debug builds use
`debug = "line-tables-only"` to stay small. Worktrees keep their own `target/` (it goes with the
worktree): one shared target dir would make parallel waifus queue on Cargo's lock.

## Crates

| Crate | What it holds | Depends on GPUI |
|---|---|---|
| `companions` | The app: windows, views, input, drawing. Binary `waifu-ade` | yes |
| `companion-hub` | The Hub's models: layout, islands, terrain, weather, combat, lighting, the Hearth. Pure functions of state and time | no |
| `companion-chat` | The chat's logic: prompt display, rich-text layout, portraits' states, text effects | no |
| `companion-state` | Typed reading (and the few writes) of the state directory and settings: the contract with `src/` | no |
| `hc-client` | The client for herdr-core (`hc`), which runs the terminals | no |

**Put logic in the pure crates and test it there.** A view in `companions` should ask a model
what to draw and draw it. The models take time as an argument and keep no clocks, so their
tests run in microseconds; the beam over the Beacon (`companion-hub/src/hearth/skybeam.rs`) is
a small example of the pattern, with its drawing in `companions/src/hub/settlement/sanctuary.rs`.

## The `companions` crate

| File | What it is |
|---|---|
| `main.rs` | `Main`: the window's state, its construction and refreshes, and `fn main` |
| `startup.rs`, `windows.rs`, `popups.rs`, `main_render.rs` | The rest of `Main`: command-line flags, theme and fonts; the floating windows; small anchored menus; the window as drawn |
| `tabs.rs`, `chrome.rs`, `toolbar.rs`, `menu_dock.rs`, `floating.rs`, `palette.rs` | The tab bar, the bottom bar and its motion, a floating window's frame, the command palette |
| `hub.rs`, `hub/` | `HubView`: the world. `hub.rs` has its state, construction and tick; `hub/` has one file per layer or concern (see below) |
| `chat.rs`, `chat/` | `ChatView`: one waifu's chat. `chat/` has `rows`, `composer`, `selection`, `ask`, `frame`, `scroll`, `session`, `presentation`, `effects` |
| `menus.rs`, `menus/` | `MenuView`: the pages' shared state, rail and frame; `menus/` has one file per page (`board`, `dispatch`, `library`, `workshop`) and `actions` (what `Main` does when a page asks) |
| `panels.rs`, `panels/` | What `Main` does for the bottom bar's panels: `panels/` has `quests`, `party`, `projects`, `worktree` |
| `awake.rs` | Keeping the Mac awake in Ubermode |
| `journal.rs`, `hall.rs`, `waifudex.rs`, `bestiary.rs`, `archive.rs`, `inventory*.rs`, `memories.rs`, `inn.rs` | One panel each |
| `terminal.rs` | A session's terminal |
| `rpg.rs`, `ui.rs`, `party_cards.rs`, `card_effects.rs`, `vitals.rs` | Shared drawing: the RPG chrome, frames, cards, HP and MP |
| `core.rs`, `helpers.rs`, `inbox.rs`, `poll.rs`, `quest_watch.rs`, `view_session.rs` | Reading from herdr-core and the state directory; the write path through helpers |
| `selftest.rs`, `probe.rs` | The self-test: command-line flags that drive the window, and named elements a check can click |

In `hub/`: `render` (the frame and its input), `field` (the islands, clearings and waifus as
drawn), `pills` (project titles and worktree pills), `camera`, `diagnostics` (the self-test's
report), `navigation` (where a waifu may walk), `reports` (what the state directory says about
the waifus), `clock` (when the world steps), `shape` and `placement` (layout), `scenery`,
`landscape`, `satellite` (islands and their terrain), `sprites`, `gestures`, `following`
(waifus and the pointer), `weather`, `sky`, `atmosphere`, `lighting`, `idle_illumination`
(the air and the light), `combat`, `resonance`, `resonance_flow`, `lifecycle`, `ambient`, `uber`
(effects), `settlement` and `settlement/` (the Hearth), `pixels` and `retained` (how things are
drawn cheaply), `debug_islands`.

## Drawing costs

GPUI charges per element and per primitive, every frame. What keeps the Hub at a few
milliseconds a frame:

- **Retain what does not change.** A view that looks the same is not built again
  (`hub/retained.rs`, `chrome.rs`, `view.cached(...)`). Before adding a `notify`, ask what it
  redraws; anything that notifies `Main` at frame rate redraws the whole window.
- **Paint many small things in one `canvas`**, not as elements (`hub/sprites.rs`).
- **Decide in the frame's preparation, paint in its drawing**: a `canvas` closure gets values,
  not `&self`.
- **Nothing per frame that reads a file, decodes an image or formats a path.**
- The world steps at 60 Hz at most (`hub/clock.rs`), and not at all when nothing moves: add a
  reason to `MOTION` in `hub.rs` only for something that really animates, and respect
  `settings.reduced_motion`.

`docs/PERFORMANCE.md` has the measurements and how they were taken.

## Tests

- **Unit tests** sit beside the code (`mod tests`). Most of the app's logic is covered in the
  three pure crates.
- **Goldens** (`crates/*/tests/goldens.rs`, data in `fixtures/hub` and `fixtures/chat`) pin
  layout and text output. They were recorded from the JavaScript the Rust code was ported
  from, which is gone: they are regression fixtures now, with no generator. A golden that
  fails is either a bug or an intended change; for the latter, change the expected values in
  the fixture in the same commit and say why. `fixtures/state` and `fixtures/expected` are
  still generated, by `scripts/build-state-fixtures.ts` from the CLI's own store.
- **`hc-client/tests/live.rs`** needs a running herdr-core and is ignored by default.

## Checking what is drawn

`waifu-ade --selftest` drives the window from flags (`--panel`, `--steps "3.1 click NAME"`,
`--shot FILE`, `--exit-after SECONDS`; `--help` lists them) and prints one line of state per
view on exit. `scripts/smoke-hearth.py` wraps this in named cases against a fake herdr-core,
with no real sessions, settings or helpers involved:

```sh
cargo build --release -p companions --features selftest
python3 scripts/smoke-hearth.py chat-relayed usability-biomes --output /tmp/shots
python3 scripts/smoke-hearth.py --list hearth                                     # cases by name
```

`python3` must be 3.12 or newer here (`python3 --version`). macOS's own `/usr/bin/python3` is 3.9
and stops with a `SyntaxError` that does not mention the version; Homebrew's is new enough.

- It opens real windows that take the keyboard focus for a few seconds each: run the cases a
  change touches, not the whole suite, and never while the screen is locked (screenshots and
  timings are wrong then).
- A case passes on what the app prints (`*_expect`), then on its screenshot existing. **Look at
  the screenshot**: a passing case says the state is right, not that it looks right.
- After a change to a panel's layout, run `scroll-audit` (`--list scroll-audit`): every panel opens in a small
  window, once as it opens and once after a wheel turn. Put each pair side by side; a pair that looks the same
  over content that does not fit means that panel no longer scrolls.
- Click things by name (`probe::mark` in the view, `click NAME` in `--steps`), not by pixel:
  coordinates break with the next layout change.
- `scripts/bench-rust-ui.py` measures frame times with the `hub-profile` feature
  (`WAIFU_SKIP=part` leaves a layer out). Compare alternating runs of two builds; a single run
  says little.

## Conventions

- Comments say what a thing is for or why it is so, in plain words; no history ("used to",
  "now") and no references to tickets or reviews.
- One vocabulary: see "Words" in the root `AGENTS.md`. Text the user reads says "waifu".
- No `unwrap` on anything read from disk or from a session.
- A new setting gets a default that keeps existing behavior, a round-trip test in
  `companion-state/src/settings.rs`, and, if `src/` reads it, the same normalisation there.
