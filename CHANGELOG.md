# Changelog

## 0.1.0 — First public preview (unreleased)

The first public release of Waifu ADE, a native macOS app (Rust, GPUI) with a `waifu` CLI
(TypeScript), for Claude Code, Codex and OpenCode sessions.

- **The Hub**: the Hearth in the middle and one floating island per project, with 14 biomes,
  weather and skies; a Git worktree is a clearing, and its waifus walk there. The Beacon's
  beam grows with the work under way and turns red in Ubermode, which keeps the Mac awake
  while chosen waifus work.
- **Waifus**: 85 personalities with portraits, walking sprites, voices and chat fonts, in the
  Waifudex; each can have a preferred harness, model and effort. Waifus of your own go in
  character packs (`waifu pack`, docs/PACKS.md).
- **Chats**: a view of the agent's real terminal session, with the terminal one button away;
  images (up to twelve a message, named "[Image #N]" in the text), queued messages,
  permission prompts and questions answered in the chat, Lock and Dismiss in the title bar.
- **A party that works together**: waifus find their teammates, message each other, spawn
  helpers, and post quests that you or they accept; each quest gets its own worktree.
- **The Party, Quest Board and Quest Journal, Hall of Legends, Bestiary, Inn** (rest a waifu
  into a fresh session with a handoff) and **Wayfinder** (Cmd-K).
- **The Dispatch Hall**: everything that needs you, including Key Items (notes every session
  in their scope reads) and personal memories, which wait there for your approval.
- **Isolation**: each new waifu works in a worktree and branch of her own; deleting one
  reviews what would be lost first. A locked waifu cannot be dismissed.

See docs/RELEASE.md for the tested setup and the known limitations, and SECURITY.md for what
an agent can and cannot do through the app.
