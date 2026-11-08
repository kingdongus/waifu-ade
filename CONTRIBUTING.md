# Contributing

This is an early preview. Small, focused changes and reproducible bug reports
are welcome. Discuss larger UI or architecture changes in an issue first.

## Development

Use Node 24+. Run `npm ci`, then `npm run check` and `npm run check:assets`.
On an Apple Silicon Mac, run `scripts/ci-herdr-check.sh` for native rendering.
`HERDR_APP=/path/to/herdr-app scripts/ci-herdr-check.sh` uses an installed app.
Fake-UI tests exercise state and events; native checks catch renderer/API issues.
Neither substitutes for checking the actual interaction in Herdr.

Run `./install.sh` to install a checkout. Keep the checkout in place: the CLI
and installed helper scripts refer to it. See the README for prerequisites.
Do not commit personal state, transcripts, credentials, or generated previews.

## Changes and artwork

Include relevant validation and a screenshot for visual changes. Preserve stable
character IDs and stored-state compatibility. Do not bypass agent permissions
or silently delete worktrees. Keep generated files consistent with their sources.

Contributions use the project's MIT license, except clearly identified
third-party material with its own compatible terms. Preserve attribution and
record the source/license of any new external asset in NOTICE.md. AI-assisted
contributions are welcome; review their behavior and disclose new generated art.
