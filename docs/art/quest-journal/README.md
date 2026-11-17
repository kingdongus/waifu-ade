# Hearth RPG UI P0 — Asset Pack V1

Import-ready pixel-art styling primitives and a visual prototype for Quest Journal V2. The files are **separate assets**, not a flattened interface that must be used as a background.

- `sprites/nine_slice/`: 48×48 nine-slice skins. Border slice = 16px, unfilled transparent center.
- `sprites/nine_slice/pieces/`: exact nine 16×16 tiles for every skin.
- `sprites/surfaces/`: repeatable 32×32 near-dark textures, intended beneath nine-slice skins.
- `sprites/tabs/`: 48×32 tab skins, repeat the middle 16px horizontal cell.
- `sprites/icons/`: 16×16 status and utility symbols.
- `sprites/decor/`: small 16×16 and 32×32 RPG ornaments and separators.
- `reference_icons/`: copies of the existing 32×32 journal/party/manual/settings icons for visual continuity.
- `previews/`: 1440px UI mockup and component library guide; previews are NOT runtime assets.
- `design_tokens.json`: palette and presentation tokens.
- `asset_manifest.json`: exact file dimensions and compositing data.
- `DEV_HANDOFF.md`: developer integration brief and acceptance criteria.

All `sprites/**/*.png` and `reference_icons/**/*.png` have width and height divisible by 16. The flat 48×48 masters never need to be stretched directly; use their 16px nine-slice borders.
