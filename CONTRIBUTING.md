# Contributing

This is an early preview. Small, focused changes and reproducible bug reports
are welcome. Discuss larger UI or architecture changes in an issue first.

## Development

`AGENTS.md` has the layout, the commands and the rules; `app/AGENTS.md` the Rust side.
Use Node 24+. Run `npm ci`, then `npm run check` and `npm run check:assets`; in `app/`,
`cargo test --release --workspace` and Clippy. The unit tests exercise state and logic; the
native checks (`scripts/smoke-hearth.py`) drive the real window. Neither substitutes for
using the change in the app.

Run `./install.sh` to install a checkout. Keep the checkout in place: the CLI
and installed helper scripts refer to it. See the README for prerequisites.
Do not commit personal state, transcripts, credentials, or generated previews.

## Continuous integration

Open a pull request to run CI on a branch. Each update cancels the previous run
for that PR. The `rust-app` job checks runtime shaders with Clippy, runs tests
with precompiled Metal shaders, then builds the unsigned bundle and runs its
`--help` command. To download the bundle before merging, run the `ci` workflow
manually on your branch. Pushes to `main` and tags also upload the bundle.

## Changes and artwork

Include relevant validation and a screenshot for visual changes. Preserve stable
character IDs and stored-state compatibility. Do not bypass agent permissions
or silently delete worktrees. Keep generated files consistent with their sources.

Contributions use the project's MIT license, except clearly identified
third-party material with its own compatible terms. Preserve attribution and
record the source/license of any new external asset in NOTICE.md. AI-assisted
contributions are welcome; review their behavior and disclose new generated art.
