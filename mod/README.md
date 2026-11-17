# `mod/companion`: two things in one folder

This folder began as a mod for the Herdr desktop app and is still laid out as one. It now holds
two unrelated things, and it matters which one a file belongs to.

## Assets the app draws

Waifu ADE reads these straight from the checkout (and `scripts/bundle-app.sh` copies them into
the app bundle). They are current and in use.

| Folder | What | Read by |
|---|---|---|
| `portraits/` | Each character's faces, by state, in two sizes | `app/crates/companions/src/ui.rs`; the README |
| `walks/` | Each character's walking frames, four directions | the field, the Waifudex stage |
| `icons/` | Menu, quest, heart and mail icons | tabs, windows, quest views, vitals |
| `fonts/` | The pixel fonts | `app/crates/companions/src/startup.rs` |
| `biomes/`, `ecology/`, `ecosystem/`, `flora_readability/` | Island scenery by biome | the paths in `app/assets/*.json` are relative to this folder |

## The legacy Herdr mod

Everything else here is the mod's own code and metadata: the `.js` files, `mod.json`,
`settings.default.json`, `RECIPE.md` and `preview.png`. The Rust app does not run any of it.
Many Rust files name one of these in a comment ("a port of `box.js`"): that says where the
logic came from, not that the file is used.

It is not dead yet, because the `waifu` CLI still serves it:

- `waifu install` copies this whole folder into Herdr's mods folder (`src/commands.ts`).
- When a Herdr window is open, `waifu spawn` opens the mod's chat pane beside the terminal,
  and `src/views.ts` opens the mod's Hub tab.
- `test/mod.test.ts` and parts of `test/core.test.ts` drive the mod through `test/fake/`,
  and `scripts/ci-herdr-check.sh` checks it against a pinned Herdr release.

Some of the `.js` files are generated, and the app's data depends on them:

| File | Written by | What the app takes from it |
|---|---|---|
| `sprites.js` | `scripts/build-sprites.ts` (`npm run sprites`) from `art/` | `scripts/build-chat-goldens.ts` writes `app/assets/roster.json` from it |
| `walk-bounds.js` | `scripts/build-walks.ts` (`npm run walks`) | `scripts/build-hub-goldens.ts` writes `app/assets/walk-bounds.json` from it |
| `rich.js`, `file-refs.js` | `scripts/build-rich.ts` from `src/rich.ts`, `src/file-refs.ts` | nothing: the app has its own port in `companion-chat` |
| `biome-assets.js` | `scripts/import-biomes.ts` | nothing at run time |

**The goldens come from this JavaScript.** `scripts/build-hub-goldens.ts` and
`scripts/build-chat-goldens.ts` load the mod's modules (`islands.js`, `ground.js`, `box.js` and
others) and record what they compute into `app/fixtures/`; the Rust tests in
`crates/*/tests/goldens.rs` check the Rust code against those records. The app no longer has
to match the mod, so the goldens are regression fixtures; but as long as these scripts are
the only way to regenerate them, the JavaScript is their source.

## Removing the mod

Deleting the JavaScript is not only a deletion. It also means:

- `waifu install` no longer installs a mod into Herdr, and `waifu spawn` and `src/views.ts`
  no longer open the mod's panes and tabs.
- `roster.json` and `walk-bounds.json` are written by their generators directly, not by way
  of a `.js` file.
- The goldens are either frozen as they are, or regenerated from the Rust code itself.
- The mod's tests (`test/mod.test.ts`, the fake Herdr's UI) and the Herdr check in CI go with it.

The assets above stay, and could then move under `app/assets/`.
