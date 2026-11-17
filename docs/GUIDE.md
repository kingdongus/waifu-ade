# User and developer guide

[Back to the overview](../README.md)

Detailed commands, settings, troubleshooting, and implementation reference.

## Use

```sh
waifu spawn claude --cwd DIR             # next free character, isolated Git worktree
waifu spawn codex --cwd DIR --no-worktree # explicitly share this checkout
waifu spawn claude --base release        # new worktree from a branch other than the project's base
waifu spawn codex --character mina     # pick one (see waifu roster)
waifu spawn claude -- --model opus       # args after -- go to the agent
waifu spawn claude --terminal open       # terminal and chat side by side instead
waifu ls                                 # who is where
waifu release t7                         # free a character, close her box
waifu roster                             # the characters
waifu say t7 'Hi <wave>there</wave>!'    # put a line in a box by hand
waifu doctor                             # check the setup
```

`spawn` starts a background session and ensures the persistent Hub
exists. It does not switch away from your current tab. Use **Open in tab** in a
floating chat header for a dedicated conversation tab. Closing a chat view leaves
the agent running; dismiss the companion explicitly to stop it. `--terminal open`
or `--new-space` retains the legacy terminal-tab launch when explicitly requested.

**Navigate the Hub.** Drag empty terrain or scroll to pan in either direction.
Shift+wheel pans horizontally; Ctrl+wheel zooms around the pointer. The bottom-right
**− / % / + / Fit** controls zoom out, reset to 100%, zoom in, or show every island.
World zoom leaves chat and utility panels at their usual size. Dragging a companion
still moves that companion within its worktree.

The Interstice has a fixed abyss, faint enormous monuments, and sparse distant
ruins at separate depths. Biome glows stay attached to their islands. **Settings →
Scene motion: reduced** freezes distant scenery and ambient drift; the choice
survives restarts. Background decoration never receives clicks.

**Companion mail.** Confirmed companion messages throw a small parchment envelope
between their Hub sprites, with a brief glow in each character's nameplate colour
at departure and arrival. Flights take about a second and work across islands,
even with chats closed. Reduced motion shows the letter at its endpoints. Old
messages do not replay on restart. The cue starts when the receiver's message hook
records delivery; unknown senders and ended sessions have no flight.

**In the chat**

- Type in the field and press Enter: it goes to the agent, the same as
  typing in its terminal. Your prompts show on the right; each turn starts
  with a thin line and its time. Scroll up for earlier turns.
- With Claude Code each message appears as it's written; with Codex a turn's
  messages appear together when it ends.
- The newest box has the big portrait; older boxes a small face, frozen at
  the expression they had.
- Click a box to finish its typing, or to select it: copy its text. Right-click any message, including your own, to copy it at once.
- In an empty input, Up recalls your previous messages; Up/Down then browse
  history. Option+Up/Down also work while drafting. Down past the newest
  entry restores your draft. Editing a recalled message restores normal
  arrow navigation; Option+Up/Down can keep browsing without losing edits.
- Inline `code` is tinted, **bold** and headings take her colour, links are
  underlined, lists hang, small tables become a grid. Code blocks appear inline as
  selectable monospace text, with a **Copy** button on each block. They skip
  the typing animation; long blocks scroll within their frame.
  Copying preserves the literal text and does not run it.
- When she really wants you to notice something she can animate a few
  words: `<rainbow>`, `<wave>`, `<shake>`, `<pulse>`. Each character has her
  favourites; they play for 8 s, then hold still.

**Paste images (macOS, local agents).** Copy an image or screenshot, focus the
chat input, and press Cmd+V. Ctrl+V explicitly checks the
clipboard for an image, including copied image files. A thumbnail appears
above the input; **Remove** detaches it. Add a message and press Enter (or
send the image alone). Up to four images, 20 MB each. Text paste still works
normally. Slash commands require removing attachments first.

Images are stored privately in `~/.config/waifu/attachments/companion/`
and sent as local file references with instructions to open them visually.
Claude uses its image-capable Read tool; the agent's normal permissions still
apply. Images remain available for saved chat history and are not silently
reattached when recalling a prompt with Up. Removing an attachment from a
draft does not delete its saved file. `waifu install` builds the small macOS
clipboard helper using Apple's Swift compiler (Command Line Tools).

**Permission prompts (Claude Code)** appear in the chat: "*Mina needs your
OK to run:* `npm test`" with **Allow · Always allow · Deny · Answer in
terminal**. If no chat is open, or nobody answers within 5 minutes, Claude
asks in its terminal as usual. Whenever an agent waits on you in the
terminal (Codex prompts, or "Answer in terminal"), the folded terminal opens
by itself and folds back once you've answered.

**Slash commands**: type `/` for built-in suggestions specific to the session’s
Claude or Codex backend. Use ↑/↓ to choose, Tab or click to complete, then Enter
to send. Arguments and custom commands remain untouched. This is a built-in
shortcut catalog; project/plugin commands are still available through the terminal.
Escape dismisses suggestions first; otherwise it interrupts the working agent
without clearing your draft or closing the session.

Slash commands such as `/usage` are sent unchanged to the agent and
open and focus its terminal. A notice in the companion pane offers
**Back to chat**, which folds the terminal and focuses the chat input. The
terminal stays open until you return; custom slash commands can still
produce replies in the chat.

**The terminal** is available through **Terminal ↗** in floating and dedicated
chats. It opens a temporary terminal peek. Legacy terminal-tab sessions retain
the folded header and resize controls.

## Settings

`~/.config/herdr-app/mods/companion/settings.json`; changes apply as soon as
you save.

| Setting | Default | What it does |
|---|---|---|
| `terminal` | `"auto"` | `auto`: folded, opens while the agent waits on you there; `collapsed`; `open` |
| `chars_per_second` | `45` | typing speed; `0` shows text at once |
| `max_type_ms` | `4000` | long boxes type faster so they finish in about this long |
| `text_scale` | `1` | bigger or smaller text, snapped to sizes where pixel fonts stay crisp |
| `line_height` | `1.45` | line spacing |
| `max_columns` | `90` | the text column's width, in average characters |
| `effects` | `true` | text effects; `false` shows those words in her colour |
| `effect_seconds` | `8` | how long effects play |
| `font_override`, `text_size_override` | `null` | one font (and size) for every character |
| `portrait_px`, `small_portrait_px` | `192`, `96` | face sizes (1:1 with the PNGs on a 2× display) |
| `stage_directions` | `true` | show stage directions in legacy messages |
| `auto_close` | `true` | close the chat when the agent's terminal ends |

## Custom portraits

Your own portraits: a folder with one subfolder per character holding
`idle.png`, `working.png`, `blocked.png`, `done.png`, `error.png`, plus
optional `talk.png` (mouth open, flaps while a box types) and `blink.png`.

```sh
waifu art import ~/Desktop/portraits --dry-run   # check first
waifu art import ~/Desktop/portraits
waifu install
```

Pixel art at any native size (or saved upscaled) is scaled with hard edges;
smooth illustrations (512 px or more) are resampled. All of a character's
files need the same canvas. Details: [art/portraits/README.md](../art/portraits/README.md).

A new character: add them to the roster, then either portraits as above or a
procedural look in `art/looks.ts`; then `npm run sprites` and
`waifu install`.

## Updating

```sh
git pull
waifu install        # copies the new mod, re-renders stored messages
```

Then:

- quit and reopen Herdr if fonts changed (`install` says so);
- **respawn running agents** to give them a new persona or new hooks: an
  agent keeps what it was started with. `waifu release <t>`, close the
  tab, `waifu spawn …`.

## Uninstalling

```sh
waifu uninstall      # removes the mod and the ~/.local/bin link
rm -rf ~/.local/state/waifu    # the chat logs, if you like
```

Agents keep running after chat tabs close. Dismiss them from the party roster
or use `waifu dismiss TERMINAL SPAWN` to stop them explicitly.
Uninstall preserves chat state, attachments, shared instructions, and installed
helper scripts under the Herdr app directory. It does not delete Git worktrees
or stop running agents. The Claude usage collector installs a status-line dispatcher in
`~/.claude/settings.json`, preserving the existing command. Uninstall currently
leaves that dispatcher in place; see the usage-meter notes below.

## Troubleshooting

- **`waifu doctor`** first: Node, Herdr, herdr-core, whether Herdr is
  open, whether the installed mod is current, agent versions, the state
  folder.
- **No messages in the chat.** Check `~/.local/state/waifu/tap.log`
  (hook errors land there). Agents spawned before an update don't have the
  newer hooks: respawn. For Claude's per-message hook,
  `touch ~/.local/state/waifu/spool/TRACE` logs every call to
  `spool/trace.log`; remove `TRACE` when done.
- **The chat is blank or a row shows a red line.** Run
  `herdr-app check ~/.config/herdr-app/mods/companion` and
  `herdr-app status` (it lists mod errors).
- **Wrong font, or text overlapping.** Herdr loads fonts at start: quit and
  reopen it after installing or updating.
- **Permission prompt stuck?** It can't stay stuck: with no answer in 5
  minutes (or if the chat closes) Claude asks in its terminal. "Answer in
  terminal" does the same at once.
- **Codex asks whether to trust the folder.** Spawning a Codex companion
  saves the project as trusted in Codex's `config.toml` (under `~/.codex`, or
  `$CODEX_HOME`) first, because the Enter that sends the first prompt would
  answer that dialog instead and the message would be lost. A folder you
  already marked untrusted stays so; then answer in its terminal. To undo,
  remove the project's `[projects."…"]` entry from that file.
- **A character stays taken after its agent exited.** Herdr keeps the shell
  open; `waifu release <t>` or close the tab.

## How it works

```
waifu spawn ──> hc run --bg --no-parent {agent + persona + hooks}
                └─> hc label <terminal> companion.character=<id>
                └─> ensure one mod-only Hub tab
                    (optional mod-only chat tabs never own the terminal)

Claude Code hooks (a generated --settings file)    Codex (-c on its command line)
  UserPromptSubmit → your prompt                      notify at turn end → your prompt
  MessageDisplay   → each message, live               + the turn's messages from its
  Stop             → the turn's end                     session file
  PermissionRequest → asked in the chat, waits for the answer
        └─> waifu tap → ~/.local/state/waifu/
              messages/<terminal>.jsonl   the chat log (markdown → styled blocks)
              asks/, answers/, alive/     permission questions and answers

mod (gpui-kit)  <── watchFolder(state dir)     the chat log and questions
                <── agents() / terminals()     live status (OSC 7501) → faces
                ──> hc send <terminal> "…"     the input field
                ──> layout.resize              folds / opens the terminal
```

- **Agent configuration.** Claude Code gets `--append-system-prompt` and a
  generated `--settings` file with its hooks; Codex gets
  `-c developer_instructions=...`, `-c notify=[...]` and `--no-daemon`.
  The Claude usage collector also installs a global status-line dispatcher,
  preserving the existing command for other sessions.
- **The character lives on the terminal** as a herdr-core label, so it
  survives app and core restarts and goes away with the terminal.
- **Portraits are PNGs drawn 1:1.** GPUI samples images linearly, so pixel
  art is crisp only at one image pixel per screen pixel: 384 px PNGs at
  192 px on a 2× display (and 192 px ones for the small faces).
- **State is private:** `~/.local/state/waifu` is mode 700, files
  600.
- **Where things live.** Chat logs, spawn records and the quest board are in
  `~/.local/state/waifu` (`COMPANION_STATE_DIR` overrides it). The helpers,
  shared instructions, seen marks, worktree names and pasted images are in
  `~/.config/waifu` (`WAIFU_HOME` overrides it). Herdr's own folder,
  `~/.config/herdr-app`, holds only the installed mod and a link to the pasted
  images, which the mod shows previews from. Older versions kept these in
  `~/.local/state/herdr-companion` and `~/.config/herdr-app/companion`; the
  first `waifu` command after an update moves them and leaves links behind,
  so running agents and recorded image paths keep working. The mod invokes local helpers for agent input, worktrees, quests, and
  attachments. Agents contact their providers according to their own settings.
  Review logs and screenshots before sharing them.

More detail on the chat itself: [mod/companion/RECIPE.md](../mod/companion/RECIPE.md).

## Develop

```sh
npm ci                   # reproducible development dependencies
npm test                 # unit tests + the mod against fake gpui-kit/herdr modules
npm run typecheck
npm run check:assets     # verify generated portraits, walks, and biome mirrors
npm run sprites          # rebuild portraits + sprites.js (+ previews/sheet.png)
scripts/ci-herdr-check.sh   # herdr-app check with the pinned Herdr (macOS arm64)
node scripts/persona-regression.ts --baseline               # Claude: same actions with and without persona
node scripts/persona-regression.ts --agent codex --baseline # the same for Codex (both cost tokens)
```

After changing anything in `mod/companion/`, `waifu install` puts it in
Herdr, which reloads the mod at once. `reference/` pins the Herdr API
versions this was written against; diff `reference/herdr.d.ts` against
`~/.config/herdr-app/herdr.d.ts` after a Herdr update.

## Party HUD

The strip above each companion chat shows active companions, their portraits,
and live status. Click a card (or focus it and press Enter/Space) to jump to
that companion. Hover for the terminal, project path, and full request details.
Pending questions and permissions show their request when available; otherwise
a blocked companion says **Needs you in terminal**. Unknown status is explicit.

A companion that finished a turn since you last had its chat open on the shown
tab says **New reply**, in the Hub under its sprite and on its Party card, until
you open that chat. Which replies you have seen is kept in
`~/.config/waifu/seen.json`.

The strip scrolls horizontally in narrow panes. Click **Party** to collapse it
to a count, including how many companions need you; click again to expand.
Visibility is shared across companion tabs.

Working portraits show three gently bobbing hearts in the character’s nameplate
color. They disappear when the companion stops working or needs input. Setting
`effects` to `false` keeps the hearts still.

When subagents are known, a second line under the Party HUD portraits shows
running/done counts. Hover a card for each child’s name and recorded state.
Snapshots refresh about every five seconds and stay within the same scrolling
row. Unknown data does not become a guessed running count.

Codex reads child-session lifecycle records, including nested agents. Its child
notification hooks no longer write replies into the parent’s chat. Claude uses
[SubagentStart and SubagentStop hooks](https://code.claude.com/docs/en/hooks#subagentstart),
added to the generated settings during installation. Existing Claude sessions
may need to reload their hook settings or restart before tracking begins; it
cannot reconstruct events that occurred before those hooks were loaded.

## Activity log

After a turn finishes, its final reply shows a muted tool summary. Double-click the
reply to open the recorded tool list below the chat: tool name, command or
file, outcome, and a result preview. Right-click a tool entry to copy it.

Claude and Codex both use their session transcripts, so existing sessions
need no restart. Activity appears at turn end. **Returned** means a tool
produced a result, not that the task succeeded; explicit tool errors and
reported nonzero shell exits show **Failed**. Missing results are marked
**No result recorded**. The list keeps the last 60 calls per turn, with bounded
text previews; full output remains in the terminal. Reasoning and image data
are excluded. Codex orchestration tools appear as the recorded outer call.

## Question menus

Claude Code’s `AskUserQuestion` prompts appear in the companion panel. Pick an
option, then use **Send answer** (or **Next question** for a question set).
Multiple-choice questions support several selections; the text field accepts a
custom answer. After clicking an option, Up/Down moves the cursor, 1–9 selects,
Space toggles, and Enter confirms. These shortcuts are scoped to the menu;
they do not replace typing or terminal keys.

**Answer in terminal** hands the question back to Claude. Unsupported question
formats, plan approvals, and Codex’s questions continue through the terminal.
No selection is automatically submitted. The existing PermissionRequest hook
supports this, so running Claude companions do not need restarting.

## Limits

- One machine: hooks write state where the agent runs, so agents on remote
  Herdr machines get a character but no chat yet.
- Codex messages arrive at the end of a turn, and its permission prompts stay
  in the terminal, which opens automatically when approval is needed. This
  integration uses Codex’s legacy `notify` hook. Codex now offers trusted
  permission hooks, but those are not yet wired to the companion’s buttons.
  The tap also accepts `Stop` payloads; switching hook transports still
  requires setup and trust approval in Codex.
- A question Codex asks you (its `request_user_input` tool, shown in its
  terminal as a queued follow-up input) has no hook either. The observer
  reads it from the session file within a few seconds: the companion turns
  "Needs you", and the question appears in the chat with its options. An
  answer from the chat is typed into Codex's form (⇧← opens it in the
  terminal); "Answer in terminal" opens that form for you.
- A message you send while Claude Code is working is queued and handed to the
  agent inside its running turn. The chat shows it dimmed at once; it settles
  into place, dated when you sent it, with the agent's next message or the
  turn's end. A finished background task that wakes the agent, or a subagent's
  report handed back to it, appears under its own plate rather than as your words.
- Claude Code occasionally shows a message without a MessageDisplay call
  (seen once, on a message it tagged "· summary"); that message is missing
  from the chat but still in the terminal.
- `release` frees the character, but the running agent keeps its voice until
  it restarts.
- In the folded terminal, effect tags show as plain text (`<wave>yay</wave>`).

### Companion worktrees

In a Git repository, `waifu spawn` creates a fresh branch `companion/<character>-<session>` and worktree beside the main checkout, under `.<repo>-companions/`. Each launch gets its own worktree, including repeated launches of the same character. It starts from the project's base and preserves the selected subfolder when that folder exists in that commit.

The base is, by default, the remote's default branch as it is when the worktree is made: the branch `origin/HEAD` names is fetched from `origin` (or the only remote), that one branch, waiting at most five seconds. Where the clone has no `origin/HEAD` or its branch is gone, the remote is asked for its default branch and the answer is recorded as `git remote set-head` would. A remote that cannot be fetched from (offline, or credentials that would need a prompt) leaves the last fetched copy, with a warning. A repository without a remote uses its local `main` (or `init.defaultBranch`, or `master`); one with none of these starts from the selected checkout, with a warning. Local commits that the remote branch lacks are not in the new worktree; the launch says how many. A launch from inside a worktree (a waifu running `waifu spawn`) likewise says how many of that worktree's commits the base lacks; `--base head` starts from there. The new branch has no upstream, so `git pull` in it does not pull the base in.

Workshop → **Projects & biomes** changes this in general (**Remote default branch** or **Current checkout**, which is the selected checkout's HEAD) and for each project, where a branch can also be named: `release` means the remote's `release` when there is one and the local one otherwise, `upstream/release` names a remote, `refs/heads/release` the local branch only. A named base that exists nowhere fails the launch. `--base default|head|BRANCH` on `waifu spawn` overrides the settings for one launch. Uncommitted and ignored files (including dependencies and local configuration) are not copied. An empty repository needs an initial commit, or `--no-worktree`. A checkout whose repository is flagged bare (`core.bare`) counts as its project too; a bare repository without a checkout is treated as a plain folder.

Use `--no-worktree` to intentionally work in the supplied folder. Non-Git folders continue to run in place. Existing sessions stay where they are. Release and failed launches retain worktrees and branches so work is not lost; review/merge and remove them with Git when ready. There is no automatic merge or dependency installation.

The party HUD groups portraits by worktree with a branch header, preserving per-companion status, subagent counts and click-to-focus. Hover the header for the full path. Existing sessions without worktree labels group by their reported folder. Branch labels reflect launch time.

Give a new worktree a task name with `waifu spawn claude --character soleil --worktree-name chat-polish` (also works with Codex). This creates the folder `chat-polish` and branch `companion/chat-polish`; the party HUD displays both. Names accept 1–63 lowercase letters, digits and hyphens, beginning with a letter or digit. An occupied name is rejected rather than reusing another companion’s worktree. Omit the option for the automatic character/session name. This option names new worktrees; it does not rename existing sessions.

To add a companion to an existing worktree, run `waifu spawn claude --character mina --cwd /path/to/worktree --no-worktree` (or use `codex`). From inside that worktree, omit `--cwd`. This shares the existing branch and files, joins the matching Herdr space, and groups the companions together in the HUD.

Party portraits wrap within each worktree group. The party panel scrolls vertically and caps its height to preserve space for chat in split panes.

Click **+** on a worktree header to add a random companion to the same checkout. Every path that picks a character for you (this button, the project's **+**, `waifu spawn` without `--character`, quests accepted as Random) picks the same way: at random among characters nobody plays anywhere; failing that, among those absent from the project; failing that, among those absent from the worktree; only then from the whole roster. `waifu spawn --character <id>` is the one way to name a character. Both project and worktree **+** buttons independently choose a random installed harness: equal odds for each installed backend (Claude Code, Codex, or OpenCode in the Rust app). Launching disables repeated clicks until it finishes; errors appear in the group. Remote sessions are not supported by this button. The equivalent CLI command is `waifu add <terminal>`.

Sending a message shows a temporary companion reply with her nameplate, portrait and working hearts immediately, including on a brand-new chat. It changes to an input-needed or error state when appropriate and gives way to the actual reply. It is UI feedback, not saved dialogue; rejected sends and slash commands do not create it.

The party HUD is organized by **project → worktree → companions**. Git-linked worktrees share a project, including sessions launched before project grouping was added; unrelated repositories with the same folder name remain separate. Click a project or worktree header (or use Enter/Space) to collapse it. Headers show live working-companion counts and input-needed counts, including when the entire party is collapsed. Collapse choices are shared across companion panels. A collapsed worktree keeps its **+** button available.

### Health and mana

The active companion and party cards have Zelda-inspired pixel hearts and an emerald magic meter. **HP** drains as the provider’s reported session allowance is used; **MP** drains as the conversation fills its context window and refills after compaction is reported. Hover for exact percentages, context capacity, the allowance window, reset time and last-report time. These are measured values, not counts of messages or an estimate from money spent. Account allowance is shared across provider sessions; some plans report only a weekly window, which the tooltip identifies.

Claude supplies usage through its status line. Install registers a small shell dispatcher in the watched `~/.claude/settings.json` (no Node process per report) so existing companions can report without restarting. It collects only for registered Claude companion terminals; other sessions simply run the original status line. The original command receives unchanged input and its output is preserved, with its configuration saved in the companion state directory. Existing per-session wrappers continue to work. Reports arrive after assistant messages, compaction, and a 30-second idle refresh (or the existing refresh interval). The HUD polls reports about every 5–6 seconds. Codex usage is read from the matched root session’s latest token-count records (not cumulative token spend or child transcripts), after its first reply can identify the session.

Grey hearts and `?` mean unknown, never full or empty by assumption. Health reports older than 30 minutes stay visible with an `old` label and timestamp in the tooltip; after their reset time they become unknown until refreshed. Context remains the last reported measurement. No private account endpoints or credentials are needed. Sources: [Claude status-line data](https://code.claude.com/docs/en/statusline), [Codex rate-limit and token-usage protocol](https://learn.chatgpt.com/docs/app-server).


### Shared instructions

Click **Shared instructions** beside the Party toggle to edit rules for all newly launched Claude and Codex companions, across projects and worktrees. **Save** applies the text to future launches, including the worktree **+** button. Existing sessions retain their launch instructions. Save an empty editor to remove shared rules from future launches.

The file is `~/.config/waifu/instructions.md` (under `WAIFU_HOME` when configured), outside the installed mod. Saved text survives Herdr restarts, mod updates, and session cleanup. You can also edit that file directly. Concurrent editors refuse to overwrite a changed file and retain your draft. The limit is 32,000 characters; concise rules work best. Character voice and normal project instruction files continue to apply. These rules cover companions started by this launcher, not arbitrary agents started outside it.

The **Quest log** below the conversation shows explicitly reported tasks, with
completed/total and working counts. Click to expand its scrollable checklist.
Claude TodoWrite and TaskCreate/TaskUpdate reports and Codex update_plan results
are supported; failed calls and prose do not create progress. It refreshes with
the party observer (about five seconds), once the session transcript is known.
Sessions without task data show no checklist. Expansion is per companion;
transcripts above 32 MiB are currently omitted to bound polling work.

**Examine** adds clickable file references inside companion replies, including
Markdown link destinations, inline-code paths, and plain `file:line` references.
Click a path to open it, or **Finder** to reveal it. Relative paths resolve in
that companion's worktree. VS Code or Cursor, when installed in Applications,
opens at the requested line; otherwise macOS's default text editor opens the
file and the UI retains the line number. Missing files show an error in the
reference area. Remote companions are not opened as local paths. References
inside fenced code are left literal. Each reply shows up to 30 references in a
scrollable area, with three visible at once.

Each local worktree header has **Rename** for its display name. The label is
shared by companions in that worktree and persists through Herdr restarts;
the folder and Git branch stay unchanged. Save a blank name to reset it.

**Nuke** opens a removal review for a linked Git worktree. It lists the actual
folder, branch, changed/untracked entry count, and affected terminals. Confirm
with **Yes, delete**, or choose **Cancel**; no typing is required. This stops
all Herdr terminals in the worktree (including shells), deletes the folder
including untracked/ignored files, deletes its branch including unmerged
commits, and removes the companions' chat state and panes. The main checkout,
non-Git folders, locked worktrees, and branches checked out elsewhere are
protected. Changed review data requires reviewing again. A shutdown failure
keeps the files; terminals already stopped stay stopped. A branch-cleanup
failure is reported separately after folder removal.

Removal runs independently of the initiating pane. Progress/errors are saved
under `~/.config/waifu/worktree-jobs`; the UI reports the job ID
if polling fails. `waifu worktree-admin status JOB_ID` reads its saved status.

The **+ on a project header** creates a fresh worktree from that project's main
checkout HEAD and launches a random character from the full roster. Folder and
branch names use the character ID plus eight random hex digits, for example
`mina-a7c29e41` and `companion/mina-a7c29e41`. It uses the current companion's
Claude/Codex backend within that project, or the first eligible local companion
when viewing another project. The existing **worktree +** still adds a companion
to that same worktree. Repeated clicks are blocked while a launch is in progress.

Each local companion card has **Dismiss**. It stops just that session and closes
its terminal/chat panes, keeping its worktree, branch, files, and other
companions. Chat is archived under the state directory's `archives/` folder
before active session state is cleared. Dismiss differs from `waifu release`,
which leaves the agent running. A stale card cannot dismiss a replacement
session, and failures are shown in the party header.

### Leaderboard

**Leaderboard** in the Hub's bottom bar ranks companions by completed quests,
most first, with the average effort and payoff of the quests they finished
(over those that carried an estimate; a dash means none did). Ties go to the
higher payoff, then the lower effort. Click a row for the same numbers per
project. A quest counts for the companion who completed it, and stays counted
after its card is dismissed from the board. A quest's worktree is named
`quest-<title words>-<id>`; the Hub and the Party HUD show the title words.

### Broadcast

**Broadcast** in the Hub's bottom bar is a small pop-up: a message field, a
line saying how many companions it reaches, and "show who" to list them with
their project and worktree. Enter sends (Shift+Enter breaks a line), as a
message from you. By default it reaches the top-level companions only, those
nobody on the field spawned; a companion that spawned others is expected to
relay to them. Tick "Everyone" to include the companions spawned by other
companions too. A companion that is working takes the message up in its
turn, as a queued message, and the pop-up lists each recipient's outcome
until the next broadcast. From a shell, `waifu broadcast "text"` does the
same (`--all` for everyone, `--json` for scripts; exit 1 if any send
failed).

### Shared quest board

Every post must specify **effort** and **impact** as 1–5 or `unknown`. Effort is
work required (1 trivial, 5 major); impact is expected benefit (1 small, 5 major).
Cards and details show pixel skull stacks for effort and coin stacks for impact.
Unknown estimates use a single grey icon and pixel question mark. Older quests
without estimates display as unknown.

The **Quest board** above Party collects actionable discoveries for later. It is
shared across projects, with the project and posting character on each card.
Ask an existing companion: “Run `waifu quest help`, then post this to the quest
board.” Newly launched companions already receive these instructions. Subagents
report discoveries to their parent. Local Claude and Codex companions are supported;
accepting quests requires a Git project with an initial commit.

```sh
waifu quest post --title "Repair search pagination" --summary "Page two repeats page one" --effort 2 --impact 4 --details-file /tmp/search-repro.txt
waifu quest list
```

Choose **Assign to** in the quest details dialog (default **Random**), then
**Accept**. This opens a fresh worktree from the main project's committed HEAD
and delivers the task to a new terminal bound to your selected character. Quest worktrees are named
`quest-<title-slug>-<short-id>` (for example, `quest-repair-search-pagination-a1b2c3d4`);
restarts receive a fresh suffix. Dirty changes stay in their existing
checkout. **Go to companion** in the detail dialog focuses
the assigned session. The board displays equal-size cards grouped
and sorted by project, with one, two, or three columns depending on pane width.
Click a card to open a larger overlay with the full summary, details, status, and
actions. Close it with **Close** or Escape. The card grid scrolls; page controls
stay outside the scrolling area. Board collapse preferences survive restarts.
Completed entries have their own view. Failed quests count
as open; an empty or completed-only board displays **No open quests**.

The assigned companion reports completion explicitly, including its outcome and
verification. A finished reply, permission request, or idle turn does not complete
a quest. Deleting its worktree, dismissing/detaching its companion, or exiting the
agent before completion marks it **Failed**. **Restart** creates a fresh attempt
and worktree. Previous work is retained unless you explicitly nuke its worktree.
Completed quests stay completed after their session or worktree is removed.

**Dismiss** removes the board entry only. An already running companion keeps
working; its later reports cannot restore the dismissed entry. Dismissing a quest
that has not yet started prevents delivery of its task.

Board data and collapse preferences live in `quest-board/board.sqlite` under the
companion state directory, outside mod installation and session garbage collection.
Transactions serialize competing posts/accepts. Each attempt has its own identity;
a gated startup binds the session before delivering its initial task. Launch
failures preserve any created worktree. A lost launch response is recovered from
the gate's terminal receipt when possible; a crashed/incomplete launch fails after
three minutes rather than risking duplicate delivery. The UI refreshes roughly
every five seconds; a Herdr IPC outage does not by itself fail active quests.

This board is separate from the per-session **Quest log**, which reflects the
agent's tool-reported checklist. The board holds at most 200 visible entries;
dismiss old entries to make room. Long lists are paginated to bound render work.

A chat window's title bar carries the companion's state (Working, Needs
you, New reply, Finished, Resting), so a folded chat still tells you when
there is something to read.

Drag a floating window by its title, resize it by the corner mark, and fold
it to its title with − (+ unfolds it to the size it had).

While the Hub's tab is not shown, or Herdr is not the active window, the
companions stop walking and the chats stop polling their portraits; the
islands still finish building, and the heartbeats, logs and quest polls keep
running. Everything resumes when you look again.

## Battlefield prototype

The companion pane now opens on the battlefield overview: all projects together,
as separate floating biome islands, with smaller worktree clearings inside.
Worktree area grows with companion count; projects enclose their worktrees with
padding. Deterministic packing keeps terrain still during status updates, and
large maps scroll in both directions rather than shrinking sprites or controls.
Walking character sprites represent live sessions. A sprite glows in its
character's colour under the pointer and while you hold it; a blocked
companion stops wandering, hops in place and wears a red outline until you
answer it. Drag a sprite to reposition it within its worktree.
A companion spawned by another companion (`waifu spawn` from its terminal, or
a quest it posted) is joined to it by a dotted line in the parent's colour,
with a bead running from parent to child, across islands if need be.
Hovering does not highlight or pause companions.
The pencil beside a workspace name opens a compact display-name editor. Enter
or Save applies the name; Escape or clicking outside dismisses the editor.
Click a character to open a floating chat. Multiple chats can stay open: drag a
header to move it, drag the corner mark at its bottom right to resize it, and click × to
close only that chat. Clicking the same character raises the existing chat and
preserves its draft. Chat windows are contained within their battlefield pane.
Chat headers show the companion portrait beside their name.

The bottom bar uses the supplied pixel-art icons to toggle the quest journal,
party/worktree management, Needs you, shared instructions, and prototype settings.
Quest, party, and attention counts appear in adjacent bubbles; tooltips identify
each button. Settings also offers the original chat view;
its Hub button returns to the overview. Sessions, permissions, image paste,
slash commands, and Escape interruption continue through the existing chat code.
Terminal-only interactions open a terminal peek from floating chats. Window positions
and open chats currently last for the lifetime of that pane; they do not persist
through a mod reload or app restart.

Each project has a deterministic biome, with an override under **Settings →
Island biomes** saved across Herdr restarts. All 14 supplied biome packs are
bundled with the mod: forest, volcano, desert, cave, crypt, crystal cavern,
poison swamp, ancient ruins, cyberpunk city, clockwork garden, abyssal seafloor,
ashen cathedral, dreamscape, and flesh garden. Shorelines and rocky undersides
are drawn locally; foliage and small static creatures use the supplied PNGs.
The shared Interstice background combines a dark blue-violet sky, translucent
haze banks, distant floating silhouettes, and sparse motes. Background details
are seeded in fixed world-space cells, so enlarging the map does not rearrange
them. This atmosphere is static and non-interactive.
Foliage uses deterministic horizontal mirrors and a truncated normal scale
variation (mean 1.0, range 0.8–1.2). Mirrored PNGs are generated without
resampling by `node scripts/build-biome-variants.ts`.
Scenery uses authored ground anchors and computed opaque bounds, including
reflected anchors for mirrored art. Placement first establishes two to six
landmarks, then grows compatible accents and ground cover around them. Biomes
use distinct patterns: mineral veins, sparse desert groups, shaded understory,
ruins, groves, thickets, and reefs. Placement targets 65% clustered objects,
20% edge vegetation, and 15% isolated details; clearance can reduce these totals.
Landmarks, medium accents, and small ground cover have distinct sizes. Related
ground cover may overlap its landmark; lower ground cover occupies a foreground
layer. Planning runs in bounded timer slices and caches the finished landscape.
The ground has its own seeded, low-contrast material layer: forest loam and
grass, desert sand and ripples, crystal facets and mineral veins, plus matching
patterns for the other biomes. Smaller patches fit into narrow strips of usable
terrain. Ground details remain visible without foliage and leave room for every
position a companion's labels can reach. Worktree clearings stay plain and lighter.
The four ground paths are prepared incrementally and reused during animation.
Static scenery and atmosphere use retained views, so walking does not rebuild
them. Background polls share results across chat copies and publish only changed
data. See [the performance review](PERFORMANCE.md) for measurements and limits.
`node scripts/check-hub.ts /path/to/herdr-app --terrain-only --keep` builds a
foliage-free forest, desert, and crystal preview for native rendering checks.
Scenery shadows use the remastered assets’ ground anchors and suggested sizes,
with shallow ellipses and biome-matched terrain marks. Ground anchors stay on
the island; canopies and branches may overhang its edge without being clipped.
Companion clearings and controls retain visual clearance. Ceiling fixtures are
imported but excluded from ground planting and receive no ground shadows.
Companion labels paint above every island and sprite. Labels
remain free to follow their sprites beyond clearing edges.
Scenery is non-interactive, stays outside companion clearings, and has no combat
or task semantics. Creature sprites are decorative wildlife for this iteration.
The forest currently shares cave wildlife because its pack has no creature set.

To reimport the supplied art, run `node scripts/import-biomes.ts /path/to/biomes /path/to/enemies`.
The matching `static/enemies` folder supplies the first two creature sprites per
biome. The importer copies PNGs unchanged and writes `biome-assets.js`; the
installed app never reads Downloads.

## Hub and chat tabs

The persistent **Hub** tab is the main overview. Its attention badge
counts companions who need input. **Open in tab** creates or focuses a chat named
`Character · Project`; duplicate character/project pairs add their worktree and
session identity. Floating chats stay available independently. **← Hub**
returns to the hub. These view tabs contain no terminal, so closing them cannot
stop the agent. The tab registry survives restarts; reopening a closed chat
creates a fresh view of the same session.

Existing terminal-plus-companion tabs can be consolidated with **Make this a hub**
on the old overview. Migration verifies session identity, parks its terminal, then
removes only the old companion view. Shell tabs and unrelated panes are preserved.
New companions and accepted quests launch in the background; Go to companion on a
quest opens the assigned chat tab.

### Battlefield walking sprites

The battlefield uses the active roster's four-direction walking sprites, with
status labels moving alongside them. Hover pauses a character and outlines
their silhouette in yellow; click or Enter opens their chat. Only the visible
sprite bounds are interactive, not the labels. Drag a sprite to reposition it:
animation freezes, the sprite lifts above an oval shadow, and leaving its
workspace ellipse automatically drops it safely inside. Movement stays
inside each worktree's area. The scene is a retained view: walking frames do
not rebuild open chat windows.

Original atlases and manifests live in `art/walks/<id>/`. `npm run walks` builds
the transparent display frames and hover silhouettes; `npm run walks -- --check`
verifies them. Source: `Downloads/assets/spritesheet/Characters`. Vesper maps to
`the-archivist`, Ugandan_Knuckles to `ugandan-knuckles`. Unreleased characters
are omitted. Native sprite sizes are preserved relative to one another.

### Finding other companions

`waifu peers` returns a live JSON directory of other companions in the calling
terminal's worktree: character, terminal address, spawn identity, backend and
status. `waifu peers --project` includes sibling worktrees; `--terminal t7`
selects a session for read-only inspection outside its terminal. Legacy
checkouts and symlink/subfolder paths are resolved to their Git worktree root.
Remote terminals are not included in this local directory.

New Claude and Codex companions receive discovery instructions. Existing
Claude companions using our prompt hook also get a fresh, hidden directory
on each user prompt. This uses Claude's documented UserPromptSubmit
`hookSpecificOutput.additionalContext` response. It does not add metadata to
the user's chat bubble. Existing Codex sessions can run `waifu peers` directly;
their launch-time developer instructions are not retroactively replaced.

When a task calls for contacting someone, use `hc send` with their exact
listed terminal address and a quoted message. Claude cross-session aliases
are not companion names. Refresh before messaging rather than guessing or
broadcasting to multiple candidates. Discovery itself sends no messages.

### OpenCode in the Rust app

Install OpenCode 1.x, configure a provider in its terminal (`/connect`), then run:

```sh
waifu spawn opencode --cwd ~/code/your-project
# Optional: choose a model explicitly
waifu spawn opencode --cwd ~/code/your-project -- --model provider/model
```

OpenCode is also available in Settings → Projects and the random harness pool for **+**. It keeps its own default agent, model, provider configuration, and permissions. The companion plugin adds personality, shared instructions, and live peer context for this process only.

Replies, tools, approvals, questions, subagents, and task lists appear in the Rust UI. Escape interrupts; slash commands open the terminal for their results. Pasted PNGs reach vision-capable models as image inputs. Mana uses the last reported context-token count; HP remains unknown because OpenCode does not expose a common provider quota.

The Archive retains public OpenCode companion conversations under the companion state directory's `transcripts/opencode/`, including after dismissal. It does not import unrelated OpenCode sessions from its database. Nothing here changes your global OpenCode config or auto-approves tools. Tested with OpenCode 1.19.5; [plugin API](https://opencode.ai/v1/docs/plugins/).


### Key items (Rust app)

Click **Pin** beside a chat message, or **Key items** above the conversation, to open
that project's inventory. Add notes or file references, edit them, or remove them
with Undo. Check **Give to new companions** for anything that should become context
for future launches in that project. Unchecked items stay in the inventory only.
Drafts and saved items survive closing the panel; saved items survive app restarts
and worktree deletion.

### Rest at the inn (Rust app)

Choose **☾ Rest at the inn** in chat or **☾ Rest** on a Tavern/Party card.
**Resume conversation** refreshes the companion using its exact native session.
**Fresh start with handoff** shows editable conversation excerpts before launching;
changing harnesses uses this path too. The character, worktree, chat history, unsent
draft, and active quest assignments stay together. Let a working companion and its
subagents finish before resting. Rest does not reset provider usage limits.

### Wayfinder (Rust app)

Press **⌘K** (Ctrl+K on other platforms), or click **✧ ⌘K** in the tab bar. Search
companions, projects, worktrees, quests, or actions such as “rest Mina” and “key
items”. Use **↑/↓** to choose, **Enter** to run, and **Escape** or an outside click
to close. Closing returns keyboard focus to the previous field. Nothing runs while
you type; companion names open or focus their existing chat.
