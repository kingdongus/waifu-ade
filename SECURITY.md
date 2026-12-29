# Security

Waifu ADE starts real coding agents (Claude Code, Codex, OpenCode, Antigravity CLI) with access to your
local projects. Use the agents' own permission controls and review their changes before
merging them. A waifu's personality is a prompt, not a security boundary.

## What it assumes

The app and the `waifu` CLI run as you, on your Mac. They protect you from an agent that
makes a mistake or follows a bad instruction it read somewhere, not from a program already
running under your account, which could do the same things directly.

What an agent cannot do on its own:

- Change what every session reads. A new or edited Key Item, and a personal memory unless
  you turned on auto-verify, waits for your approval in the Dispatch Hall.
- Launch a harness with its own options (`waifu spawn … -- <options>`), restart a waifu
  (`waifu rest apply`) or delete a worktree (also a merged one, `waifu clearings remove`). From a
  waifu's terminal these are refused.
- Lock or unlock another waifu. A locked waifu cannot be dismissed, released or stopped for
  a worktree removal until you unlock that waifu.
- Open anything by a link in a chat other than plain folders, documents, source, images
  and media. A link to an app, script, installer or similar opens its folder instead.

## Antigravity CLI

Only the user can run `waifu antigravity setup`. It installs or replaces the
`waifu-ade` plugin in Google's local plugin directory. Its command runs the
`bin/waifu` in the checkout used for setup. Choose a trusted checkout. Companion
instructions, including applicable Key Items and memories, become part of the
Google conversation. As with other harnesses, check these before using a new
provider. The plugin registers no permission decisions. Use the terminal to
approve or decline requests. Remove it with `agy plugin uninstall waifu-ade`.

## Known limits

These are by design or not fixed yet. Weigh them before you point a waifu at a repository
you do not trust.

- **Codex trust.** Starting a Codex waifu in a folder marks that folder trusted in
  `~/.codex/config.toml`, so Codex no longer asks before using the folder's own Codex
  configuration. (Without it, Codex's trust question swallows the waifu's first prompt.)
- **Status lines.** A waifu's Claude Code session shows the status line its project's
  `.claude/settings.json` sets: a cloned repository can run a command of its choosing
  that way.
- **Quests.** A waifu can post a quest, and that waifu or another can accept it. Quests
  require no approval between posting and accepting. The waifu who delegates an attempt
  and her own supervisors can report completion or failure alongside the worker. Posting
  alone grants no such authority. A worker launched from the board has no parent.
- **Routines.** A waifu can create an enabled schedule through `waifu routine create`, including
  schedules that launch a fresh waifu each run. Its instructions require a user request, but
  there is no separate approval gate in the CLI. Review, pause or delete schedules in Routines.
  Creation does not grant integrations or answer harness permission prompts; scheduled work
  retains the target harness's permissions. Direct run launching remains user/app-only.
- **Who is asking.** The CLI tells a waifu from you by `HC_TERMINAL_ID`, the variable
  herdr-core sets in the waifu's terminal, and the lock is a label on that terminal. An agent that
  unsets the variable or rewrites the label gets past those checks: they stop mistakes,
  not an agent set on getting around them.
- **Permission answers.** Your answers to a permission prompt in a chat travel as files in
  the state folder. Another program running as you could write one.
- **The memory gate.** A waifu's Claude Code or OpenCode session may run `waifu gate` without asking: it only
  waits for room in the memory and processor allocations, and lowers the priority of its own shell's
  commands. The command written after it (`waifu gate; <command>`)
  is checked against your permission rules as before. An agent can leave the gate out of a
  command it writes itself in a way the hook does not recognise: the allocation then holds only as
  far as the other gated commands keep to it.
- **Hooks run the checkout.** The installed hooks and helpers run the CLI of the checkout
  `waifu install` was run from. A change there, by you or by an agent working in it,
  changes what every session's hooks do.

## Private data

Do not include credentials, private code, chat transcripts, or unredacted logs in public
issues. Logs, attachments, prompts, Key Items and memories can contain sensitive project
information. Read diagnostics before sharing them. Uninstalling keeps transcripts,
attachments, instructions, worktrees and running agents ([the guide](docs/GUIDE.md) says
where they are).

The optional [Telegram bridge](docs/adr/telegram-dispatch.md) gives one paired private account
the ability to send ordinary prompts to live waifus in explicitly shared projects. Those prompts
can start real work within the session's existing permissions. Protect the account and the bot
token. Telegram bot chats use cloud storage and lack end-to-end encryption. Even with previews
off, notice titles and answers can contain sensitive text. Disconnect in Workshop to remove the
Keychain credential and local routing history. If the token leaked, revoke it with @BotFather.
Desktop chat history and messages already delivered to Telegram remain.

The optional [Signal bridge](docs/adr/signal-dispatch.md) uses a dedicated account. Linking
lets the local signal-cli process receive messages for that entire account. Keep its device
keys under Waifu ADE’s `signal/device` folder private. Pair only from your personal account.
The first direct sender of the single-use command gets access. Confirm the pairing on your
phone before you share any projects. Anyone with access to that account can start work in
shared sessions and receive sensitive answers, even with previews off.

Disconnect in Workshop to clear the local device, routing history and Keychain binding.
Also unlink Waifu ADE under Linked Devices on the dedicated phone. Delivered messages and
normal ADE chat history remain. Both bridges use separate account and project settings.

**Question text and choices** is off by default for both services. Turning it on shares
questions and option descriptions from selected projects, even with notice previews off.
Those messages may include private data. Permission request details stay on the Mac.

## Reporting a vulnerability

Use GitHub's private vulnerability reporting for this repository. If it is unavailable,
open an issue asking for a private channel, without exploit details or secrets.
