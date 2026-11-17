# P0 Art Integration — Hearth RPG UI System + Quest Journal V2

## One-sentence brief
Replace the current large, mostly empty administrative windows with **themed, compact and responsive RPG panels**, using reusable pixel-art skins while retaining native, selectable, accessible text and controls.

## What to implement first

1. **Reusable UI skin primitives**: nine-slice windows and card borders, repeating surface materials, tab/button states, 16px status icons. Make a single `RpgWindow`, `RpgPanel`, `RpgCard`, `RpgButton`, and `RpgTabs` visual layer; keep behavior in existing UI components.
2. **Quest Journal V2**: one status summary, tabs for Active / Completed / Failed, search and sorting, workspace filtering, and a responsive grid/list of task cards. No redundant empty accordion sections.
3. **Shared tokens + accessibility**: import `design_tokens.json`; preserve live DOM text, semantic controls, focus management, keyboard, scrolling, and sufficient contrast.
4. **Optional UI/world link**: selecting a quest can provide a "Locate workspace" action; clicking it focuses its island without interrupting work. Keep this P1 if scope is tight.

### Design hierarchy

- The world is still the primary visual scene; menus are distinct "rooms" (Archive, Tavern, Hall of Legends).
- Pixel art belongs to frame chrome, ornament, small icons and surfaces; **do not pixelate quest descriptions, code, search inputs or long-form content**.
- Use existing original `quest_journal_32` icon (included as a reference copy), not a newly invented icon.
- Gold is for structure and selection; cyan/teal indicates completed, blue open, amber working, pink/red failed. Don't make every card a gold-outline selection.

## Nine-slice implementation

Master skins are **48×48 RGBA**, divided into nine **16×16** cells. `sprites/nine_slice/pieces/<skin>/` contains the exact nine cells if the renderer prefers explicit pixel tiles. The central cell of each skin is intentionally **transparent**; the surface is separately tiled behind the border, rather than stretched to fill content.

Use these skins:

| Component | Idle | Hover/focus | Selected/pressed |
|---|---|---|---|
| Window | `window_gold_48.png` | `window_focused_48.png` | same as focus |
| Quest card | `quest_card_idle_48.png` | `quest_card_hover_48.png` | `quest_card_selected_48.png` |
| Inset/search | `inset_panel_48.png` | focused window accent | — |
| Button | `button_idle_48.png` | `button_hover_48.png` | `button_pressed_48.png` |
| Disabled button | `button_disabled_48.png` | — | — |
| Tooltip | `tooltip_gold_48.png` | — | — |

Recommended HTML/CSS approach (for the border; use a separate repeating surface for fill):

```css
.rpg-window {
  box-sizing: border-box;
  border: 16px solid transparent;
  border-image-source: url('/assets/ui/sprites/nine_slice/window_gold_48.png');
  border-image-slice: 16;
  border-image-width: 16px;
  border-image-repeat: repeat;
  background-color: #11171B;
  background-image: url('/assets/ui/sprites/surfaces/window_ink_32.png');
  background-repeat: repeat;
  image-rendering: pixelated;
}

.rpg-quest-card {
  border: 16px solid transparent;
  border-image-source: url('/assets/ui/sprites/nine_slice/quest_card_idle_48.png');
  border-image-slice: 16;
  border-image-width: 16px;
  border-image-repeat: repeat;
  background: #22212D url('/assets/ui/sprites/surfaces/card_twilight_32.png') repeat;
  image-rendering: pixelated;
}
.rpg-quest-card:hover { border-image-source: url('/assets/ui/sprites/nine_slice/quest_card_hover_48.png'); }
.rpg-quest-card[aria-selected='true'] { border-image-source: url('/assets/ui/sprites/nine_slice/quest_card_selected_48.png'); }
.rpg-quest-card:focus-visible { outline: 2px solid #F2D28A; outline-offset: 3px; }
```

Never scale the **whole** 48×48 source image to the window dimensions. That creates blurry corners and distorted filigree. Tabs are **48×32** with 16px left/right caps and a 16px repeatable middle section. Fonts are **not** included or baked into sprites.

## Quest Journal V2 functional contract

**Header:** existing journal icon, title, close/minimize; total completed can be shown, but counts must be driven from the app data.

**Statuses:** retain all domain states (`open`, `starting`, `working`, `failed`, `completed`). Surface them as one compact stat strip. Main tabs may group `open + starting + working` into **Active**, with detailed status preserved on each card. Failed and Completed have their own tabs.

**Default selection:** choose Active if anything is active; otherwise Completed if any exist; otherwise the first relevant empty state. Do not show five empty collapsible containers when all work is complete.

**Filtering:** project/workspace selector; search against task title and description; sort by last updated, created, impact, or completion time where data exists. Reflect filters in URL or app state if that is already the surrounding convention.

**Cards:** title, readable concise preview, status, workspace, impact, effort, posted-by and assigned-to. Never assume fields are present; show proper "Unknown" only where it is meaningful rather than filling space with placeholder marks. Open the full quest details through the existing action, not a newly invented route.

**Density:** Two columns on wide desktop when cards stay comfortably readable; one column on narrower layouts. The workspace sidebar becomes a drawer/filter select when space is constrained. Keep the panel header fixed and only the content list scrollable.

**Empty state:** One compact explanation per active filter, optionally a relevant action; no redundant "No open quests" plus "No quests" repeated for every zero-count group.

**Important:** The completed example tasks in `Quest_Journal_V2_Concept_1440x900.png` are an **illustrative, screenshot-based mockup**, not a live data source. Bind all values to real application state.

## Interaction / accessibility checks

- At least **44×44 CSS pixels** for clickable controls; ensure hit targets are larger than 16px icons.
- `button` controls remain `<button>`; tab controls use appropriate tablist roles and keyboard arrows; filters/search use labels.
- Move focus into a newly opened window, trap it as appropriate for a modal, restore focus to the launcher on close.
- Allow Escape to close according to existing application patterns.
- Do not trap pointer scroll unintentionally behind the overlay; ensure the quest list scrolls.
- Contrast should remain legible over repeated tile surfaces; avoid using colour as the sole status indicator.
- Respond to reduced motion and support keyboard navigation.
- Maintain a stable layout on hover/selection (no border width changes or card jitter).

## Acceptance criteria

- [ ] Same nine-slice components render correctly at 360px, 768px, 1440px and zoom changes without stretched corners.
- [ ] All sprite borders remain crisp with nearest-neighbor and correct 16px corner slicing.
- [ ] Journal no longer wastes a large region on repeated zero-count status accordions.
- [ ] Filter, search, sort, card-open, minimize, close and keyboard behavior work using existing application state/actions.
- [ ] Cards show accurate task data; empty/missing properties are handled gracefully.
- [ ] Project-grouped content is navigable and does not create horizontal overflow.
- [ ] Text is sharp/selectable and accepts long technical descriptions and code blocks.
- [ ] Screen reader semantics and visible focus states remain intact.
- [ ] Existing Hearth building and toolbar both open the same journal component.
- [ ] World scene behind menu remains visually present but does not interfere with reading.

## Scope boundary

This pack **does not** contain a functioning application, data integration, a complete screen implemented in HTML, or the other menu redesigns. It is the reusable art foundation and visual spec for the first P0 screen. After Journal V2 is validated, apply the same tokens and primitives to Party, Leaderboard, and the other menus.
