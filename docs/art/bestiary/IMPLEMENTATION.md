# Bestiary implementation

Approved layout: concepts/bestiary-v1.png. The delivered preview uses the actual fourteen biome rosters, not the concept's placeholder Tundra/Coast labels or invented creature illustrations. All progress in the preview is fabricated. This is an asset and implementation handover, not an app patch.

## Catalog and identity
420 entries, 30 per biome, normal/hit static images only. catalog.json contains namespaced IDs, stable entry numbers, source IDs, difficulty tiers and both state anchors. Bind those to the live application's existing creature IDs; never migrate kill counts by display name or array index. Number is a display label, not database identity. Do not renumber on sorting/filtering.

The latest complete 30-entry manifest per biome was copied. Crystal Cavern revision 2 contains 22 different identities, so this package uses its complete original 30-entry roster. Do not silently mix those identities or map old kills to new creatures. references/provenance.json records every source; an application roster replacement needs an explicit ID migration outside this UI handover.

## Layout
Desktop >=1100 logical pixels: 205px biome rail, flexible collection (minimum 360px), 360px detail pane; 18px gutters. Three compact specimen columns by default; at narrower widths use two. At <=850px stack biome navigation, grid, detail; in production the detail may replace the list with a Back action preserving filters and scroll. Minimum touch target 44px. Detail can scroll independently when content exceeds viewport. Keep the header and filters visible. Virtualize long aggregate lists if an All-biomes view is added; default is just 30 entries.

Rail: all 14 biomes with discovered/30, always count the full biome regardless of active difficulty/search. Global header counts distinct discovered IDs/420, not total kills. Biome names are readable text; thumbnail is decorative. Scroll the rail without changing collection scroll. Current biome and current creature have persistent ivory outlines, separate from transient hover light.

Cards: 160–210px wide; 4:3 stage, name (wrap to two lines), then difficulty skulls and total kills. Use existing stone card_shell as nine-slice, not as a stretched whole PNG. UI slice metadata is in ui_assets.json. The difficulty tier is supplied by the roster as art classification; confirm its mapping to live gameplay skull difficulty rather than deriving combat behavior from it.

Hover: warm ivory rim at low opacity, 120ms transition; keyboard focus has a distinct 2px outline. No sprite motion on hover. Selected card retains its rim. New marker appears only after a newly observed first kill and clears when the user deliberately opens the entry. Auto-selecting the first tile should not mark it seen. Persist seen/discovery separately from kill totals. A new player sees silhouettes, not empty slots. Do not animate every card.

## Discovery and filtering
Discovered iff authoritative lifetime kill total > 0. Unknown cards and detail show ???, normal-state silhouette, entry number, biome, difficulty and instruction to defeat it. No colored sprites, name alt text, name tooltip or hit preview. The local preview's CSS silhouette is visual only; production should also avoid exposing hidden names through accessibility/search. This is game discovery, not a security boundary for locally shipped art.

Search only revealed names. Unknown names must not become searchable before discovery. Difficulty and undiscovered toggles combine with biome and search. Show a clear no-results message, keep filters accessible, and clear detail if selection is filtered out. Previous/next follows the currently filtered ordered list and disables at boundaries. No wrap. Escape/Back in a dedicated detail view restores focus to the originating card.

## Stages and sprite registration
14 reusable opaque stage backdrops at 192×144, 384×288, 768×576; use them under every creature of the matching biome. Floor anchor is (192,237) in 384×288 stage coordinates. Shared framing leaves room for antlers/wings. Large stage is a higher-resolution export of the generated source, not new detail. stage atlas source and crop rectangles are included. Never bake creature images into stage assets.

catalog states provide trimmed PNG size and ground anchor for each state. Compute common left/top/right/bottom extents across BOTH states. Clamp the bottom extent to at least zero: airborne creatures can have their ground anchor below the image. Do not force such anchors inside their cropped sprite. Fit scale = min(134/max(left,right), 195/(top+bottom), 207/top, 45/max(bottom,1)). Render each state at stageFloor − stateAnchor×scale. Use the same scale for normal and hit; preserve aspect ratio. Do not center independently by image rectangle (causes jumps). Nearest-neighbor for sprites, no continuously animated scaling. Preview stage() implements this. Extremely tall sprites may leave more floor visible; do not crop their antlers to fill the frame.

Preview hit is deliberate, only revealed entries: swap to hit for the manifest duration then return to normal. Cancel the timer when changing selection or leaving the view. No kill event, sound, blood, screen shake or continuous idle cycle is implied. Reduced motion uses a shorter static swap, with no additional movement/flash. Sprite assets already encode the hit pose. Actual combat remains separate.

## Detail and records
Show name, biome/entry number, skull tier, enlarged normal sprite, Preview hit, lifetime kills, first defeated date, first slain by, and slayers ordered by kills descending then stable actor ID. Preserve actor identity via stable ID, allow current display name/avatar, and retain a historical label for deleted actors. Unknown actor credit is Unattributed. Unknown historical dates say Not recorded; never use Unix epoch, migration date, earliest newly tracked kill or current date as a substitute for first-ever kill. See KILL_TRACKING.md.

Production has loading, retryable error and no-selection states without converting missing data to zero. Refresh progress only after authoritative writes succeed; keep previous snapshot on load failure. Localize dates to user's timezone, store UTC instants. Long names wrap; counts may abbreviate only with exact tooltip/accessibility text. Include a text label for skull count. Do not rely solely on color.

## Deliverables and integration order
1. Map catalog IDs to live roster and preserve legacy totals.
2. Add the event ledger/aggregate transaction and migration rules.
3. Build rail/cards/detail using existing stone assets and stage exports.
4. Integrate normal/hit anchors and discovery gating.
5. Add read-state and keyboard/scroll restoration.
6. Run acceptance cases before release.

Preview runs directly from previews/index.html with no network/build. It implements the complete catalog, filters, detail, hit swap, legacy fallbacks and a deliberately labeled demo kill. That button must not ship in production. The pure model is a small reference, not a concurrent database implementation.
