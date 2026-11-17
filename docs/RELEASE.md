# Private preview and release checklist

The initial GitHub snapshot has one root commit. The development repository's
previous commits are deliberately excluded; this does not delete local history.
Keep the repository private until the remaining manual checks are complete.

## Supported setup

- macOS on Apple Silicon; Node 24+; Git; Xcode Command Line Tools/Swift compiler.
- Herdr 0.1.14 and herdr-core 0.1.19 validated locally.
- Claude Code 2.1.319 and Codex CLI 0.167.0 used during development.
- Rust app: OpenCode 1.19.5, using its per-process plugin API. OpenCode 2 is not yet validated.
- An authenticated Claude Code or Codex installation. Provider access and usage
  costs are separate; no account or API credentials ship with this project.
- Linux, Windows, and Intel Macs have not been validated for this preview.

## Validation before a release

```sh
npm ci
npm run check
npm run check:assets
scripts/ci-herdr-check.sh
node scripts/check-clean-install.ts
```

The native check covers an empty mod, a demo chat, and a populated two-project
Hub with completed scenery. The clean-install check copies tracked files to a
fresh temporary checkout and isolates its home/config/state. It checks native
helper compilation, install/update, instruction persistence, and uninstall;
it never launches an agent or alters the real user's configuration.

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
- Save shared instructions, restart Herdr, and verify persistence and agent status.
- Open/close/resize chats and utility panels; check narrow panes and scrolling.
- Uninstall and confirm the documented retained data is retained.

## Known limitations

- This is a preview with evolving agent/Herdr integrations, not a stable API.
- The checkout must remain on disk: the installed CLI and helpers refer to it.
- New fonts require a Herdr restart; updated agent hooks may require new sessions.
- Chat window positions/open windows are not persisted across reloads/restarts.
- Context/session indicators depend on provider data and can be unknown.
- Some agent commands require the terminal view; provider interfaces can change.
- Existing character/franchise references are not claims of affiliation. AI
  generation and the project's MIT license do not grant third-party rights.
- Uninstall retains transcripts, attachments, instructions, helpers, worktrees,
  and running agents; see README and SECURITY.md before sharing diagnostics.

## Publishing

1. Verify CI on the private `kingdongus/herdr-companions` repository.
2. Complete the fresh-tester acceptance above and record the tested versions.
3. Review the repository snapshot, images, notices, and release description.
4. Tag the tested commit `v0.1.0-preview.1` and create a prerelease with the
   changelog and known limitations. GitHub provides source archives.
5. Make the repository public only when ready. Verify secret scanning/push
   protection and private vulnerability reporting in repository settings.

`package.json` remains `private: true`: this is installed from GitHub, not npm.
