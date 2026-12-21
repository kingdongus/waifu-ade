# Release checklist

The public repository started from a one-commit snapshot of the development repository;
the development history is not part of it.

## Supported setup

- macOS on Apple Silicon; Node 24+; Git; Xcode Command Line Tools/Swift compiler.
- herdr-core 0.1.19 validated locally.
- Claude Code 2.1.319 and Codex CLI 0.167.0 used during development.
- Rust app: OpenCode 1.19.5, using its per-process plugin API. OpenCode 2 is not yet validated.
- Antigravity CLI 1.6.1 (experimental). Plugin installation and terminal startup checked locally. A signed-in agent turn remains unverified.
- An authenticated installation of your chosen harness. Provider access and usage
  costs are separate; no account or API credentials ship with this project.
- Linux, Windows, and Intel Macs have not been validated.

## Validation before a release

```sh
npm ci
npm run check
npm run check:assets
(cd app && cargo test --release --workspace && cargo clippy --release --workspace --all-targets -- -D warnings)
```

The native checks (`scripts/smoke-hearth.py`, see `app/AGENTS.md`) drive the real window
against a fake herdr-core; run the cases a release touches.
`node scripts/check-clean-install.ts` installs, updates and uninstalls the CLI from a copy of
the tracked files in an isolated home; it launches no agent and touches no real configuration.

## Manual acceptance with a new tester

These require an interactive, authenticated agent and are not claimed by the
isolated installer test. Have someone unfamiliar with the project perform them:

- Follow the README from a fresh checkout without access to the author's assets.
- Authenticate Claude Code or Codex, then launch a companion into a disposable
  Git project. Test each supported agent separately.
- Send a message and an image; verify the agent sees the image; interrupt a turn.
- Exercise a permission prompt and terminal fallback without changing permissions.
- Add a workspace, rename it, add/dismiss a companion, and verify project isolation.
- Post and accept a quest, inspect its session, finish it, and verify completion.
- Delete an unfinished quest worktree, verify failed status, and restart the quest.
- Save shared instructions, restart the app, and verify persistence and agent status.
- Open/close/resize chats and utility panels; check narrow panes and scrolling.
- Uninstall and confirm the documented retained data is retained.

## Known limitations

- This is a preview with evolving agent and herdr-core integrations, not a stable API.
- The checkout must remain on disk: the installed CLI and helpers refer to it.
- Updated agent hooks may require new sessions.
- Chat window positions/open windows are not persisted across reloads/restarts.
- Context/session indicators depend on provider data and can be unknown.
- Some agent commands require the terminal view; provider interfaces can change.
- Existing character/franchise references are not claims of affiliation. AI
  generation and the project's MIT license do not grant third-party rights.
- Uninstall retains transcripts, attachments, instructions, helpers, worktrees,
  and running agents; see SECURITY.md before sharing diagnostics.
- What an agent can and cannot do through the app, and the known limits, are in
  SECURITY.md.

## Publishing

1. Verify CI on the commit to be released.
2. Complete the fresh-tester acceptance above and record the tested versions.
3. Review the images, notices, and release description.
4. Tag the tested commit (`v0.1.0-preview.1` for the first) and create a prerelease
   with the changelog and known limitations. GitHub provides source archives.
5. Keep secret scanning, push protection and private vulnerability reporting on in
   the repository's settings.

`package.json` remains `private: true`: this is installed from GitHub, not npm.
