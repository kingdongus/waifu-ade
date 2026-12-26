# Documentation

What each file here is, and whether to trust it as a description of the app today. Start with
the root `README.md` for what the product is and `AGENTS.md` for how to work on the code.

## Current reference

Kept up to date with the code. If one of these disagrees with the app, that is a bug in the document.

| File | What it covers |
|---|---|
| [RUST-MANUAL.md](RUST-MANUAL.md) | The user's field guide to the app. It is compiled into the app as the Library, so its headings are chapters |
| [GUIDE.md](GUIDE.md) | The `waifu` CLI: the main commands (`waifu help` lists all), the state it keeps, worktrees, hooks, uninstalling |
| [PACKS.md](PACKS.md) | Character packs: adding waifus of your own |
| [INSTALL.md](INSTALL.md) | Prerequisites, building and starting the app, updating |
| [RELEASE.md](RELEASE.md) | Tested versions and known limitations |
| [PERFORMANCE.md](PERFORMANCE.md) | What a frame costs, how it is measured, and every measurement taken so far |
| [UX-CONSISTENCY-REVIEW.md](UX-CONSISTENCY-REVIEW.md) | The glossary of interface words, and the review that set it |

## How a part of the app works

One file for each part, written when the part was built and updated when it changed. They
describe rules and limits (what counts, what is capped, what reduced motion does), and are the
place to look before changing that part.

| Part | File |
|---|---|
| Dispatch Hall on Telegram | [Telegram bridge decision and limits](adr/telegram-dispatch.md) |
| Dispatch Hall on Signal | [Dedicated account and linked device](adr/signal-dispatch.md) |
| Antigravity CLI | [adr/antigravity-cli.md](adr/antigravity-cli.md) |
| The Hearth, the Beacon, the sky beam | [RUST-HEARTH-V2.md](RUST-HEARTH-V2.md), [HEARTH_TOOLBAR.md](HEARTH_TOOLBAR.md) |
| Islands and their terrain | [adr/island-undersides-and-sky-visitors.md](adr/island-undersides-and-sky-visitors.md), [RUST-SATELLITE-TERRAIN.md](RUST-SATELLITE-TERRAIN.md), [RUST-SWAMP-TERRAIN.md](RUST-SWAMP-TERRAIN.md), [RUST-BIOME-IDENTITIES.md](RUST-BIOME-IDENTITIES.md), [ISLAND_LIFECYCLE.md](ISLAND_LIFECYCLE.md) |
| Plants and creatures on the islands | [ECOLOGICAL_GROWTH.md](ECOLOGICAL_GROWTH.md), [ECOSYSTEM_ART_OVERHAUL.md](ECOSYSTEM_ART_OVERHAUL.md), [FLORA_READABILITY.md](FLORA_READABILITY.md), [AMBIENT_LIFE.md](AMBIENT_LIFE.md) |
| Weather, sky, depth | [WEATHER.md](WEATHER.md), [RUST-EXCEPTIONAL-SKIES.md](RUST-EXCEPTIONAL-SKIES.md), [WORLD_DEPTH_ATMOSPHERE.md](WORLD_DEPTH_ATMOSPHERE.md) |
| Lighting | [RUST-LIGHTING.md](RUST-LIGHTING.md), [IDLE_ILLUMINATION.md](IDLE_ILLUMINATION.md), [DYNAMIC_LIGHTING_RESTORATION.md](DYNAMIC_LIGHTING_RESTORATION.md) |
| Combat and the Bestiary | [COMBAT.md](COMBAT.md), [BESTIARY.md](BESTIARY.md), [ENEMY_ROSTER_REVISION_2.md](ENEMY_ROSTER_REVISION_2.md) |
| Ubermode | [UBER_MODE.md](UBER_MODE.md) |
| Party cards, the Hall of Legends | [PARTY_CARDS.md](PARTY_CARDS.md), [HALL_OF_LEGENDS.md](HALL_OF_LEGENDS.md) |
| Key Items, memories | [KEY_ITEMS_ARTIFACTS.md](KEY_ITEMS_ARTIFACTS.md), [CHARACTER_MEMORIES.md](CHARACTER_MEMORIES.md) |


## Folders

- `media/readme/` holds the README's screenshots and the Beacon GIF, taken from the bundled cast
  with `python3 scripts/smoke-hearth.py readme --output DIR` (see the `readme-*` cases). The other folders of `media/` and its
  `*.json` files are the captures and measurements that the documents above cite.
