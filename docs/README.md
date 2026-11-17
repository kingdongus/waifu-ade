# Documentation

What each file here is, and whether to trust it as a description of the app today. Start with
the root `README.md` for what the product is and `AGENTS.md` for how to work on the code.

## Current reference

Kept up to date with the code. If one of these disagrees with the app, that is a bug in the document.

| File | What it covers |
|---|---|
| [RUST-MANUAL.md](RUST-MANUAL.md) | The user's field guide to the app. It is compiled into the app as the Library, so its headings are chapters |
| [GUIDE.md](GUIDE.md) | The `waifu` CLI: every command, the state it keeps, worktrees, hooks, uninstalling |
| [INSTALL.md](INSTALL.md) | Prerequisites, building and starting the app, updating |
| [RELEASE.md](RELEASE.md) | Tested versions and known limitations |
| [PERFORMANCE.md](PERFORMANCE.md) | What a frame costs, how it is measured, and every measurement taken so far |
| [SECURITY-REVIEW.md](SECURITY-REVIEW.md) | What the app and CLI can do on the user's behalf, and the open findings |
| [UX-CONSISTENCY-REVIEW.md](UX-CONSISTENCY-REVIEW.md) | The glossary of interface words, and the review that set it |

## How a part of the app works

One file for each part, written when the part was built and updated when it changed. They
describe rules and limits (what counts, what is capped, what reduced motion does), and are the
place to look before changing that part.

| Part | File |
|---|---|
| The Hearth, the Beacon, the sky beam | [RUST-HEARTH-V2.md](RUST-HEARTH-V2.md), [HEARTH_TOOLBAR.md](HEARTH_TOOLBAR.md) |
| Islands and their terrain | [RUST-SATELLITE-TERRAIN.md](RUST-SATELLITE-TERRAIN.md), [RUST-SWAMP-TERRAIN.md](RUST-SWAMP-TERRAIN.md), [RUST-BIOME-IDENTITIES.md](RUST-BIOME-IDENTITIES.md), [ISLAND_LIFECYCLE.md](ISLAND_LIFECYCLE.md) |
| Plants and creatures on the islands | [ECOLOGICAL_GROWTH.md](ECOLOGICAL_GROWTH.md), [ECOSYSTEM_ART_OVERHAUL.md](ECOSYSTEM_ART_OVERHAUL.md), [FLORA_READABILITY.md](FLORA_READABILITY.md), [AMBIENT_LIFE.md](AMBIENT_LIFE.md) |
| Weather, sky, depth | [WEATHER.md](WEATHER.md), [RUST-EXCEPTIONAL-SKIES.md](RUST-EXCEPTIONAL-SKIES.md), [WORLD_DEPTH_ATMOSPHERE.md](WORLD_DEPTH_ATMOSPHERE.md) |
| Lighting | [RUST-LIGHTING.md](RUST-LIGHTING.md), [IDLE_ILLUMINATION.md](IDLE_ILLUMINATION.md), [DYNAMIC_LIGHTING_RESTORATION.md](DYNAMIC_LIGHTING_RESTORATION.md) |
| Combat and the Bestiary | [COMBAT.md](COMBAT.md), [BESTIARY.md](BESTIARY.md), [ENEMY_ROSTER_REVISION_2.md](ENEMY_ROSTER_REVISION_2.md) |
| Ubermode | [UBER_MODE.md](UBER_MODE.md) |
| Party cards, the Hall of Legends | [PARTY_CARDS.md](PARTY_CARDS.md), [HALL_OF_LEGENDS.md](HALL_OF_LEGENDS.md) |
| Key Items, memories | [KEY_ITEMS_ARTIFACTS.md](KEY_ITEMS_ARTIFACTS.md), [CHARACTER_MEMORIES.md](CHARACTER_MEMORIES.md) |

Many of these name a "handoff": a package of artwork with its own manifest, imported by a
script in `scripts/import-*`. The document records how that package was fitted in.

## Records of a moment

True when written, not maintained since. Read them for why something is as it is, not for
what the code does now.

| File | Written | What it is |
|---|---|---|
| [RUST-ARCHITECTURE.md](RUST-ARCHITECTURE.md) | 2026-11-14 | A review of the app's structure with six suggestions; progress is recorded under each. Its line counts are of that day |
| [PERFORMANCE-SUGGESTIONS.md](PERFORMANCE-SUGGESTIONS.md) | 2026-11-16 | Unmeasured suspicions about what the newer features cost; its status note says which were settled |
| [PUBLICATION-AUDIT.md](PUBLICATION-AUDIT.md) | 2026-11-08 | What was checked before the first private snapshot |
| [FEATURE_QUEUE.md](FEATURE_QUEUE.md) | | The queue of requested features: nothing pending, and what was completed from it |
| [`../app/PROGRESS.md`](../app/PROGRESS.md) | through November 2026 | The log of building the Rust app, newest first |

## Folders

- `art/` holds the handoff packages as delivered, one folder for each (weather, pillars,
  flora-readability, memories and so on), with `art/ASSET_RETENTION.md` on what is kept and
  why. They are sources: the app reads what the import scripts made of them, not these.
- `media/readme/` holds the README's screenshots. The other folders of `media/` and its
  `*.json` files are the captures and measurements that the documents above cite.
