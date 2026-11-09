# Companion

A chat with one coding agent, RPG style: every message the agent writes is
its own dialogue box with the character's pixel portrait beside it, your
prompts are small lines on the right, and a field at the bottom sends to the
agent's terminal. It sits in a pane under the agent's terminal.

![Companion](preview.png)

## What you see

- The pane under the agent's terminal (folded to its header by default): a
  column on the theme's `canvas` colour, 6 px padding: the chat list
  (flexible), a permission question or the selected box's actions when there
  are any, then the input row.
- The chat is a column centred in the pane: about `max_columns` (90)
  average characters of text plus the big portrait box.
- Her rows: a text box and, 8 px to the right, a face. Both use a cut-corner
  pixel frame: 2 px `#3b3a5c` outer rule, 2 px `#e9e6f5` inner rule (her
  plate colour while selected), 2 px corner notches in the canvas colour.
  Text box fill `#141428`, 10×8 px padding, text `#f4f2ff`, stage directions
  `#a7a3c2` in `*asterisks*`. The first box of a turn carries her nameplate
  (her colour, white text). The newest box has the 192 px portrait, older
  ones a 96 px face; a row is as tall as its text or its face, plus 8 px.
- Your rows: right-aligned, `#262645`, text at 0.82× her size in
  `#e9e6f5` (`#a7a3c2` while only sent, not yet logged), preceded by a thin
  rule with the time.
- A permission question: a frame in her colour with her nameplate, "needs
  your OK to run:", the command in code colour, a dim detail line, and the
  buttons Allow (her colour), Always allow, Deny, Answer in terminal; her
  small blocked face beside it.
- Input row: a framed field (`#141428`, 2 px `#3b3a5c` border, the theme's
  `blocked` colour while the agent waits on you), placeholder "Talk to
  <Name>…" (grows to 6 lines), the whole width; beneath it, right-aligned,
  `⏎ send · ⌥↑↓ history · Esc stop` and "terminal ▴/▾"; a note above it when the agent
  waits in the terminal, the session has ended, or sending failed.

## How it behaves

- The log: `~/.local/state/herdr-companion/messages/<terminal>.jsonl`
  (`/` in an address becomes `__`), one JSON item per line:
  `{v: 2, kind: "you" | "say", id, turn, ts, parts, text, face, ended}`.
  Read on load and whenever the folder changes, plus a 10 s backstop.
- Messages are shown whole: no length cap, every list item, tables as
  `a │ b` rows, a blank line between paragraphs; a box grows to fit. Code
  blocks appear in their original position as selectable monospace text with
  a Copy button. The shared parser is generated from src/rich.ts by
  `node scripts/build-rich.ts`; existing logs are reparsed from raw Markdown.
  Retained child views own code interaction outside the virtual-list callback.
  Code skips typing effects, and long blocks scroll. Copy never executes code.
- New `say` row: scrolls to the bottom (again a frame later, once it is
  laid out) and types out at `chars_per_second` (45) on a 40 ms timer, faster
  for long boxes so typing takes at most `max_type_ms` (4 s); a click
  finishes it. On load nothing types.
- Faces: a box keeps the `face` stored with it; the newest box shows the
  live portrait: `error` on an error report, `blocked`, then `done` while a
  line is typing, `working`, `done` for `linger_done_ms` (8 s) after a new
  line, else `idle`. It cross-fades over 220 ms and is checked every 500 ms.
- Enter in the field: `hc send <terminal> <text>` (Shift+Enter adds a line); the line shows at once
  as pending and is dropped when a logged `you` item at least as new
  arrives. Exit 9 (blocked) puts the text back with a note.
- Terminal gone for 3 s after being seen (or never seen within 15 s): she
  waves goodbye and, with `auto_close`, the box closes its pane, or its tab
  with `confirmed: true` when it is alone there.
- Label `companion.character` removed (`waifu release`): "This companion
  was released." with a Close button.

## Built from

- Props from `waifu spawn`: `{ terminal, character, spawn, tab }`.
- `herdr`: `props`, `terminals` (labels, status, report), `agents`, `panes`,
  `theme`, `settings` (zoom), `home`, `appHome`, `readTextFile`,
  `watchFolder`, `run("pane.close" | "tab.close")`, `nextCommand`, `hc`.
- gpui-base: `v_virtual_list` with one exact height per row (from our own
  word wrap on the measured monospace cell: an invisible 10-character probe)
  and a `VirtualListScrollHandle`; `TextareaState` + `Textarea` (auto-grow 1–6 rows).
- gpui-kit: `div`, `image("mods/companion/portraits/<id>/<state>.png")` for
  the portraits, `.transition("opacity")`, `cx.timer`.
- The live portrait is a retained child view (`cx.new(Portrait)` in
  `box.js`) reading `PORTRAIT_INPUT` by terminal + spawn; frozen ones are
  plain images. Optional frames: `talk` swaps in every 160 ms while the
  newest box types, `blink` for 140 ms every 3–6 s while idle (only when
  `sprites.js` lists them for the character).
- Art: `portraits/` and `sprites.js` (names, plate colours, frames), built
  by `scripts/build-sprites.ts` from `art/portraits/<id>/` (hand-made) or
  the procedural faces.
- Writers: `waifu tap` from the agents' hooks (see the repo README).

## Reading

- Messages are blocks of styled spans, made by the tap from the agent's
  markdown (`src/rich.ts`): paragraphs, headings, list items (marker, depth),
  tables (cells, header), literal fenced code, stage directions; spans plain / code / bold / link.
  `waifu install` re-renders stored messages from their raw markdown.
- `box.js` lays them out on measured glyph widths: `wrapSpans` keeps styles
  through the wrap; list items hang under their text; half a line between
  blocks, more before headings, none between list items; tables become a
  grid of measured columns when they fit, else `a │ b` lines.
- Colours: code `#8fe3c0`, links `#8cc4ff` underlined, bold and headings her
  plate colour lightened 45%, list markers and table rules her plate colour.
- The column: about `max_columns` (90) average characters wide, centred in
  the pane; line height `line_height` (1.45). Sizes: `text_scale` times the
  character's size, snapped to her font's crisp step (PxPlus 8, Jersey 13.5).
- A thin rule with the time ("22:05", or "Nov 6, 22:05") starts each turn.
- Faces: the newest `say` box has the 192 px portrait; older boxes a 96 px
  face (`<state>.sm.png`, 192 px drawn at half), so short messages take
  little room.
- Click a box (the list's `on_item_click`): finishes typing, else selects it
  (her colour on its frame) and shows an action bar under the chat: copy,
  ✕. Right-click
  (`on_item_secondary_click`) copies. Escape lets go.

## Text effects

- Spans with `k: "fx"` and `fx: rainbow | wave | shake | pulse`, from
  `<rainbow>…</rainbow>` etc. in the agent's message (its persona lists her
  favourites and keeps them out of the work).
- Drawn letter by letter (`fxLetter` in `box.js`): rainbow a hue per letter
  (28° apart) flowing at 0.3°/ms; wave a sine offset (0.16 × size, 0.55 rad
  per letter); shake noise offsets every 45 ms; pulse a native opacity loop.
- One 60 ms clock for the whole box runs only while a message's effects play
  (`effect_seconds`, 8 s, after it arrives or is clicked), then everything
  holds a still form: rainbow colours, a frozen wave, no shake, solid pulse.

## The terminal and permission prompts

- `waifu spawn` folds the agent's terminal to its header (`layout.resize`
  px 34; the agent runs on one row) and gives the chat the rest (weight 1).
  The input row's "terminal ▾/▴" toggles it.
- `terminal: "auto"`: when the agent reports `blocked` and no question is
  waiting in the chat, the box opens the terminal (both panes weight 1); when
  it stops being blocked, it folds it again, but only if it opened it.
- Claude Code's PermissionRequest hook runs `waifu tap claude ask`
  (`src/ask.ts`). If the box's heartbeat (`alive/<terminal>`, written every
  2 s with `writeTextFile`) is fresh, it writes `asks/<terminal>.json`
  `{id, tool, summary, detail, canAlways}` and waits up to 300 s for
  `answers/<id>.json` `{answer: allow | always | deny | terminal}`, then
  prints Claude's decision (`always` applies Claude's own suggested rules;
  `terminal` prints nothing: Claude's own prompt). The box shows the question
  above the input with the blocked face and writes the answer on a click.

## Watch out

- Keep state outside the mod folder: saving any file under `mods/companion/`
  reloads the mod.
- `image()` samples linearly: pixel art is crisp only at 1:1, hence the
  384 px PNGs at 192 px. At other zooms or on a 1x display the block edges
  soften slightly.
- Every redraw redraws the window: typing stops when a box is done; only the
  newest box types; polling stays at 2 s (500 ms for the portrait compare).
- `watchFolder` is shared by every copy: a batch can wake another
  companion's copy, so the box also reloads every 10 s. One watch loop per
  copy (`watching` is set before the first await).
- `scroll_to_bottom` right after new items lands short: the list hasn't
  laid out the new row yet. Scroll again a frame later.
- Claude can run its Stop hook before the last message's MessageDisplay
  flush; the tap settles faces either way.
- One companion per tab: the box finds its own pane as the companion pane
  in its tab.
- No event handlers (`on_click`, `on_size_change`, …) inside
  `v_virtual_list` item renderers: gpui-kit refuses them there, and the
  error ends the list's render, so the whole chat goes blank. Use the list's
  `on_item_click` / `on_item_secondary_click`, and measure outside the list.
  `safeRow` draws a failing row as a red line instead of blanking the list.

## Done when

- `herdr-app check ~/.config/herdr-app/mods/companion` passes, and
  `scripts/ci-herdr-check.sh` (the same with demo props) too.
- A prompt that makes the agent write three messages shows your line and
  three boxes; the first two keep a working face, the last shows done.
- Text typed in the field reaches the agent's terminal.
- Closing the agent's terminal closes the box.
