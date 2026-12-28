# The Hearth field guide

## Getting started

Each waifu is a real Claude Code, Codex, OpenCode, or Antigravity CLI terminal session. Its portrait, speech and island are a view of that session. Choose a project in Workshop → Projects & biomes → Manage projects… to start a waifu, or use `waifu spawn claude --cwd DIR` from a shell.

A project becomes an island. Its Git worktrees are separate clearings. The **+** beside a project starts a new worktree; **+** beside a worktree adds a waifu there. These quick-add buttons choose an enabled, available harness at random unless the selected waifu has an active launch override. The project form lets you choose one explicitly.

Click a waifu to open their chat. **Shift+click** picks a waifu instead (again to put it back), and **Shift+drag** on the ground draws a box that picks every waifu in it; a gold ring marks the picked ones. A bar then offers what can be done to all of them at once: a message to each (as the Signal Bell sends it), **Rest…** (each starts again in its worktree and goes on with its conversation; one with nothing to resume is named and left for the Inn), and **Dismiss…** (ends their sessions, keeps worktrees and chats; locked ones are kept). Both ask first. **Clear** lets the picked waifus go, and so does Escape while no window is open over the Hub. Once a rest starts the picked waifus are let go, so that nothing else is done to them meanwhile; waifus on another machine cannot be picked. Closing a chat leaves the waifu working. **Dismiss** in Party stops that waifu; the radiation icon on a worktree offers deletion with confirmation. Once confirmed, the window closes and the removal runs in the background, several at a time if you start more: a toast says when each is done, and one that failed says why in a toast that stays until you close it.

Press **⌘Q**, or choose **Waifu ADE → Quit Waifu ADE** in the macOS menu bar, to quit the app. Agent sessions keep running in herdr-core; reopening the app reconnects to them.

The bottom toolbar remains available alongside the Hearth's buildings. Its compact stone artwork, centered layout, narrow-window scrolling, and keyboard controls are documented in [HEARTH_TOOLBAR.md](HEARTH_TOOLBAR.md). The Tavern opens Party, the Quest Board opens available work, the Archive opens saved conversations, and the Workshop opens settings. The Journal retains all quest states.

The Hearth is a ruined sanctuary with a fractured arch, layered stone terraces and a Beacon that responds to working waifus. Hover or focus a building to see its action. The buildings carry no counts; the toolbar does.

## Harnesses and chat

Click **+** after the last tab to open a plain terminal using your configured shell.
It starts in `~/Developer` if that directory exists, otherwise in your home directory.
Terminal tabs return after an app restart by reattaching to the same session. Closing
a tab detaches its view; use `exit` in the shell to end the session.

Workshop → **Waifus** chooses which installed harnesses participate in random UI spawns, and in quests: a waifu taking a quest is started on a harness chosen the same way (her own choice if it is enabled, else one of the enabled harnesses at random), whatever harness the waifu who posted the quest ran on. Each harness has a model selector and remembers effort separately for each model. Harness/model defaults leave that choice to the harness. Codex, OpenCode and Antigravity choices come from their local catalogs. Custom model IDs can be added with Enter. These settings apply to new sessions. Explicit CLI model arguments take precedence.


For **Antigravity CLI**, install Google's `agy`, then run `agy login` and `waifu antigravity setup` from your own terminal. The plugin connects each waifu to its conversation. Use the embedded terminal for approvals, questions and `/credits`. Antigravity model IDs can include an effort level. HP, MP and token costs are unavailable.

The chat header shows **Claude**, **Codex**, **OpenCode**, or **Antigravity**. Each harness keeps its own authentication, model, commands and permission rules. One rule is set for an OpenCode waifu at launch: she may touch her project's folder and its worktrees (`.<project>-companions`) without being asked, since she works across them; any other path outside her own folder is still asked for. A rule of your own for `external_directory` in OpenCode's config comes first.

**Control+Tab** and **Control+Shift+Tab** (or **⌘⇧]** and **⌘⇧[**) go to the next and the previous tab. Type a message and press **Enter** to send it. A message sent while the waifu works waits in a queue above the field and is sent when the turn ends, one message for each turn; a turn can be long (a waifu watching CI works until it finishes), so the queue's heading says how long the turn has run, **Send now** sends a message at once, **Edit** takes it back into the field and **×** removes it. While a reply is due, and while the turn goes on after a message written in the middle of it, a row under the chat says the waifu is busy. It starts at **Thinking…** and escalates the longer the turn runs, through twenty texts up to **BEYOND WORK. BEYOND TIME. BEYOND…** after an hour; every second text its letters move more wildly, the ring round the portrait hurries, and late in a long turn the portrait shakes and steams. With reduced motion the texts still change and nothing moves. Stopping the waifu pauses the queue until you send something or choose **Send queued**. The queue outlasts its chat and the app: a chat closed with messages queued still sends them when the waifu is at rest, and opening it again shows the same queue; after a quit, the queues of sessions still running are taken up when the app starts, paused ones still paused. A queue is for the session it was written for: when another session takes the terminal (the waifu rested, or another was started there), the queue pauses and says why, and nothing is sent until you choose **Send queued**. **Shift+Enter** inserts a line break. **Escape** dismisses slash suggestions first, then interrupts a working waifu; in a chat window (not a tab) with nothing to interrupt, an empty field and nothing queued, it closes the window. In an empty input, **Up/Down** browse your previous prompts; **Option+Up/Down** also work while editing a draft.

Type `/` for harness-specific suggestions. **Up/Down** choose, **Tab** completes, and **Enter** sends. Your **snippets** come first in that list, in every harness alike: a saved prompt whose blanks are written in braces (`Review PR {pr} against {base}`). Choosing one writes its text into the field with its first blank selected; **Tab** goes on to the next blank, and **Enter** with a blank left says so once (again sends it as it is). `/review-pr 3214 main` and **Enter** fills the blanks in order (the last takes all the words left) and sends it at once. Snippets are made, changed and deleted in Workshop → **Snippets** (saved in `~/.config/waifu/snippets.json`); **{ }** beside a message of yours (next to its copy button) opens that form with the message as the text, for you to name it. A name is lowercase letters and hyphens, and never one of a harness's own commands; a command typed in full is sent as it is, though a snippet's name begins the same way. Words typed after a snippet without blanks follow its text. Terminal commands such as `/usage` open the actual terminal. **Terminal ↗** also opens it directly.

Terminal mode supports mouse-wheel and trackpad scrollback. Mouse-aware terminal programs receive wheel events for their own history; hold **Shift** while scrolling to use local scrollback instead. **Shift+Page Up/Down** pages through local history, and **Shift+Home/End** jumps to its start or the live prompt. Taking control requests the last 2,000 history lines again.

Select text to copy, or right-click a message for its copy action. Code blocks have their own copy button. Double-click a message for its tool breakdown. On macOS, paste a copied image into the chat input to attach it.

In a local waifu's chat, pasted text over 8,000 characters or 100 lines is saved as a private `.txt` file in `~/.config/waifu/attachments/companion`. A short reference replaces the paste at the cursor; the waifu reads that file when you send the message. The file preserves the complete text and stays available for drafts, queued messages and later replies. Delete the reference from the draft to leave it out. Short pastes and pastes to remote sessions remain inline. If saving fails, the draft and clipboard stay unchanged and the chat shows the error.

**Notifications** that popped up are kept for eight hours behind the ✉ button in the tab bar, newest first, with the full text of a waifu's notice; the button counts what came since you last opened it, and a waifu's notification opens her chat while she is still there. Older ones are removed once an hour.

In a chat, text you mark with the mouse is copied at once, in the terminal too. A click on a link opens it; a right-click copies where it goes. The Archive's saved sessions work the same way: text marked with the mouse there is copied as the button comes up. The Archive works from the keyboard too. It opens with the keyboard on the open session in its list. **Up/Down** move through the sessions, and **Up** from the first goes to the **Waifus**/**All sessions** buttons, then to the search field. **Enter** opens a session and puts the keyboard in its log; **Right** and **Left** go between the list and the log. In the log, **Up/Down** step from entry to entry, marked by a bar on the left, and read through an entry taller than the log before leaving it. **Page Up/Page Down** (or **Space**) scroll by a page, **Home/End** go to the first entry and the newest, **Enter** opens or closes a group of tool calls, and **⌘C** copies the entry as it was written. **Escape** goes back to the list. **⌘F** goes to the log's find field and **/** to the session search; **Down** or **Escape** leaves either again. The other panels work from the keyboard as well. The arrow keys go to the nearest control on that side, and what they land on scrolls into view. The Party, the Waifudex, the Bestiary, the Machine and the Inn open with the keyboard on their first waifu, creature or row, or on Rest. **Down** goes from a panel's search field to its first control and **Up** from the top back to it; in the Quest journal, **Up** goes on to the tabs, where **Left/Right** choose one. **Enter** or **Space** acts on what the keyboard is on, once. In the Workshop, a switch turns over with **Enter** or **Space**, a slider moves a step with **Left/Right**, and **Page Up/Page Down** scroll the page. The Workshop's dropdowns and other panels' checkboxes are reached with **Tab**.

With a waifu's terminal open in the chat, **Shift+Escape** folds it and puts the keyboard back in the message field; a plain **Escape** goes to the session, which uses it to go back in its menus or to interrupt.

**Tabs** are put in order by dragging one onto another. The pin on a tab puts it in front of the others, after the Hub, drawn as its sign and its pin alone; click the pin again to unpin. Pinned tabs keep their order among themselves, are restored pinned, and are not closed by ⌘W or a chat's ×: unpin one first.

A waifu's chat in a tab of its own uses the tab's right side. Her **Memories** and her project's **Key Items** open there beside her chat (one at a time: one takes the other's place); the same button or the × closes them. A waifu who has spawned other waifus has them there otherwise: one row each, joined to her chat by the Hub's dotted lineage lines. Choosing a row shows that waifu's chat beside hers, as wide as hers; **← Spawned by …** goes back to the rows, and her chat's ⧉ gives her a tab of her own.

The **Quest Board**, the **Dispatch Hall** and **The Machine** can each fill a tab of their own: the ⧉ button in the window's title bar moves the panel there (or "… in a tab" in the command palette). While a panel is in a tab, its toolbar icon brings that tab to the front; close the tab to have it as a window again. The Dispatch Hall's tab keeps the right side of the window for a chat: choosing a row shows that waifu's chat there at once, and **Open terminal** her terminal; its ⧉ gives it a tab of its own and × takes it away again. The Quest Board's tab shows the quest chosen on it on its right side, as its window would. Such tabs are restored with the others when the app starts.

The **Dispatch Hall** is a review queue. Its **Review queue** holds what you act on: permission requests and questions, blockers, submissions to decide, sessions in error, opened pull requests and quest results. Its **Log** holds reports that need no action. A waifu waiting for approval or clarification appears in **Dispatch Hall**. A permission request can be answered there: the Hall shows the whole request as the harness sent it, with **Allow**, **Always allow** (with the rules it would add), **Deny** and **Answer in terminal**. A request too long to show whole cannot be allowed in the app; answer it in the terminal. Questions and Codex's requests are answered in the chat or the terminal. Requests reach the app whenever it runs, whether or not the session's chat is open; with the app closed, the harness asks in its terminal. Each signal is a row: who, where, what about, and for a notice or a request how long ago. Under a signal, a row of icons acts on its source (open its terminal, open its chat, locate it, open a linked report, clear the signal); pointing at one names it. The same icons stand for these actions everywhere: on party cards (the moon rests a waifu), in a chat, in the tab bar, and in the Hall of Legends and the Waifudex. Decisions (Allow, Deny, Approve, Reject) and Dismiss, which ends the session, stay as words. A notice is cleared with the ✕ on its row or the ✕ in its detail; **Clear all** above the Log clears every report it shows (with a project or a search chosen, only those). Inspecting or clearing a signal never approves a tool. An old signal cannot act on a replacement session that reused its terminal ID.

The Dispatch Hall works from the keyboard alone. It opens with its first signal chosen. **Up/Down** move between signals and between the rows of an open signal's buttons; **Left/Right** move along a row and, at its end, between the project rail, the signals and the open signal, coming back to where you last were in each. **Enter** opens a signal with the keyboard on what confirms it: Allow for a request (Answer in terminal when it cannot be allowed here, never Deny), Approve for a submission, Clear for a report. A decision made with Enter opens the next signal the same way; an Enter held down, or pressed within a moment of that, is not taken. **Escape** closes the open signal and puts the keyboard back on its row; again, it closes the Hall. **Up** from the first signal, or **/**, goes to the search field, and **Down** comes back. A click never moves on to another signal by itself.

What a waifu submits for your decision appears in the Review queue too, and stays until you decide: a change to the Key Items library, or a personal memory awaiting verification. The entry shows what is to be decided, read from the submission itself. **Approve** applies exactly that; **Reject** discards it. Until you approve, no session receives it. Answering the waifu in its chat does not decide a submission.

### Dispatch Hall on Telegram

Keep Waifu ADE open on an awake Mac. In Telegram, send **/newbot** to **@BotFather** and make a bot just for this Mac. Paste the token in **Workshop → Telegram** and connect. Clear your clipboard. Send the displayed **/start** command to your new bot in a private chat within five minutes. Check the paired account in Workshop and turn on the projects you want to share.

**/pending** lists waiting signals. **/waifus** lists shared live sessions. Reply directly to a notice, a waifu card or an answer to send an ordinary message to that session. A busy waifu gets it in her queue. Only the final answer to that turn comes back. Turn on **Question text and choices** under **Also send** to read questions and their numbered options. Answer questions, approve permissions and review submissions on your Mac.

Telegram stores project and clearing names, notices, messages and answers in its cloud. Notice previews, pull requests and completion reports are optional. Answers can include private details even when previews are off. Pause to stop the bridge and cancel waiting Telegram messages. Work already started continues. Disconnect to forget the bot on this Mac. Telegram keeps its own chat history.

### Dispatch Hall on Signal

Use two Signal accounts. Your personal phone receives alerts and sends replies. A separate account on another phone sends the alerts. The Mac links to that dedicated account and can receive its conversations. Keep Waifu ADE running on an awake Mac.

1. Install the unofficial [signal-cli helper](https://formulae.brew.sh/formula/signal-cli) in Terminal with `brew install signal-cli`. Keep it current with `brew upgrade signal-cli`.
2. In **Workshop → Signal**, choose **Link Signal device**. On the **dedicated** phone, open **Signal → Settings → Linked Devices**, [link a device](https://support.signal.org/hc/en-us/articles/360007320551-Linked-Devices), scan the QR code and confirm. Skip history transfer if offered.
3. From your **personal** account, send the displayed `/pair CODE` directly to the dedicated account within five minutes. Keep the code private and clear the clipboard if you copied it. Wait for confirmation on your personal phone. If the Mac shows a pairing you did not receive, disconnect before sharing anything.
4. Choose projects in **Workshop → Signal**. Send **/waifus** to the dedicated account. Reply directly to a card with a short message and wait for the queue confirmation and answer. Use **/pending** to see who needs attention. Enable **Question text and choices** under **Also send** to read questions and their numbered options. Answer questions, approve permissions and review submissions on your Mac.

Signal and Telegram can run together. Each has its own projects, previews, pull request and completion alerts. Notice titles and full answers can contain private information. Pausing Signal cancels waiting Signal prompts and answers. Work already started can continue. To disconnect, choose **Disconnect and forget…** and confirm, then remove Waifu ADE from Linked Devices on the dedicated phone. This leaves your Signal chat history intact.

## Quests and assignments

Quests are optional. Direct conversations and terminal tasks work without them. Ask any waifu to post unrelated work to the quest board, including a short summary and effort/impact estimates from 1–5 or unknown.

The **Quest Board** shows available work and failed quests ready for another attempt. Open a card to inspect its full details, choose a waifu or **Random**, and accept it. Above the cards, three buttons narrow and order them, shown with the quest icons: a minimum impact (5, then 4 or more, down to 2 or more), a maximum effort (1, then 2 or less, up to 4 or less), and the order (newest, or payoff: impact less effort, highest first). A quest whose estimate is unknown is left out by a choice of impact or effort, and comes last by payoff. Acceptance creates a separate worktree and hands over the task.

The **Quest Journal** shows open, starting, working, failed and completed quests from the same store. While a quest runs, its detail panel can open the assigned waifu. Deleting its worktree before completion fails the quest; it can be restarted. Dismissing removes the board entry.

Coins indicate impact; skulls indicate effort. A grey icon with a question mark means unknown. Completed quests contribute to the **Hall of Legends**. The Beacon instead reflects the current number of busy waifus, with no upper limit. A beam of light rises from it while anyone works: a thread for one waifu, wider, taller and brighter for every one more, and visible from anywhere in the Hub. What the islands send to the Beacon runs up the beam as pulses. The busier the party, the more of the Hearth the beam lights, and each turn of work that ends well makes it flare. Motes swirl up around the Beacon, four for every waifu at work, up to 160.

## Routines and handoffs

**Routines**, the pocket watch on the toolbar, can send to an **Existing waifu** or start a **New waifu each run**. An existing target is a specific session; a Rest (in the app, from the restart offer, or `waifu rest apply`) transfers its schedule. For a new target, use the searchable project and character dropdowns; **Random waifu** chooses a character each run. Launches use normal harness preferences and a fresh worktree. It skips when an earlier run is still active.

Choose **Simple** for hour/minute dropdowns and weekday buttons, or **Cron** for an expression such as `*/15 9-17 * * MON-FRI`. Switching modes keeps each draft; only the selected mode applies. Cron supports lists, ranges, steps, month/weekday names and shortcuts such as `@daily`; the weekday buttons are hidden in Cron mode. It follows the Mac's local timezone, skipping nonexistent daylight-saving times and allowing both occurrences of a repeated minute. The app must be open; after reopening only the latest missed occurrence is considered.

**History** shows recorded runs and outcomes. Waifus can read `waifu routine history [ROUTINE_ID]` and `waifu routine get RUN_ID`, and report their own runs with `start`, `complete` or `fail`. Idle turns are not completion reports. History remains after a session or routine is removed; uncertain delivery is not automatically repeated.

Ask a waifu to create recurring work, for example “check Slack every 15 minutes.” `waifu routine help` documents `create JSON` and `create --file FILE`, with cron or simple time/days, an existing-session or fresh-waifu target, and a retry-safe key. It defaults to the requesting session; Slack access must already exist in its harness. Creation does not run the task immediately or bypass permissions. Review, pause, edit or delete the resulting schedule here.

At the **Inn**, a fresh handoff now includes the recorded objective, quest criteria, routine assignments, repository state, cached PR/CI information, validation evidence, Key Item references and unsent context. Review the editable remaining-work section before handing it over. Recorded tool output is not proof of verification at the current commit. Queued messages remain unsent. **Rebuild handoff** captures fresh context and replaces your edits; changes to captured context invalidate the preview before the old session stops.

## Islands and navigation

A worktree's pill and a project's title show only the name until clicked. Click one to show its buttons, and click it again or anywhere else to fold them away. A worktree's buttons are ☺ for its waifus' portraits (click a portrait to open chat; Escape or clicking outside dismisses the popup), rename, add, and remove; a project's is add. Workshop → **Projects & biomes** shows the effective current biome in a dropdown, including an automatically assigned biome.

A new worktree starts from the project's base. By default that is the remote's default branch, fetched when the worktree is made (the local `main` where a project has no remote), so unpushed commits and whatever is checked out in the project's folder are not in it. Workshop → **Projects & biomes** sets **New worktrees start from** in general (**Remote default branch** or **Current checkout**) and for each project, where typing a branch name and pressing Enter chooses that branch. If the remote cannot be reached within five seconds, the worktree starts from the last fetched copy and the launch says so.


Each project's island keeps its landform and scenery across restarts. Its size
follows waifu capacity; busy/idle changes do not resize it. When a worktree
shrinks, its boundary waits for waifus to move onto supported ground.
All fourteen biomes have their own terrain, cliffs and plant habitats. Ground
patterns and existing plants remain anchored as an island grows or shrinks.

Drag empty terrain or scroll to pan. **Shift+wheel** pans horizontally; **Ctrl+wheel** zooms around the pointer. The camera controls provide **− / % / + / Fit** and a return to the **Hearth**. UI text stays the same size when the world zooms.

Click a waifu to open or focus their chat. Drag a waifu to move it within its worktree. Use the pencil beside a worktree name to rename its label; its folder is unchanged.

**Locate** deliberately moves the camera to a waifu. Selecting or hovering a Dispatch entry only highlights its sprite. Incoming signals and state changes never pan the camera by themselves.

Drag a panel's title to move it and its corner to resize. The minus button folds it; close removes the view. Multiple panels and chats can remain open together. The arrow above the bottom menu collapses the menu while leaving camera controls visible.

Restarting restores your open chats, tabs and panels, their size and position, folded windows, Hub camera and unsent chat drafts. Sessions that have ended stay closed. Restoration never sends a draft or repeats a pending action. This local view is saved automatically in `~/.config/waifu/workspace-view.json` (or your `WAIFU_HOME`).

Workshop → **Debug islands** makes islands that stand for no project, to see how the Hub looks and performs when it is busy. **Add debug island** places one and moves the camera to it. Each has its own number of waifus, how many of them work (and so fight, where combat visuals are on), the worktrees they are spread over, its weather and its biome. Their waifus are simulations: they cannot be opened, they appear in no list outside the Hub, their fights record no defeats, and nothing about them is saved. Clicking a debug island's name on the field (marked ⚙) opens the same settings beside it. **Remove**, **Remove all**, **Remove island** in that panel, the ☢ on one of its clearings, or restarting the app disposes of them; the other buttons on its clearings do nothing. Working debug waifus count towards the Beacon while they exist.

## Combat and ambient life

Combat illustrates real waifu activity. Enemies are visual props, not tasks or obstacles. Working sessions may appear to fight; waiting for tools and waiting for your input have distinct states. Success, cancellation and failure follow actual harness events, not elapsed time or animation.

The Hearth and biome islands contain decorative wildlife. Critters neither receive clicks nor affect work. They stay inside their habitats and yield space around waifus and important scenery.

Letters travel between waifus when a message is delivered. Every satellite island has a **Resonance Spire** in its biome's material. Its inlay pulses gently during work; a confirmed successful work episode charges it and sends a wisp from its core to the Beacon. Failed or cancelled work sends no wisp. Quest closures do not duplicate episode effects, and reconnecting never replays old successes. The Beacon's count still shows currently busy waifus.

Spires are scenery: they do not capture clicks, block dragging, or need upgrades. Their scale and island-local anchors stay fixed as worktrees grow. Reduced motion replaces the ceremony with a brief static glow.

The **Bestiary**, beside the Waifudex in the right-hand toolbar, shows all biomes by default, with skull ratings and lifetime defeat counts. Filter by biome, skull rating, or undefeated enemies. Undefeated entries appear as “???” with black silhouettes until their first kill. One successful combat encounter earns one kill, including offscreen encounters. Workshop → **Metaprogression → Back to zero** resets these counts after confirmation. Counts start with this feature; prior encounters are not backfilled.

Combat enemies come from the island biome. Starting/active quests with known effort select the matching enemy tier (1–5). Other encounters, including unknown quest effort, use tier weights of 25%, 45%, 25%, 4%, and 1%. A creature is selected within that tier once per encounter and stays fixed through the fight.

Workshop can turn wildlife, combat visuals and particles on or off independently. Turning a visualization off never pauses or changes a waifu's work. Graphics settings are grouped by feature: Weather keeps its switch, intensity, cycle duration and frequency together; Clouds and shadows pairs sky cycles with their duration. Island appearance, Distant scenery, and Life and activity collect their related controls. Search still finds individual settings across sections.

## Light and atmosphere

Workshop → **Light & atmosphere** changes the world's lighting. Choose **Morning**, **Day**, **Dusk** or **Night**, then adjust ambient brightness to taste. Enable **Sync time to system clock** in **Time of day** to follow your computer’s local timezone with smooth dawn/dusk transitions. Choosing a preset returns to manual time. Both modes persist across restarts. Clock/timezone changes blend into the current lighting; reduced motion or frozen lighting holds automatic time changes until animation resumes. Weather and cloud-cycle durations remain independent.

Windows, lanterns, crystals, the Beacon and Resonance Spires illuminate nearby scenery and waifus. A successful-work wisp carries its light along its flight. Chat, menus and nameplates keep their normal colours.

**Animated lighting** adds ambient flicker and smooth preset transitions. **Local lights** adds light sources to the selected atmosphere; turn it off to keep ambient lighting alone. **Background motion** adds drift and camera parallax. Turn **World lighting** off to see the original art. Reduced motion also keeps ambient lights steady and uses the existing static completion feedback.

## Accessibility and shortcuts

**Tab / Shift+Tab** move between controls; **Enter / Space** activate buttons. **Escape** closes the frontmost utility panel or returns from a detail view. Search fields filter the Quest Board, Dispatch Hall and this Library.

**Cmd+T** opens and activates a new terminal tab. **Cmd+W** closes the current tab; it does nothing on the Hub.

**While you were away.** Coming back after half an hour or more away (the app in the background, or no keyboard or mouse input: away from the desk, the Mac asleep or locked), a card says what each waifu did meanwhile: who asks for you and what about (first, marked), who finished and how the reply begins, the pull requests and other notices they sent, who stopped with an error, and what each spent. A waifu that only went on working is left out. A line opens that waifu's chat; **Got it**, Escape or a click beside the card closes it. Workshop → Waifus → **While you were away** turns it off.

**Cmd+J** opens the chat of the waifu who has waited longest for you: one that asks (a permission, a question) since it asked, one whose reply you have not read since its turn ended. Press it again for the next one; once a reply is read, that waifu leaves the list. With nobody waiting, a toast says so. "Next waiting waifu" in the command palette does the same. A chat tab whose waifu waits for you has a dot on the waifu's face, in the colour of its state; the Hub shows the same with **!** or **✦** on the nameplate.

Workshop → **Waifus → Roster** controls which waifus may be randomly spawned. Each waifu starts enabled. The toggle controls future random spawns and random quest assignments; existing waifus and explicit waifu choices are unaffected. Each roster row also offers **Random · global settings** or a character-specific harness, model, and effort. Waifu launch overrides apply to fresh sessions only, including new quest waifus. Selecting Random clears the override. A warning marker identifies overrides targeting disabled or unavailable harnesses; those choices stay saved while the normal launch selection is used. Existing sessions and their resume configuration stay unchanged. Search the Workshop by waifu name to find a row quickly.

**Cmd+K** opens the command palette. Use it to find a waifu or an application action. **Rest at the inn** helps prepare a session handoff; **Key Items** holds useful saved context. Key Items replaces the old Shared Instructions panel.

Workshop → **Accessibility** offers reduced motion and pausing Hub animation when another app is focused. Reduced motion suppresses ambient movement and effects, and keeps interaction indicators readable. Affected controls outside Accessibility have an amber outline and a note explaining the restriction. Their saved values remain editable and take effect normally when the restriction is removed. Settings persist across restarts.

Pixel artwork uses nearest-neighbor rendering; application text and controls remain native. Health hearts represent remaining usage allowance, and the mana bar empties as context is used. A question mark means the harness has not supplied a measurement yet.


## The Machine

**The Machine** (the gauge in the toolbar, or "machine" in the command palette) shows where the processor, the memory and the tokens go while you watch.

- **Totals** at the top: the processor and memory the waifus take together, against what this Mac has; the tokens and the dollars they spend a minute over the last five minutes (a reply's tokens are written when it ends), with what they have spent since their sessions began. Under each rate stands its **record**, the highest one-minute rate ever measured, with when. The rows' rates are over five minutes too.
- **Memory allocation**: what everything the waifus run uses against the allocation set in Workshop → **Memory & processor** (a share of this Mac's memory, 60% unless changed, or a fixed size), the bar red when it is exceeded. Under the tiles stand the heavy commands the allocation's gate runs (▶, with what each holds and expects at its peak), has paused to make room (⏸), and holds back until there is room (…), with the waifu each belongs to. A type-check, a test run or a build waits until it has room for what it needs at its peak; when the allocation is exceeded the newest of them pauses until the others are done; a new waifu waits for room too. Nothing is ended. It applies at once and holds while the app is closed. Memory is measured as footprints, as Activity Monitor shows them, compressed memory included; without the helper `waifu install` builds, resident sizes stand in, which read low, and the tile is not shown.
- **A row for each waifu**, heaviest first by the measure you choose (processor, memory, tokens a minute, tokens). **Projects** adds the rows up by project. **Quests** shows each quest's tokens and cost over every session that worked on it, with the load of whoever works on it now; the Quest Journal's cards show the same spending. Under them stand the app itself, herdr-core, and everything else on the Mac, so that the waifus' share can be read against the rest.
- **Click a row** for its recent past (up to half an hour), the programs behind its load (a build, a test run, a language server), and where its tokens went: read from the cache, written to it, sent fresh, or output. The chat button opens her chat.
- **Notes** above the table name what stands out: a program that keeps more than a core and a half busy, a waifu who is not working and holds more than a gigabyte, a long session that reads less than half its input from the cache.

How it measures, and what that leaves out:

- It samples every two seconds while the view is open and every ten while it is closed, as long as the app runs, and keeps the last half hour: the lines are there when you open it.
- What each session spent is kept on record in `<WAIFU_HOME>/machine-ledger.json` (for ninety days after its last change), so a quest's spending stays known after its waifu is dismissed. A session that begins and ends while the app is closed is never seen, and a quest's sum misses it.
- A waifu's load is that of every process under her session in the terminal. A process she detached from her terminal is counted under "Everything else", and one that starts and ends between two samples is not seen.
- Memory is the footprint Activity Monitor shows; without the helper, resident sizes stand in and read low.
- Tokens come from each harness's own record: Claude Code's transcript, Codex's session file, and for OpenCode what its plugin reports (from the session's next reply after this version is installed). The Machine also counts Claude Code subagent transcripts, linked Codex subagents, and completed OpenCode task and summary messages. Internal Codex approval reviews are excluded.
- Claude Code and OpenCode report cost directly. The Machine estimates Codex cost at standard API rates for known models and excludes unpriced usage. Long-context rates apply when Codex identifies a request above 272,000 input tokens. Antigravity can optionally forward total input, output and estimated cost through its status line (see docs/adr/antigravity-cli.md). Its input includes any cache reads.
- A waifu on another machine shows her tokens only when her session files are on this one, and never her processes.

## Key Items library

Browse compact artifact rows and select one to read its full contents in the adjacent pane. Search matches titles and content, including file paths. Scope filters include Global, Dormant, and each project; a project filter also includes Global items. Narrow windows open details with a Back button.

Each item keeps its artwork through renaming, scope changes, and restarts. A new item gets a random artifact at once. **Change artifact**, beside the title while editing, opens a searchable picker, with unused images first and reuse counts shown. Artwork carries no scope or permission meaning.

Define an item first, then optionally choose its scope: multiple projects, Global (all current and future projects), or no scope (dormant). Global and project scopes are mutually exclusive. Matching items enter new waifus' context. Dormant items remain discoverable and retrievable by every waifu; scope controls automatic context, not access permissions.

Waifus can read the whole library. What a waifu creates, edits or deletes is not applied: it becomes a submission in the Dispatch Hall for you to approve or reject, and the library stays as it was until then. A session may have five submissions waiting. Reordering is applied directly. From your own shell, `waifu inventory submissions`, `approve ID` and `reject ID` do the same.

Agents use `waifu inventory list` to discover the full library and `waifu inventory get ID` to retrieve an item. `create`, `edit`, `move`, and `delete` require the revision returned by list. Edits accept `global` and `projects` fields. File references never copy or delete actual files. Large applicable collections include retrieval hints when their bodies exceed the automatic context budget.

After a change made while the app runs, **Broadcast update** appears beside the line that confirms it and notifies waifus in affected projects. A change left unsent when the app quits is sent with the next broadcast. Scope changes notify both previous and new projects; deletion retains the old audience. Any change involving global scope—including removal or changing away from global—reaches all current waifus. Dormant-only edits send no notification. Saving alone sends no messages. Failed deliveries remain pending with a report; changes made during delivery remain pending for the next broadcast. New sessions still receive their applicable items automatically. Older unbroadcast edits without scope history retain one conservative catch-up broadcast; all subsequent edits carry precise scope history.

The library lives at `<WAIFU_HOME>/key-items/library.json`. On first access, old project inventories migrate: checked items retain their project scope and unchecked items become dormant. Old `instructions.md` content becomes global Key Items. Original files stay untouched as backups and are no longer active sources. Open inventory windows refresh external changes while no draft is being edited; conflicting drafts remain intact for reloading and merging.

### Resonance flow

Working project islands send cosmetic, biome-tinted packets to the Hearth Beacon.
The Workshop toggle controls this separately from idle illumination; reduced motion
hides gathering, travel and reception. No arrivals alter quests, rewards or progress.
Actual working waifus drive a smoothed activity signal that keeps rising with every
waifu more (32 on one island saturate it). A visible island sends one packet about every
six seconds with one waifu at work, one every two and a half with four, and about
one a second at its busiest; two to five of its packets fly at once, at most 18 over
all islands. A busier island's packets are larger and brighter. Pauses discard timing debt.
Sources gather for 0.55 seconds, follow stable world-space curves for 2–5 seconds,
and produce a capped 0.8-second additive reception. Existing idle light stays intact.
Each of the 14 biomes has its own packet profile, and the Beacon has five receiving masks.

Chat transcripts measure their own panel bounds and use the available width, reserving
side padding, the waifu portrait and a Pin gutter. Resizing reflows cached rows.


Walking frames keep their source pixels and size, from 16 to 128 pixels a frame, so a small
waifu stays small beside a large one. Thug Duo shares one 64×32 walking frame per pose so
both partners move together.

All Hearth buildings use their opaque silhouettes for pointer interaction, allowing
clicks and hover transitions through transparent overlapping corners.

Contact shadows are centered on each drawn sprite’s feet using their scaled height,
so large waifus such as Gilgamesh retain the same ground contact as the small cast.


### Ecosystem art

All fourteen biomes use the new ecosystem migration, explicit growth forms, optional rare landmarks, and registered idle masks. Existing roots remain fixed; unsafe larger replacements defer or use a smaller growth form. See [the integration and verification notes](ECOSYSTEM_ART_OVERHAUL.md).

### Distant discoveries and exceptional skies

Sky cycles now reveal distant ruins through moving cloud gaps, with different drift speeds for far haze, middle banks, and near wisps. Occasional moon, silver cloud-edge, or aurora events use the same world pause controls. They last three minutes, with a 20% selection chance during an eligible clearing and at least two ordinary cycles between events. Moon and aurora appear only at dusk or night. Events never depend on waifu activity or change local weather schedules. Turning sky cycles off hides them; reduced motion freezes their progression.

The Waifudex uses a single-character stone medallion, distinct from Party. Chat-header actions stay inline above 540 logical pixels; narrower chats place them below the identity.
