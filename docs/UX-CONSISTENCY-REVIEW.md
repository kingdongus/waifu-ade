# UI and UX consistency review (2026-11-16)

A pass over the Rust app's interface against the Laws of UX, looking for inconsistent wording,
wasted space and uneven controls. Nothing was changed; this is the report.

## Status (2026-11-17)

The findings below describe the app before the work; this says what has been applied since.

- **Step 1, glossary pass:** applied on 2026-11-16, with two overrides from the owner: the person
  is a **waifu** everywhere (not companion, character, actor, agent or legend), and the library is
  **Key Items** in title case.
- **Step 2, status words:** applied. `companion_hub::world::Status` gives each state one word, sign
  and colour for the Hub's pills, party cards, the chat's header and the counts. The header no
  longer says "Ready", and a card says "Needs you" where it said "Waiting". Only the Hub's pill can
  say "Waiting" (for a tool): it alone follows the fights.
- **Step 3, state messages:** applied where views differed. `companion_hub::copy` holds the
  sentence for a list a filter emptied and those for a core that is not reachable. Loading was
  already "Loading {what}…" everywhere after step 1.
- **Step 4, tokens:** applied to type, fonts, gaps and the error colour
  (`app/crates/companions/src/tokens.rs`). Text has seven sizes (11, 12, 14, 16 for a chat's
  messages, 18, 22, and 30 for one large figure) where it had fifteen; gaps are 4, 8, 12 or 16;
  fonts and the error red are named. Left as they were: the Hub's own drawing (`hub/`), which is
  measured against the commit before; sizes computed from a window's scale; and paddings and
  control heights, which step 5 takes with the hand-made controls they belong to.
- **Step 5, buttons:** applied (`app/crates/companions/src/controls.rs`). The app keeps two looks
  by the owner's choice: the flat button where the user reads and types (a chat, the tab bar, a
  floating window's title bar, the Archive, toasts), with one maker, and the stone-framed button
  of panels, menus and cards, whose three makers share a height and a padding. An icon stands in
  for a label through one helper on either look. The other clickable boxes are rows, tabs, links
  and cards, and stay as they are.
- **Step 6, space:** applied where the findings still held. The Journal's and the Hall's filters
  were already on one row, the Workshop's toggles already kept their help for the pointer, and
  the nested padding was gone, all from work done between this review and the step. What was
  left: explanations shown on every visit. Those are behind a small sign now (`ui::info`: the
  Hall's legend, what the Memories and the Beacon count), or gone where they said nothing needed
  (that settings are kept, where the Library's text comes from, the Quest Board's reminder).
- **Step 7, a waifu's actions:** applied. One order in every view, each view showing what applies
  there: Chat, Terminal, Locate; Key Items, Memories, Pinned; Rest, Ubermode; a window's own
  controls; and Dismiss last and apart. What ends or removes something stands apart from its
  neighbours (Delete on a Key Item, Reject or Delete on a memory, Dismiss in a waifu's menu). The
  permission prompt keeps "Always allow" second, by the owner's choice.
- **Not applied:** the short "UBER" and "AWAKE" badges and subtitles for place names.

## How this was done, and what it cannot say

- Every user-visible string in `app/crates/companions/src` was extracted (about 1,200 literals,
  tests and the self-test excluded) and read side by side.
- Type sizes, gaps, paddings, control heights, fonts and colour literals were counted across the
  same files.
- **No screenshots.** The screen was locked, so nothing here was seen rendered. Wording findings
  are certain (they are the strings). Spacing findings are what the numbers imply and are marked
  as candidates to check on screen.
- File references are `file:line` at commit `bd1f761c`.

## Summary

The app's copy is good sentence by sentence. The problem is between screens: each screen was
written on its own, so the same thing has several names and the same action several verbs. The
three that cost a user the most:

1. **One concept, several names.** A companion is also a character, an actor, a legend, an agent
   and a harness session. A worktree is also a workspace and a branch. Ubermode is also Uber
   mode, Uber, UBER and Awake.
2. **One action, several verbs.** Ending a companion is "Remove" in one menu and "Dismiss" in
   another, and "Dismiss" also means hiding a notice. Going to a companion is "Jump to",
   "Locate", "Locate on island", "Go to companion" and "Centre the Hub on this companion".
3. **No shared scale.** 15 text sizes, 14 gap values, control heights from 16 to 46 px, three
   font families set by name in 30 places, 64 distinct colour literals. Each screen looks
   slightly different from its neighbour for no reason a user could name.

A glossary and a small set of tokens fix most of this. Both are proposed at the end.

---

## 1. One concept, several names

**Law: Jakob's Law, and the mental-model cost of synonyms.** A user who learns "companion" on one
screen reads "actor" on the next as a different thing until proven otherwise.

| Concept | Names in the UI | Where |
|---|---|---|
| The pixel-art person | companion, character, actor, legend, agent | "No companion here." `chat.rs:1446`; "Unknown character" `chat.rs:1449`; "Find an actor…", "Actors · N" `memories.rs:74`, `memories/browser.rs:162`; "Find a legend…", "Legends" `hall.rs:75`, `hall.rs:523`; "Agent" `panels.rs:1444`; "Your agents keep working" `menus.rs:1091` |
| A git checkout a companion works in | worktree, workspace, branch | "Worktree companions" `main.rs:1538`; "WORKSPACES" `journal.rs:605`, `menus.rs:469`; "Branch / workspace" `waifudex/dispatch.rs:371`; "New worktree in {}" beside "Add companion to {workspace}" `palette.rs:321`, `palette.rs:333` |
| Keep-awake mode | Ubermode, Uber mode, Uber, UBER, Awake, AWAKE | "⚡ Ubermode: on" `main.rs:1652`; "Uber mode active" `party_cards.rs:137`; "Uber on · click to disable" `chat/presentation.rs:312`; "UBER" `party_cards.rs:104`; "AWAKE", "Awake. …" `hub/uber.rs:381`, `hub/uber.rs:352` |
| A beaten creature | defeat, kill, slain | "Lifetime defeats", "First slain by", "Slayers" `bestiary.rs:580-583`; "Reset all kill counts?" `menus.rs:963`; "Recorded defeats" `waifudex.rs:383` |
| A unit of work | quest, contract | "CONTRACTS", "available contracts" beside "No available quests" `menus.rs:437`, `menus.rs:535`, `menus.rs:542` |
| Something that wants attention | signal, notice, update, inbox entry | "SIGNAL INBOX", "Incoming signals", "Dismiss notice", "Could not refresh notices", "Refresh the inbox" `menus.rs:438`, `650`, `810`, `1785`, `1843` |
| A quest's value | impact, payoff | "Impact / Effort" on quests `journal.rs:256`, `panels.rs:508`; "Avg. payoff / 5" in the Hall `hall.rs:339` |
| The backend | herdr-core, Core, terminal service | "Not connected to herdr-core." `chat.rs:773`; "Core is not connected." `inventory.rs:420`; "Waiting for the terminal service to reconnect." `tabs.rs:62` |
| The pinned library | Key items, Key Items, Key Item | "Key items" `panels.rs:98`; "Saved to the Key Items library." `inventory.rs:246`; "Draft Key Item" `memories/browser.rs:440` |
| The chat history | The Archive, saved conversation, logs, session files | "The Archive" `tabs.rs:338`; "Find saved conversation" `menus.rs:801`; "Reading the session files…" `archive.rs:367` |

**"Dispatch" names two unrelated things.** "Dispatch Hall" is the inbox of things that need you
(`panels.rs:109`). "Dispatch…" in the Waifudex starts a new session for a character
(`waifudex.rs:425`). A user who learned one will misread the other.

**Places have two names each.** The panels are titled as places ("The Workshop", "The Library",
"Dispatch Hall", `panels.rs:96-110`), but their search fields and the palette name the function
("Settings…", "Field guide…", "Companions or signals…", `menus.rs:216-219`). A user looking for
settings has to know the Workshop is where they live. Pick one as the title and show the other as
a subtitle everywhere, for example "The Workshop · Settings".

**Articles are uneven.** "The Beacon", "The Quest Board", "The Library", "The Workshop", "The
Archive" take one; "Bestiary", "Waifudex", "Hall of Legends", "Dispatch Hall", "Party" do not.
"Quest journal" is sentence case where "The Quest Board" is title case (`panels.rs:100`, `105`).
"Rest at the inn" and "Rest {name} at the Inn" disagree on the capital (`panels.rs:97`,
`party_cards.rs:260`).

## 2. One action, several verbs

**Law: Jakob's Law and Hick's Law.** Different words for one action make a user stop and compare
before every click.

| Action | Verbs in the UI | Where |
|---|---|---|
| End a companion's session | Remove, Dismiss | "☢ Remove {name}" `main.rs:1664`; "Dismiss {name}" `party_cards.rs:281` |
| Hide a notice | Dismiss | `inbox.rs:187`, `menus.rs:714` (the same word as ending a companion) |
| Go to a companion on the map | Jump to, Locate, Locate on island, Go to companion, Centre the Hub on this companion, Center on {name} | `main.rs:1328`, `hall.rs:384`, `menus.rs:797`, `panels.rs:709`, `main.rs:1329`, `hub/uber.rs:352` |
| Scroll to the newest line | Jump to bottom, Jump to latest | `archive.rs:619`, `chat.rs:1525` |
| Search | Find, Search, Filter | "Find a legend…", "Find a key item…", "Find a character…" beside "Search quests…", "Search discovered creatures…" and "Filter · ⏎ searches the logs" `hall.rs:75`, `inventory.rs:55`, `waifudex.rs:186`, `journal.rs:64`, `bestiary.rs:269`, `archive.rs:66` |
| Try again | Retry, Check again, Refresh, Refresh records, Refresh destinations, Refresh status, Reload saved items (keep draft) | `bestiary.rs:303`, `panels.rs:805`, `memories/browser.rs:334`, `waifudex.rs:458`, `waifudex/dispatch.rs:400`, `inn.rs:246`, `inventory.rs:377` |
| Move a chat between a window and a tab | Open in a tab, Open in tab, Pop out, Detach to Hub | `main.rs:1334`, `chat/presentation.rs:330`, `tabs.rs:475` |
| Collapse something | Minimize, fold ▾, Collapse menu, Hide bottom menu, ▾ hide who | `main.rs:1355`, `chat.rs:1630`, `toolbar.rs:248`, `palette.rs:291`, `panels.rs:1271` |
| Go back | ← Back to items, ← Actors, ← Back to results, ‹ Honour roll, Back to chat, Back to content, Back | `inventory_ui.rs:215`, `memories/browser.rs:207`, `233`, `hall.rs:318`, `chat.rs:2540`, `menus.rs:1740`, `menus.rs:1666` |
| Decline a confirmation | Cancel, Keep, Review again | `panels.rs:1697`, `panels.rs:1489`, `panels.rs:1802` |

The toolbar's own toggle is "Expand menu / Collapse menu" on the button and "Show bottom menu /
Hide bottom menu" in the palette (`toolbar.rs:248`, `palette.rs:291`): two labels for one switch.

## 3. Status words

**Law: Law of Similarity.** The same state should look and read the same wherever it appears.

| Surface | Vocabulary | Where |
|---|---|---|
| Hub pills | ! Needs you, Waiting, Blocked, ✦ New reply, Working, Finished, Resting, Error | `hub.rs:1949-1967` |
| Party cards | Working, Waiting, Finished, Resting, Error, Status unavailable | `party_cards.rs:17-22` |
| Chat header | Disconnected, Stopping, Working, Needs you, Error, Ready | `chat/presentation.rs:244-252` |
| Party summary | "N working · N need you", "N running · N done" | `panels.rs:1059`, `party_cards.rs:31` |
| Beacon | "N busy" | `panels.rs:442` |

- "Working", "running" and "busy" are the same state.
- "Finished" and "done" are the same state.
- "Ready" (chat) has no counterpart on the Hub, where the same companion reads "Resting" or
  "Finished".
- "Needs you" carries a "!" on the Hub and none in the chat header.

## 4. Copy mechanics

**Law: Aesthetic-Usability Effect.** Small mechanical differences read as lack of care and lower
trust in the rest.

- **British and American spelling are mixed.** "Honour roll", "honour", "Centre the Hub"
  (`hall.rs:602`, `hall.rs:574`, `main.rs:1329`) beside "Favorites", "Center on {name}",
  "recognizable", "materialization" (`waifudex.rs:243`, `hub/uber.rs:352`, `inventory.rs:85`,
  `menus.rs:1002`).
- **"Could not" and "Couldn't" are mixed.** "Could not" is used about 20 times; "Couldn't" three
  times, all in the chat (`chat.rs:929`, `1023`, `1032`).
- **Pronouns disagree.** "She's waiting on you in her terminal." and "{} needs you in her
  terminal." (`chat.rs:850`, `chat.rs:2482`) beside "waiting on you in its terminal"
  (`panels.rs:1383`). The roster is not all female, so "her" is also wrong for many characters.
  "their" works everywhere.
- **Counts ignore the singular.** "↓ 1 new messages" (`chat.rs:1525`), "▧ 1 projects"
  (`inventory_ui.rs:34`), "1 completed quests" (`hall.rs:277`), "N active quest assignment(s)"
  (`inn.rs:217`), "N saved companion session(s)" (`view_session.rs:338`). Other places already
  do it properly ("companion{}", "log / logs" `archive.rs:373`), so there are three styles.
- **Separators vary.** " · " is the house style. Exceptions: "Uber on — disable"
  (`chat/presentation.rs:298`), "⚡ Ubermode: on" (`main.rs:1652`), "Reconnecting — saved
  information…" (`menus.rs:1781`), "{name} / {label}" (`journal.rs:198`).
- **Section labels vary in case.** ALL CAPS in some lists ("CONTRACTS", "SIGNAL INBOX",
  "WORKSPACES", "CONTRIBUTIONS", "ALL TIME"), sentence case in others ("Current sessions",
  "Slayers", "Companions").
- **Lowercase controls.** "fold ▾" (`chat.rs:1630`), "▾ hide who / ▸ show who"
  (`panels.rs:1271`), "connecting…" (`core.rs:33`), "remote only" (`panels.rs:1494`), where every
  other control starts with a capital.
- **Glyphs as icons are a mixed set.** ☾ ⚡ ☢ ✎ ⚑ ✧ ⌂ ◎ ◇ ▧ ● ↓ ← ‹ ›, plus one colour emoji,
  "🗑 Delete" (`inventory_ui.rs:265`), which renders in Apple Color Emoji inside a pixel-art UI.
  Back arrows are "←" in four places and "‹" in the Hall.
- **"Rest" has four spellings.** "☾ Rest" (`chat.rs:1655`), "Rest" (`menus.rs:686`), "☾  Rest at
  the inn" with two spaces (`inn.rs:165`), "Rest {name} at the Inn" (`party_cards.rs:260`).
- **Technical names leak.** "herdr-core" appears in six user-facing messages; "OpenCode request",
  "harness" and "Job {id}" assume the user knows the internals (`chat.rs:781`,
  `menus.rs:104`, `panels.rs:2046`).

## 5. Loading, empty and error states

**Law: Doherty Threshold (say what is happening) and Postel's Law (be forgiving on the way out).**

- **Loading has nine phrasings.** "Loading…", "Loading bestiary…", "Loading memories…", "Reading
  the session files…", "Reading the log…", "Opening the Hall…", "Checking the conversation…",
  "Inspecting worktree…", "Loading projects and workspaces…". All fine alone; together they read
  as nine different systems. One pattern, "Loading {thing}…", covers them.
- **Empty states have five formulas.**
  - Title plus hint: "No matching quests" / "Try a different search or workspace."
    (`journal.rs:538`)
  - One sentence with hint: "No creatures match these filters. Try another search or
    difficulty." (`bestiary.rs:475`)
  - One sentence, no hint: "No characters match these filters." (`waifudex.rs:464`), "No matching
    memories." (`memories/browser.rs:356`)
  - "Nothing found. Try a companion, project, quest title, or action." (`palette.rs:121`)
  - In-world: "All quiet here" (`menus.rs:655`), "The camp is quiet." (`hub.rs:2488`)
  - "another" and "a different" alternate for the same advice.
  - The title-plus-hint form is the strongest: it says what happened and what to do next.
- **Disconnection has seven phrasings.** "Not connected to herdr-core.", "herdr-core is not
  connected", "Core is not connected. The update is still pending.", "Lost the connection to
  herdr-core.", "Reconnecting — activity may be stale.", "Connecting… saved data will remain
  visible.", "Waiting for the terminal service to reconnect." (`chat.rs:773`, `panels.rs:1362`,
  `inventory.rs:420`, `terminal.rs:397`, `panels.rs:448`, `menus.rs:1721`, `tabs.rs:62`).
- **What is already good.** Buttons in progress use one pattern throughout ("Sending…",
  "Saving…", "Dismissing…", "Dispatching…"). Destructive confirmations spell out exactly what
  is lost and what is kept (`panels.rs:1712-1786`). Deleting a key item offers undo
  (`inventory_ui.rs:271`). These are worth keeping as the model.

## 6. The visual system

**Law: Law of Similarity and Prägnanz.** Things that are the same kind should be the same size;
fewer distinct values read as a calmer, more deliberate interface.

| Property | Distinct values in use | Most common | Outliers |
|---|---|---|---|
| Text size | 15 (10 to 30 px) | 12 (64 uses), 13 (36) | 17, 21, 27, 30 used one to four times each |
| Panel heading size | 8 | 22 | 17, 18, 20, 21, 24, 27, 30 |
| Gap | 14 | 8 (73), 12 (47), 6 (39), 10 (38) | 3, 5, 7, 14, 18, 20 |
| Padding | 17 | 8, 12, 16 | 1, 3, 5, 7, 9, 14, 18 |
| Control height | 20 | 44 (journal and Hall inputs) | chat and party controls 16 to 26 |
| Font family | 3, set by name in about 30 places | Georgia for headings (23) | "Helvetica Neue" written out 7 times beside the `UI_FONT` constant (10) |
| Colour literals | 64 | `0xff8b83` error red (25 uses) | `0xff9999` and `0xd84659` are also used as reds |

- **Body text is 12 px in the chat, the Archive and the Waifudex, and 13 px in the Journal and
  Memories.** Nothing about those screens explains the difference.
- **Panel headings range from 17 to 30 px.** The Workshop uses 22 and 24, Key items 27, the party
  panel 30, the Hall 20 to 22, Memories 24.
- **Three reds mean "error".** `0xff8b83` is the standard; `0xff9999` and `0xd84659` appear
  beside it.
- **Buttons are built three ways.** The skin's `button` (24 calls), the skin's `control` (14) and
  about 44 hand-rolled clickable boxes with their own padding, border and hover. That is where
  most of the padding outliers come from.

**Law: Fitts's Law.** Targets that are small or uneven are slower to hit.

- Search and select fields in the Journal and the Hall are 44 px tall (`journal.rs:451`,
  `hall.rs:534`). Controls in the chat header, the party cards and the terminal strip are 16 to
  26 px. The most-used controls in the app are the smallest.
- Of about 190 click handlers, 28 have a tooltip. Glyph-only controls (⌂, ☾, ⚡, ✎) depend on
  them.

## 7. Wasted space (candidates, to confirm on screen)

**Law: Occam's Razor, Tesler's Law and Miller's Law.** Space spent on chrome and permanent
instructions is taken from content; explanations belong where they are needed.

- **The Journal's filter bar is three stacked rows of 44 to 46 px:** search, "Sort:", "In:"
  (`journal.rs:437-500`). About 140 px of filters before the first quest. The Hall does the
  same with two (`hall.rs:534-544`). One row would do at desktop widths.
- **Nested padding adds up.** The Journal, the Hall, Key items and the Workshop each use 24 px
  outside, 16 px inside and 12 px inside that (`journal.rs`, `hall.rs`, `inventory_ui.rs`,
  `menus.rs`): up to 52 px of inset on each side before content.
- **Permanent explanatory text.** These are shown at all times, not only when relevant:
  - The Beacon panel carries four explanatory paragraphs (`panels.rs:445-468`).
  - Key items: a three-sentence scope explanation and a three-sentence broadcast explanation
    (`inventory.rs:302`, `inventory.rs:394`).
  - The inn: up to four helper lines under the choices (`inn.rs:205-217`).
  - Waifudex profile: a two-sentence note on how defeats are counted (`waifudex.rs:710`).
  - Memories footer: "Memories stay with their actor · Only verified, relevant memories enter
    new sessions." (`memories/browser.rs:417`).
  - The Library footer: "Source: docs/RUST-MANUAL.md · Included with this version of the app."
    (`menus.rs:862`).
  - Quest list: "Accept or assign from the quest details. Running and completed work stays in
    the full journal." (`menus.rs:601`).
  - Most of these would work as a tooltip or an info disclosure, or shown once.
- **The Workshop has four footer variants** saying settings persist (`menus.rs:985-991`). One
  line, or none: users expect settings to persist.
- **Every Workshop toggle carries a full sentence of help** (`menus.rs:1002-1091`). Useful the
  first time, long on every later visit. A shorter line with the detail on hover would halve the
  page.
- **The Hall's legend is cryptic for its width.** "All-time quests · Average payoff & effort / 5
  · — unknown" (`hall.rs:668`) spends a full row to explain a dash.

## 8. Choices and structure

**Law: Hick's Law and the Law of Common Region.**

- **A companion's actions differ by surface.** The Hub menu offers Open chat, Open in a tab,
  Ubermode, Remove (`main.rs:1637-1664`). The party card offers Memories, Rest, Dismiss
  (`party_cards.rs:238-301`). The chat header offers Rest, Key items, Memories, Pinned, Uber,
  Jump to, Detach, Minimize, Close (`chat.rs:1655-1687`, `chat/presentation.rs:298-336`). The
  inbox offers Open originating terminal, Open chat, Locate on island (`menus.rs:795-797`). One
  ordered action list, trimmed per surface, would make each of these predictable.
- **Destructive and constructive actions sit together.** "✎ Edit" beside "🗑 Delete" on a key
  item (`inventory_ui.rs:262-265`); "Verify" beside "Reject / Delete" on a memory
  (`memories/browser.rs:432-451`). Separate the destructive one.
- **Permission prompts offer four choices in one row.** Allow, Always allow, Deny, Answer in
  terminal (`chat.rs:2441-2447`). "Always allow" is the highest-consequence choice and sits
  second.

---

## Proposed glossary

One name per concept. The right column is what to retire.

| Use | For | Retire |
|---|---|---|
| **companion** | A running pixel-art agent with a session | agent, legend (as a noun for the person) |
| **character** | A roster entry that is not running (Waifudex only) | actor |
| **worktree** | A checkout a companion works in | workspace, branch (as a synonym) |
| **project** | The repository an island stands for | |
| **Ubermode** | Keep-awake mode; "Ubermode on / off" | Uber mode, Uber, UBER, Awake |
| **defeat** | A beaten creature | kill, slain, slayer |
| **quest** | A unit of work | contract |
| **signal** | Something in the inbox | notice, update (as nouns for the same row) |
| **impact** | A quest's value | payoff |
| **the core** | The backend, when it must be named | herdr-core, terminal service |
| **Key items** | The pinned library (sentence case) | Key Items, Key Item |
| **Dismiss** | End a companion's session | Remove (for companions) |
| **Clear** | Hide a signal | Dismiss (for notices) |
| **Locate** | Centre the map on a companion or island | Jump to, Go to companion, Centre the Hub on… |
| **Search** | Every search field: "Search {things}…" | Find, Filter |
| **Retry** | Run a failed thing again | Check again |
| **Refresh** | Reload data that may be stale | Refresh records / destinations / status, Reload |
| **Back** | "← Back to {place}" | ‹, bare "← {place}" |
| **Working / Needs you / Waiting / Finished / Resting / Error** | The six states, same words everywhere | running, busy, done, Ready, Blocked (if it means Needs you) |

Mechanics: American spelling throughout (it is already the majority); "Could not"; "their" for
companions; " · " as the only separator; sentence case for every label and heading; a single
plural helper for counts.

## Proposed tokens

| Token | Values |
|---|---|
| Text | 11 caption, 12 body, 14 emphasis, 18 section heading, 22 panel heading |
| Space | 4, 8, 12, 16, 24 |
| Control height | 28 compact, 36 default, 44 for text fields |
| Font | `UI_FONT`, `HEADING_FONT`, `MONO` constants; no family names at call sites |
| Colour | named constants for the 10 or so roles in use; one error red |
| Controls | every button through the skin's `button` or `control` |

## Suggested order of work

1. **Glossary pass on the strings.** Text only, low risk, removes the largest share of the
   confusion. Includes pronouns, plurals, spelling and "Could not".
2. **Status words.** One function that maps a state to its label and colour, used by the Hub
   pills, party cards, chat header and counts.
3. **State messages.** One helper each for loading, empty and disconnected.
4. **Tokens for type and space.** Mechanical, but changes pixels, so it needs a look on screen
   per panel.
5. **Buttons through the skin.** Replaces the 44 hand-rolled controls; fixes most target sizes.
6. **Space.** One-row filter bars, helper text moved to hover, the Workshop's help shortened.
   Needs screenshots before and after.
7. **Companion actions.** One ordered list across the Hub menu, party card, chat header and
   inbox.

Steps 1 to 3 can be done without seeing the app. Steps 4 to 7 should not be.
