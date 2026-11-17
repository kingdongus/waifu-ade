# `mod/companion`: the app's assets

This folder was a mod for the Herdr desktop app. The mod's code is gone; what remains are the
assets Waifu ADE draws, read straight from the checkout (`scripts/bundle-app.sh` copies them
into the app bundle). The folder keeps its name because paths to it are in the app, the
generators and saved data.

| Folder | What | Read by |
|---|---|---|
| `portraits/` | Each character's faces, by state, in two sizes | `app/crates/companions/src/ui.rs`; the README |
| `walks/` | Each character's walking frames, four directions | the field, the Waifudex stage |
| `icons/` | Menu, quest, heart and mail icons | tabs, windows, quest views, vitals |
| `fonts/` | The pixel fonts | `app/crates/companions/src/startup.rs` |
| `biomes/`, `ecology/`, `ecosystem/`, `flora_readability/` | Island scenery by biome | the paths in `app/assets/*.json` are relative to this folder |

`portraits/` and `walks/` are generated (`npm run sprites`, `npm run walks`, from `art/`), along
with `app/assets/roster.json` and `app/assets/walk-bounds.json`. The scenery folders were
filled by the `scripts/import-*` scripts from artwork handoffs.

Many Rust files name a `.js` file in a comment ("a port of `box.js`"). Those files were the
mod's and no longer exist: the comment says where the logic came from.
