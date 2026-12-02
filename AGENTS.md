# Working in this repository

Waifu ADE is a native macOS app (Rust, GPUI) that shows Claude Code, Codex and OpenCode
sessions as a party of characters on islands. A TypeScript CLI (`waifu`) starts the sessions,
installs their hooks and writes the state the app reads. `README.md` says what the product is;
this file says how to work on it. `app/AGENTS.md` has the Rust side in detail.

## Layout

| Path | What it is |
|---|---|
| `app/` | The app: a Cargo workspace of five crates and vendored GPUI. Binary: `waifu-ade` |
| `app/assets/` | Everything the app draws and the data it ships with: portraits, walking frames, fonts, icons, island scenery by biome, effects, and the JSON catalogues that place them. `portraits/`, `walks/`, `roster.json` and `walk-bounds.json` are generated (`npm run sprites`, `npm run walks`); so are the action icons in `ui/sprites/icons/action_*` (`node scripts/build-action-icons.ts`) and the Machine's icon (`node scripts/build-machine-icon.ts`) |
| `src/` | The `waifu` CLI and the helpers the app calls (TypeScript, run by Node directly, no build step) |
| `test/` | Tests of `src/` (`node --test`); herdr-core is replaced by a fake runner inside the tests |
| `scripts/` | Asset builders and importers, and the native UI checks (`smoke-hearth.py`, `bench-rust-ui.py`) |
| `docs/` | Reference and design notes; `docs/README.md` says which are current |
| `art/`, `native/` | Source art and its builders; a Swift clipboard helper |

The app never writes agent state itself. It reads the state directory (`companion-state`) and
asks for changes through helper scripts that `waifu install` writes to `~/.config/waifu/helpers`;
each helper runs `src/cli.ts` from the checkout it was installed from.

## Words

The interface calls a character a **waifu**. Code, file names, labels and state on disk say
**companion** for the same thing, and that is not to be renamed: `companion.character`,
`companion.spawn` and the state folders are read by running sessions. Other fixed terms:
**Hub** (the world view), **Hearth** (the island in the middle), **Beacon** (its monument),
**island** (a project), **clearing** (a Git worktree), **Key Items** (shared notes every session
reads), **Ubermode**, **quest**, **signal** (something that needs the user), **harness** (Claude
Code, Codex or OpenCode). `docs/UX-CONSISTENCY-REVIEW.md` has the full glossary.

## Commands

```sh
# TypeScript: needs Node 24+ and `npm ci` once
npm run typecheck
npm run format                # Prettier over src/, test/, scripts/ and art/; `npm run check` fails on unformatted code
npm test                      # all of test/*.test.ts, about a minute
node --test --disable-warning=ExperimentalWarning test/worktrees.test.ts   # one file

# Rust: see app/AGENTS.md for the toolchain (Zig is required)
cd app
cargo build --release -p companions
cargo test --release --workspace
cargo clippy --release --workspace --all-targets -- -D warnings
cargo fmt --all
```

A change is not done until the suite of the side it touches passes and Clippy is clean. A
change to anything drawn also needs a look at the result: see "Checking what is drawn" in
`app/AGENTS.md`.

## Rules

- **Nothing here touches the Herdr desktop app** or its folder (`~/.config/herdr-app`): the app
  and the CLI talk to herdr-core (`hc`) only. Their own state is in `~/.config/waifu` and
  `~/.local/state/waifu`.
- **Never edit a user's settings or state by hand** to make something work, and do not run
  `waifu install` or `./install.sh` to try something out: they write to the real folders. Tests
  set `WAIFU_HOME` and `COMPANION_STATE_DIR` to temporary folders.
- **Pre-release: no compatibility promises.** There are no outside users, so a format, a flag
  or a file may change without a migration. The machines that run this do hold live sessions
  and saved state, though: say in the commit what a change breaks for those (a setting that
  resets, a running session that must be restarted). Character ids stay as they are, because
  sessions and saved history are keyed by them.
- **Agents are real.** Nothing may answer a permission prompt, delete a worktree or change what
  every session reads (Key Items, instructions) without the user's decision.
  `SECURITY.md` lists what an agent can and cannot do, and the known limits.
- **Performance is a feature.** Panning, zooming and scrolling are measured
  (`docs/PERFORMANCE.md`). A change to the Hub's drawing is compared against the commit before.
- **Generated files follow their sources**: `npm run check:assets`.

## Where things are, by task

| To change | Start in |
|---|---|
| How a session is started, its worktree, its hooks | `src/commands.ts`, `src/worktrees.ts`, `src/adapters/` |
| What the app reads about sessions | `app/crates/companion-state/` (and the writer in `src/store.ts`, `src/tap.ts`) |
| The Hub's world, islands, weather, the Hearth | `app/crates/companions/src/hub/` (and `hub.rs` for its state); the pure models in `app/crates/companion-hub/` |
| A chat | `app/crates/companions/src/chat/` (and `chat.rs` for its state); text layout in `app/crates/companion-chat/` |
| A panel (Party, Quest Board, Workshop, Dispatch Hall, Waifudex, Bestiary) | `app/crates/companions/src/menus/`, `panels/`, and the file named after the panel |
| Settings | `app/crates/companion-state/src/settings.rs`; the Workshop in `menus.rs` |
| Quests | `src/quest-runner.ts`, `src/quest-board.ts`; `app/crates/companions/src/journal.rs` |
| Key Items and memories | `src/key-items.ts`, `src/memories.ts`; `app/crates/companion-state/src/key_items.rs`, `reviews.rs` |
| The cast | `src/roster/` (the source), `art/`, and what is generated from them: `app/assets/roster.json`, `app/assets/portraits/`, `app/assets/walks/` |
