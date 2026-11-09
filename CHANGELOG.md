# Changelog

## 0.1.0 — Private preview (unreleased)

- A shared Hub of floating biome islands, with projects and worktrees represented
  by moving character sprites.
- Seeded biome ground textures and remastered foliage with authored ground anchors.
- Twenty companions with portraits, voices, walking animations, and chat fonts.
- Floating chats and utility panels; dedicated chat tabs; icon-based navigation.
- Party portraits open or focus their chat, and worktree names use the Hub's compact pencil editor.
- Companion messages fly between Hub sprites as parchment letters, with departure and arrival glows.
- Claude Code and Codex integration, permissions, image paste, and terminal access.
- Quest journal with effort/impact, character assignment, worktree launch, and lifecycle tracking.
- Worktree creation, display-name editing, companion management, and deletion confirmation.
- Shared instructions, agent status, and session/context indicators.
- Base-36 sender IDs retain companion attribution; transport wrappers stay out of chat.
- Messages queued while Claude Code works take their place in the chat at send time; background-task wake-ups and subagent reports show under their own plates.
- Checkouts flagged bare (`core.bare`) keep their project for the Hub and worktree creation.
- The main checkout's island heading is a green pill.
- Companions with a reply you have not seen say "New reply" in the Hub and the Party HUD.
- Chat window title bars show the companion's state, including an unread reply. The field, the title bars and the Party HUD share one vocabulary (Working, Needs you, New reply, Finished, Resting), and a pending prompt outranks an unseen reply.
- The chat's input row drops the "Paste image" button and the ⇧⏎ hint; Cmd+V, Ctrl+V and ⇧⏎ work as before. The field takes the whole width, with the hints on their own row beneath.
- Quest worktrees show their title words on the island and in the Party HUD, in a pill that may run wider than the clearing.
- Floating windows fold to their title and unfold to their previous size; the resize grip is a corner mark.
- The Hub's walking and ambient drift, and the chats' portrait polls, pause while their tab is hidden or Herdr is in the background.
- Chat rows are retained views: typing, effects and selection redraw one row instead of the whole chat, and a chat on a tab that is not shown skips the animation.
- The Hub polls one observer process for the quest board, workspaces and companion children, every 5 s while anyone works and every 20 s otherwise; a terminal listing is one `hc` process (the events snapshot) instead of one per terminal; the CLI starts with Node's compile cache.
- Claude's status line runs a shell script instead of booting the Node CLI on every report, for companion and ordinary sessions alike; vitals are computed by the observer.
- A Leaderboard in the Hub's bottom bar: completed quests per companion with average effort and payoff, and per-project drill-down.
- A chat whose log reload fails or hangs keeps retrying and records it in `reload-error.json`; ticks never queue behind a stuck reload or heartbeat, which exhausted the runtime's task budget. The installer ships every mod script.
- Every automatic character pick is semi-random and avoids doubles: free everywhere, else free in the project, else free in the worktree, else anyone. `waifu spawn --character` stays explicit.
- Hub sprites glow in their colour when hovered or held; a blocked companion stands still, hops in place and wears a red outline. The Leaderboard button lost its count badge.
- Broadcast: one message to every companion at once, from a small pop-up in the Hub's bottom bar or `waifu broadcast "text"`. By default it reaches the top-level companions, those nobody on the field spawned; "Everyone" (`--all`) includes the rest. The pop-up says how many it reaches, lists them on request, and shows each recipient's outcome.
- The Hub joins a companion to the companions it spawned, or whose quests it posted, with a dotted line in its colour and a bead running parent to child; spawn records and the `companion.parent` label carry the lineage.
- Codex's questions to you (`request_user_input`, queued follow-up inputs in its terminal) reach the chat: the observer reads them from the session file, the companion says Needs you, and an answer from the chat is typed into Codex's form.
- Spawning a Codex companion marks its project trusted in Codex's config first: Codex 0.167 asks "Trust this folder?" before the composer, and the first prompt's Enter answered the dialog instead of sending, leaving the companion idle.
- Renaming a worktree is one row: the name field with a save button beside it. Spaces type as dashes instead of folding the group.
- Cached scenery, coordinated polling, linear text wrapping, and floating-chat cleanup.
- A two-axis Hub camera, world zoom and Fit, with quiet layered parallax and saved reduced motion.
- Agent launches use the calling shell's executable and a known working Node for npm CLIs;
  immediate startup failures report their terminal instead of claiming success.

See docs/RELEASE.md for validation and limitations before the public preview.
