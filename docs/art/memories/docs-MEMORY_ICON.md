# Shared Memories icon — app-wide contract

Canonical icon ID: `memories`. Canonical label: **Memories**. Use the lavender side-profile brain with three short roots wherever the user accesses personal memory. The imagery is a simplified echo of the Rootmind; it is intentionally independent of the full world sprite.

## Required uses
| Surface | Logical size | Destination |
|---|---:|---|
| Main toolbar |28px (32px alternate)|General Memories browser|
| Memories window title |32px|Decorative identity beside heading|
| Actor card Memories button |20px|That actor's memories|
| Chat Memories button |20px|That actor's memories|
| Rootmind tooltip / access label |20px|General Memories browser|
| Other memory navigation links |20–24px|Preserve their explicit actor context|

Keep the existing text label on card/chat buttons. Do not replace their labels with an unexplained symbol. For icon-only toolbar controls, tooltip and accessible name are “Memories”; actor-specific icon-only controls use “Memories for {actor name}”. Do not include transient session IDs in the icon identity.

Add Memories to the toolbar's CENTER group, directly after Key items. Preserve Return to Hearth on the left and Library/Settings on the right. Shared instructions remains omitted. Updated center order: Quest board, Quest journal, Hall of legends, Party, Broadcast, Dispatch hall, Key items, Memories. Use the existing top border/collapse tab and stone-button hover treatment; this package does not replace that toolbar shell.

## Artwork and state
Use the exact PNGs in assets/icons. memory_icon.json lists all 20/24/28/32/40/48px exports at 1× and 2× density. Use a matching density file at its logical size, preserving aspect ratio. The128px master is for authoring, not an invitation to display a large brain in each list row. Minimum approved logical size 20px. The native-size review sheets include dark and light backdrops.

Normal: original lavender artwork. Hover/focus: keep artwork unchanged and use the shared ivory-lit stone control; focus also retains its standard outline. Pressed: use the existing pressed control treatment. Disabled: same artwork at 40% opacity only when the action is truly unavailable. Zero memories is NOT disabled: it opens the actor's empty state. Selected/open: persistent control selection cue, not a color swap to crimson.

Do not substitute an emoji brain, book, key, lightbulb, lightning bolt or the detailed Rootmind world sprite. Do not make actor-specific recolors; actor portraits supply that identity. Do not reuse this symbol for Key items, tutorials or shared instructions. The symbol should always mean personal memory access, not health, intelligence score, work status or learned-item count.

## Reference versus final icon
The approved concept had fine dangling roots. The runtime symbol simplifies them to three strong branches and a few broad cerebral folds for small-size readability. Production must use the exported icon rather than cropping the titlebar from the concept. No SVG tracing is supplied; PNG alpha is the production source.
