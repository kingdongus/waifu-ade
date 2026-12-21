# The `waifu` command line

[Back to the overview](../README.md)

`waifu` starts, lists and stops the sessions that Waifu ADE shows, installs the helpers the app
calls, and is what the agents themselves use to post quests, find each other and report. What
you see and click in the app is in [the field guide](RUST-MANUAL.md); this is the reference for
the command line and for what happens underneath.

## Commands

```sh
waifu spawn claude --cwd DIR             # next free character, isolated Git worktree
waifu spawn codex --cwd DIR --no-worktree # explicitly share this checkout
waifu spawn claude --base release        # new worktree from a branch other than the project's base
waifu spawn codex --character mina       # pick one (see waifu roster)
waifu spawn claude -- --model opus       # args after -- go to the agent
waifu ls                                 # who is where
waifu dismiss t7 SPAWN                   # stop one session; keep its worktree, archive its chat
waifu release t7                         # free a character without stopping its agent
waifu broadcast "text"                   # one message to every top-level waifu (--all: everyone)
waifu run -- pnpm run type-check         # a heavy command, once the memory and processor allocations have room for it
waifu allocation                         # the allocations, what is in use, what runs and waits
waifu clearings ~/code/app               # a project's worktrees: pull request, CI, which may be cleaned up
waifu roster                             # the characters
waifu doctor                             # check the setup
waifu help                               # everything else
```

`spawn` starts the session in herdr-core, in the background: no window or tab is opened, and
the app shows the new waifu on its project's island within a few seconds. Closing a chat in
the app leaves the agent running; `dismiss` (or **Dismiss** in the app) stops it. `release`
only gives the character back, and the agent keeps its voice until it restarts.

## How it works

```
waifu spawn ──> hc run --bg --no-parent {agent + persona + hooks}
                └─> hc label <terminal> companion.character=<id> …

Claude Code hooks (a generated --settings file)    Codex (-c on its command line)
  UserPromptSubmit → your prompt                      notify at turn end → your prompt
  MessageDisplay   → each message, live               + the turn's messages from its
  Stop             → the turn's end                     session file
  PermissionRequest → asked in the app (chat or Dispatch Hall), waits for the answer
        └─> waifu tap → ~/.local/state/waifu/
              messages/<terminal>.jsonl   the chat log (markdown → styled blocks)
              asks/, answers/, alive/     permission questions and answers

Waifu ADE  <── the state directory            the chat logs and questions
           <── herdr-core (terminals, labels) who is live, and their status
           ──> hc send <terminal> "…"         what you type in a chat
           ──> ~/.config/waifu/helpers/*      spawn, dismiss, quests, worktrees
```

- **Agent configuration.** Claude Code gets `--append-system-prompt` and a generated
  `--settings` file with its hooks; Codex gets `-c developer_instructions=...`,
  `-c notify=[...]` and `--no-daemon`; OpenCode gets a plugin for its process. The Claude
  usage collector also installs a global status-line dispatcher, preserving the existing
  command for other sessions.
- **The character lives on the terminal** as a herdr-core label, so it survives app and core
  restarts and goes away with the terminal.
- **The app changes nothing itself.** It reads the state directory and herdr-core, and asks for
  every change through a helper script in `~/.config/waifu/helpers`, which runs this CLI from
  the checkout it was installed from. Keep the checkout in place.
- **State is private:** `~/.local/state/waifu` is mode 700, files 600.
- **Where things live.** Chat logs, spawn records and the quest board are in
  `~/.local/state/waifu` (`COMPANION_STATE_DIR` overrides it). The helpers, shared
  instructions, the app's settings, Key Items, worktree names and pasted images are in
  `~/.config/waifu` (`WAIFU_HOME` overrides it). Agents contact their providers according to
  their own settings. Review logs and screenshots before sharing them.

## The memory and processor allocations

Everything started through Waifu ADE, the sessions and every program they run, shares one memory
allocation: 60% of the Mac's memory unless set otherwise in Workshop → **Memory & processor** (saved as
`memory_percent`, or `memory_gb` for a fixed size, in `~/.config/waifu/app-settings.json`). The Machine
shows what is in use against it and every heavy command that runs, is paused or waits. macOS has no limit for a
tree of processes, so it is kept by measuring and by deciding what may start. There is no daemon:
the commands that wait and run keep to it themselves, and agree through files in
`~/.local/state/waifu/memory/`, so it holds while the app is closed too.

- **Heavy commands wait.** A type-check, a test run, a build or a type-aware lint can need several
  GB at its peak. In Claude Code and OpenCode sessions the hooks put `waifu gate; ` in front of
  such a command: it waits until what is in use, what running commands may still grow by and the
  command's own expected peak fit the allocation. Anywhere else, `waifu run -- <command>` does the
  same. The expected peak is the most that command needed before in the same repository (any of its
  worktrees), else the Node heap cap it sets (`--max-old-space-size`), else 3 GB. With nothing else
  running, a command starts whatever it needs, so the queue never waits for ever.
- **Over the allocation, the newest pauses.** While they run, these commands watch the total. When it
  goes over, or macOS reports memory pressure, the newest one is paused (SIGSTOP: it keeps its memory
  but stops growing) so that the older ones can finish; paused ones go on, oldest first, when there is
  room. Nothing is ended.
- **New waifus wait.** `waifu spawn`, the app's quick-add buttons and quest acceptance wait up to a
  minute for room for another session (1 GB), then refuse with what is in use.
- **What counts.** Footprints, as `top` and Activity Monitor show them (compressed memory included),
  of herdr-core and everything under it, of whatever runs in a companion worktree (also a command
  whose parent has exited), and of the gated commands. A native helper reads them
  (`~/.config/waifu/helpers/companion-process-memory`, built by `waifu install` or on first use);
  without it, resident sizes stand in and read low.
- **Agents know.** Every session's instructions name the allocation and the rule, and
  `waifu allocation` (`--json`) shows it, so an orchestrator can size its fan-out first.

### The processor allocation

The same commands keep to a share of the Mac's cores: 60% unless set otherwise in Workshop →
**Memory & processor** (saved as `cpu_percent`, or `cpu_cores` for a fixed number). macOS cannot
hold a tree of processes to a number of cores, so this too is kept by deciding what may start:

- **Heavy commands wait for cores.** A gated command starts only when the cores it is expected to keep
  busy fit next to what the running gated commands are expected to keep busy (or keep busy now, if
  more) and what the waifus' other processes keep busy. The expected number is what that command kept
  busy at most in its recent runs in the same repository (a lighter run lowers it by a tenth at most),
  else 4. A paused command that would go beyond the processor allocation stays paused. Its memory must fit as well. With nothing else
  running, a command starts whatever it needs.
- **They run at a lower priority.** A gated command runs at nice 10, so your own apps come first when
  the cores are contended (behind `waifu gate`, when a shell — sh, bash, zsh, dash, fish — leads its
  process group, so that an agent itself is never slowed). Nothing is paused or ended for the processor.
- **What counts.** Processor use, of the same processes the memory allocation counts: how much
  processor time each used between two readings, the way the Machine shows it against the
  allocation.

Running sessions get the hooks and instructions when they start again (a rest, a new spawn).

## Worktrees

In a Git repository, `waifu spawn` creates a fresh branch `companion/<character>-<session>` and worktree beside the main checkout, under `.<repo>-companions/`. Each launch gets its own worktree, including repeated launches of the same character. It starts from the project's base and preserves the selected subfolder when that folder exists in that commit.

The base is, by default, the remote's default branch as it is when the worktree is made: the branch `origin/HEAD` names is fetched from `origin` (or the only remote), that one branch, waiting at most five seconds. Where the clone has no `origin/HEAD` or its branch is gone, the remote is asked for its default branch and the answer is recorded as `git remote set-head` would. A remote that cannot be fetched from (offline, or credentials that would need a prompt) leaves the last fetched copy, with a warning. A repository without a remote uses its local `main` (or `init.defaultBranch`, or `master`); one with none of these starts from the selected checkout, with a warning. Local commits that the remote branch lacks are not in the new worktree; the launch says how many. A launch from inside a worktree (a waifu running `waifu spawn`) likewise says how many of that worktree's commits the base lacks; `--base head` starts from there. The new branch has no upstream, so `git pull` in it does not pull the base in.

Workshop → **Projects & biomes** changes this in general (**Remote default branch** or **Current checkout**, which is the selected checkout's HEAD) and for each project, where a branch can also be named: `release` means the remote's `release` when there is one and the local one otherwise, `upstream/release` names a remote, `refs/heads/release` the local branch only. A named base that exists nowhere fails the launch. `--base default|head|BRANCH` on `waifu spawn` overrides the settings for one launch. Uncommitted and ignored files (including dependencies and local configuration) are not copied. An empty repository needs an initial commit, or `--no-worktree`. A checkout whose repository is flagged bare (`core.bare`) counts as its project too; a bare repository without a checkout is treated as a plain folder.

Use `--no-worktree` to intentionally work in the supplied folder. Non-Git folders continue to run in place. Existing sessions stay where they are. Release and failed launches retain worktrees and branches so work is not lost; review/merge and remove them with Git when ready. There is no automatic merge or dependency installation.

Give a new worktree a task name with `waifu spawn claude --character soleil --worktree-name chat-polish` (also works with Codex). This creates the folder `chat-polish` and branch `companion/chat-polish`; the app shows both. Names accept 1–63 lowercase letters, digits and hyphens, beginning with a letter or digit. An occupied name is rejected rather than reusing another waifu’s worktree. Omit the option for the automatic character/session name. This option names new worktrees; it does not rename existing sessions.

To add a waifu to an existing worktree, run `waifu spawn claude --character mina --cwd /path/to/worktree --no-worktree` (or use `codex`). From inside that worktree, omit `--cwd`. This shares the existing branch and files, and the app shows the waifus together in that clearing. `waifu add <terminal>` adds a random one to the worktree of the waifu in that terminal, and `waifu project-add <terminal> <spawn>` starts one in a new worktree of that waifu's project.

Every path that picks a character for you (`waifu spawn` without `--character`, `waifu add`, `waifu project-add`, a quest accepted as Random) picks the same way: at random among characters nobody plays anywhere; failing that, among those absent from the project; failing that, among those absent from the worktree; only then from the whole roster. `--character <id>` is the one way to name a character.

Use `--no-worktree` to intentionally work in the supplied folder. Non-Git folders continue to run in place. Existing sessions stay where they are. Release and failed launches retain worktrees and branches so work is not lost; review, merge and remove them with Git, or remove one with its waifus from the app (the ☢ on a worktree). There is no automatic merge or dependency installation.

Removing a worktree from the app stops every terminal in it, deletes the folder including untracked and ignored files, and deletes its branch including unmerged commits. The main checkout, non-Git folders, locked worktrees and branches checked out elsewhere are protected. It runs as a job of its own; progress and errors are saved under `~/.config/waifu/worktree-jobs`, and `waifu worktree-admin status JOB_ID` reads them.

### Pull requests and cleanup

Each clearing's pill shows its branch's pull request: its number, and for an open one its checks (✓ passed, ✗ failed, … running); a merged or closed one says so. A click opens it on GitHub. The app asks GitHub's CLI (`gh`, signed in) once a project every two minutes at most, without it there is no pull request information.

A worktree under `.<repo>-companions/` may be cleaned up when everything in it is merged (its pull request was merged into the default branch with its last commit in it, or every commit is on the default branch as last fetched), nothing in it is changed or untracked, its history holds no commit that no branch has (work left behind by a reset), no waifu works there, Git has not locked it, and it does not have the default branch, `main` or `master` checked out. Files Git ignores there (dependencies, build output, local settings such as `.env`) go with the folder. A project with such worktrees shows "N merged · clean up" by its title; it opens a review of them, each ticked, with why it may go and its last commit, and a line on why the others stay. Removing deletes each chosen folder and its local branch; the branch on GitHub and the pull request stay. Each one is checked again just before it goes, and one whose commit changed or that is no longer safe to lose is kept, with the reason. `waifu clearings <project>` prints the same review; `waifu clearings remove <project> <worktree> <commit>` removes one, and is refused from a waifu's terminal.

## Routines

A routine delivers a prompt on a schedule. In **Routines** choose **Existing waifu** to queue it for a specific local session, or **New waifu each run** to launch a fresh session in an isolated worktree. For a new waifu, select an imported project from the searchable dropdown, then a named character or **Random waifu**. Projects already used by saved routines remain selectable even when their island has no active session. Launches use the normal enabled harness/model preferences. It skips an occurrence while an earlier run remains active. Existing-waifu routines skip when their selected session is gone; they never silently target a replacement. An explicit Rest (at the Inn, on picked waifus, after a restart, or `waifu rest apply`) retargets the schedule to the replacement. Older character/project routines remain supported, but require an unambiguous live recipient.

Choose **Simple** for hour and minute dropdowns (24-hour clock) and weekday buttons, or **Cron** for a **five-field cron expression** (`minute hour day-of-month month weekday`). Switching modes preserves each mode's draft; only the selected mode is saved as the active schedule. Examples: `*/15 9-17 * * MON-FRI`, `0 9,17 * * *`, `30 8 1 * *`. Lists, inclusive ranges, steps, month/weekday names and `@hourly`, `@daily`, `@weekly`, `@monthly`, `@yearly` are supported. Sunday is 0 or 7. When both day-of-month and weekday are restricted, either matches. Cron hides and ignores the weekday buttons. No seconds, command field, `@reboot`, or Quartz `L/W/#` extensions. Cron uses the Mac's local timezone, skips nonexistent spring-forward times, and treats both occurrences of a repeated fall-back minute as distinct. Next occurrences are searched up to eight years ahead.

The app checks every thirty seconds while open. On reopening it considers only the latest missed occurrence, never an entire backlog. **Pause today**, **Turn off**, and schedule changes prevent replay of earlier occurrences. Routines live in `~/.config/waifu/routines.json`.

You can ask a waifu: **“Create a routine to check Slack every 15 minutes.”** It can create the schedule through the CLI; Slack access must already be configured in that session's harness. The routine does not install an integration or grant access. By default it targets the requesting session, preserving its available tools. New sessions receive these instructions automatically; existing sessions can discover the command with `waifu routine help`.

```sh
waifu routine create '{"name":"Check Slack","text":"Check the requested Slack channels and summarize new actionable messages. If access is unavailable, report failure.","cron":"*/15 * * * *","target":"self","key":"slack-check"}'
waifu routine create --file routine.json
```

Required fields are `name`, `text`, and either `cron` or `at` (`HH:MM`). With `at`, optional `days` is an array such as `["Mon","Wed","Fri"]`, defaulting to weekdays. `target` is `self` (default), an exact local terminal ID from `waifu peers`, or `new`. For `new`, `project` defaults to the caller's project (required outside a waifu session); optional `character` selects a roster character, otherwise a random waifu. A stable `key` makes repeated identical requests within a project return the existing routine without resetting it; different input with the same key is rejected. Check `waifu routine list` before creating duplicates. Creation schedules future work, not an immediate run. Edit, pause and delete in the app. Like quests, routine creation has no separate approval gate; waifus are instructed to create schedules only at your request.

The app and CLI serialize schedule changes through `routine-settings.sqlite3`. Restart older ADE builds before combining CLI creation with in-app edits; the updated app participates in this lock. Existing schedules need no migration.

Each occurrence is claimed durably before dispatch. **History** shows the newest fifty runs, including their original prompt/target snapshot in storage, assignment, delivery state and result note. Removing a routine or session does not remove its history. Waifus and users can read all history through:

```sh
waifu routine list
waifu routine history [ROUTINE_ID]          # newest 100; omit ID for all routines
waifu routine history ROUTINE_ID --before TIMESTAMP
waifu routine get RUN_ID                    # full original input and result
```

The assigned waifu runs `waifu routine start RUN_ID`, then `waifu routine complete RUN_ID --note-file FILE` or `waifu routine fail RUN_ID --note-file FILE`. Completion is explicit, not inferred from an idle turn. Only the exact assigned session can report; an Inn restart transfers its active assignments. Delivery failures, missing sessions and interrupted dispatches remain recorded. An uncertain launch is not automatically repeated. Runs without an explicit result stay active while their session exists, preventing overlapping new-waifu runs. History lives in `<WAIFU_HOME>/routine-history.sqlite3` and is not garbage-collected with session state.

## Handoffs at the Inn

**Fresh start with handoff** builds an editable packet containing the recorded objective and quest criteria, active routine assignments, branch/HEAD and changed paths, cached PR/CI state, recorded validation commands, applicable Key Item references, pending queue context and recent conversation excerpts. Review its remaining-work/decisions section before handing it over. Tool records are labeled evidence: they do not prove a check passed at the current commit. Cached PR checks name the PR commit and whether it matches HEAD.

Unsent messages and drafts remain unsent; including their context does not execute them. Git/context changes invalidate the preview before the old session is stopped. **Rebuild handoff** refreshes the snapshot and replaces edits in the handoff field. Exact conversation resume remains available for the same harness. The handoff is bounded to 20,000 characters, with truncation marked and original sources retained.

A Rest moves everything that names the old session to the new one: existing-waifu routines, active routine runs, quests it is doing, the waifus it spawned and the quests it posted. The old terminal is marked as replaced, so it is never offered for resuming; its scrollback stays in herdr-core. A conversation already open in a live waifu is not resumed a second time: resuming or dismissing such a stopped session from the restart offer settles it with that waifu instead (`waifu rest settle`), moving the same links to her, when she works in the same folder.

## After a restart

When the Mac or herdr-core restarts, every session stops. On the next launch the Hub lists the waifus that stopped this way and are not back yet, and offers **Resume** (each starts again in its worktree on its own conversation, as Rest does), **Dismiss…** or **Not now**. Nothing restarts until you choose, and each resume waits for room in the memory allocation. A waifu that never took a turn has no conversation to resume: once a Resume finds that, the offer keeps her with **Hand off** (the Inn, to start her afresh from a handoff). Locked waifus are left out of **Dismiss**.

## Quests

Every post must specify **effort** and **impact** as 1–5 or `unknown`. Effort is
work required (1 trivial, 5 major); impact is expected benefit (1 small, 5 major).
Cards and details show pixel skull stacks for effort and coin stacks for impact.
Unknown estimates use a single grey icon and pixel question mark. Older quests
without estimates display as unknown.

```sh
waifu quest post --title "Repair search pagination" --summary "Page two repeats page one" --effort 2 --impact 4 --details-file /tmp/search-repro.txt
waifu quest list
waifu quest help
```

Newly launched waifus are told how to post; ask an existing one to run `waifu quest help`
first. Accepting a quest (in the app's Quest Board) opens a fresh worktree at the project's
base, named `quest-<title-slug>-<short-id>`, and delivers the task to a new session of the
character you chose. Accepting requires a Git project with an initial commit.

The assigned companion reports completion explicitly, with a completion note: what
changed, how it was verified, what is left open (`waifu quest complete QUEST ATTEMPT
--note-file FILE [--url PULL_REQUEST_URL]`). The note is kept with the quest and sent
to you as a notice, as is the reason of a quest reported failed. A finished reply, permission request, or idle turn does not complete
a quest. Deleting its worktree, dismissing/detaching its companion, or exiting the
agent before completion marks it **Failed**. **Restart** creates a fresh attempt
and worktree. Previous work is retained unless you explicitly nuke its worktree.
Completed quests stay completed after their session or worktree is removed.

Board data and collapse preferences live in `quest-board/board.sqlite` under the
state directory, outside session garbage collection.
Transactions serialize competing posts/accepts. Each attempt has its own identity;
a gated startup binds the session before delivering its initial task. Launch
failures preserve any created worktree. A lost launch response is recovered from
the gate's terminal receipt when possible; a crashed/incomplete launch fails after
three minutes rather than risking duplicate delivery. The UI refreshes roughly
every five seconds; a herdr-core outage does not by itself fail active quests.

## Finding and messaging each other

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

## Health and mana

**HP** drains as the provider’s reported session allowance is used; **MP** drains as the conversation fills its context window and refills after compaction is reported. In the app, hover the meters for exact percentages, context capacity, the allowance window, reset time and last-report time. These are measured values, not counts of messages or an estimate from money spent. Account allowance is shared across provider sessions; some plans report only a weekly window, which the tooltip identifies.

Claude supplies usage through its status line. Install registers a small shell dispatcher in the watched `~/.claude/settings.json` (no Node process per report) so existing companions can report without restarting. It collects only for registered Claude companion terminals; other sessions simply run the original status line. The original command receives unchanged input and its output is preserved, with its configuration saved in the companion state directory. Existing per-session wrappers continue to work. Reports arrive after assistant messages, compaction, and a 30-second idle refresh (or the existing refresh interval). The app polls reports about every 5–6 seconds. Codex usage is read from the matched root session’s latest token-count records (not cumulative token spend or child transcripts), after its first reply can identify the session.

Grey hearts and `?` mean unknown, never full or empty by assumption. Health reports older than 30 minutes stay visible with an `old` label and timestamp in the tooltip; after their reset time they become unknown until refreshed. Context remains the last reported measurement. No private account endpoints or credentials are needed. Sources: [Claude status-line data](https://code.claude.com/docs/en/statusline), [Codex rate-limit and token-usage protocol](https://learn.chatgpt.com/docs/app-server).

## Shared instructions

`~/.config/waifu/instructions.md` holds rules for every newly launched waifu, across projects
and worktrees. Edit it in the app or directly. Existing sessions keep the instructions they
were launched with. The limit is 32,000 characters. Character voice and a project's own
instruction files continue to apply.

## OpenCode

Install OpenCode 1.x, configure a provider in its terminal (`/connect`), then run:

```sh
waifu spawn opencode --cwd ~/code/your-project
# Optional: choose a model explicitly
waifu spawn opencode --cwd ~/code/your-project -- --model provider/model
```

OpenCode is also available in Workshop → Projects and the random harness pool for **+**. It keeps its own default agent, model, provider configuration, and permissions. The companion plugin adds personality, shared instructions, and live peer context for this process only.

Replies, tools, approvals, questions, subagents, and task lists appear in the app. Escape interrupts; slash commands open the terminal for their results. Pasted PNGs reach vision-capable models as image inputs. Mana uses the last reported context-token count; HP remains unknown because OpenCode does not expose a common provider quota.

The Archive retains public OpenCode companion conversations under the companion state directory's `transcripts/opencode/`, including after dismissal. It does not import unrelated OpenCode sessions from its database. Nothing here changes your global OpenCode config or auto-approves tools. Tested with OpenCode 1.19.5; [plugin API](https://opencode.ai/v1/docs/plugins/).

## Antigravity CLI

This experimental integration uses Google's [Antigravity CLI](https://antigravity.google/docs/getting-started/?tab=cli) (`agy` 1.6.1). Install it and Waifu ADE, then run these commands from your own terminal.

```sh
agy login
waifu antigravity setup
waifu spawn antigravity --cwd ~/code/your-project
```

Setup installs a local `waifu-ade` [plugin](https://antigravity.google/docs/build-plugins/). Run setup again if you move the checkout. To remove the plugin, run `agy plugin uninstall waifu-ade`. The plugin connects only to a matching Waifu ADE terminal and spawn. Its hooks inject the character and applicable instructions into the Google conversation. Public prompts and replies are kept in the Archive under `transcripts/antigravity/` in the companion state folder.

Choose Antigravity in Workshop → Projects or pin it to a character in Workshop → Waifus. Once signed in with the plugin enabled, it's eligible for random selection. Turn off its switch to exclude it. Choose a model variant from `agy models` or keep the CLI default. Rest at the Inn resumes by conversation ID after the first turn.

Use the embedded terminal for permissions and questions. If a turn stays busy, check there first. Escape interrupts the current stream. The Hub tracks turns, while provider quota, context usage and individual subagents are unavailable. Use `/credits` inside Antigravity to check credit usage.

## Custom portraits

Your own portraits: a folder with one subfolder per character holding `idle.png`,
`working.png`, `blocked.png`, `done.png`, `error.png`, plus optional `talk.png` (mouth open,
flaps while a reply types) and `blink.png`.

```sh
waifu art import ~/Desktop/portraits --dry-run   # check first
waifu art import ~/Desktop/portraits
```

Pixel art at any native size (or saved upscaled) is scaled with hard edges; smooth
illustrations (512 px or more) are resampled. All of a character's files need the same canvas.
Details: [art/portraits/README.md](../art/portraits/README.md). A new character: add them to
the roster in `src/roster/`, then either portraits as above or a procedural look in
`art/looks.ts`; then `npm run sprites`, which rebuilds the portraits and
`app/assets/roster.json`, and `npm run walks` for the walking frames.

## Updating

```sh
git pull
./install.sh                              # the helpers, and stored messages re-rendered
cd app && cargo build --release -p companions
```

Then restart the app. Running agents keep the persona and hooks they were started with:
dismiss and start them again to give them new ones.

## Uninstalling

```sh
waifu uninstall                # removes the ~/.local/bin link
rm -rf ~/.config/waifu         # helpers, settings, Key Items, pasted images
rm -rf ~/.local/state/waifu    # the chat logs and the quest board
```

Uninstall does not delete Git worktrees or stop running agents: dismiss them first. The Claude
usage collector installs a status-line dispatcher in `~/.claude/settings.json`, preserving the
existing command; uninstall leaves that dispatcher in place.

## Troubleshooting

- **`waifu doctor`** first: Node, herdr-core and whether it answers, agent versions, the state
  folder.
- **No messages in the chat.** Check `~/.local/state/waifu/tap.log` (hook errors land there).
  Agents started before an update don't have the newer hooks: start them again. For Claude's
  per-message hook, `touch ~/.local/state/waifu/spool/TRACE` logs every call to
  `spool/trace.log`; remove `TRACE` when done.
- **Permission prompt stuck?** It can't stay stuck: with no answer in 5 minutes (or if the chat
  closes) Claude asks in its terminal. "Answer in terminal" does the same at once.
- **Codex asks whether to trust the folder.** Spawning a Codex companion
  saves the project as trusted in Codex's `config.toml` (under `~/.codex`, or
  `$CODEX_HOME`) first, because the Enter that sends the first prompt would
  answer that dialog instead and the message would be lost. A folder you
  already marked untrusted stays so; then answer in its terminal. To undo,
  remove the project's `[projects."…"]` entry from that file.
- **A character stays taken after its agent exited.** herdr-core keeps the shell open;
  `waifu release <terminal>` frees the character.

A Codex session is started with `check_for_update_on_startup=false`: Codex's "Update available" menu
opens before its composer, and the first prompt sent to the session would choose "Update now" in it,
after which Codex updates itself and exits. Update Codex outside a session (`brew upgrade --cask codex`).

## Develop

See [`AGENTS.md`](../AGENTS.md) for the layout, the commands and the rules.

```sh
npm ci
npm run check            # typecheck, formatting, tests
npm run check:assets     # generated portraits, roster.json, walks and biome mirrors are current
node scripts/persona-regression.ts --baseline               # Claude: same actions with and without persona
node scripts/persona-regression.ts --agent codex --baseline # the same for Codex (both cost tokens)
```

## Limits

- One machine: hooks write state where the agent runs, so agents on remote
  herdr-core machines get a character but no chat yet.
- Codex messages arrive at the end of a turn, and its permission prompts stay
  in the terminal, which the chat opens when approval is needed. This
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
