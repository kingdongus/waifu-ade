# Initial publication audit

Prepared 2026-11-08 for the private preview snapshot.

- Reviewed tracked filenames for credentials, environment files, local logs,
  session transcripts, private keys, and OS metadata. None were included.
- Scanned tracked text and 2,363 historical Git blobs for common GitHub, OpenAI,
  Anthropic, AWS access-key, and private-key patterns; no matches were found.
  This was a bounded pattern scan, not a guarantee against every secret format.
- Removed the importer's personal Downloads-path default; import requires an
  explicit source directory. A generic `/Users/Test User` test fixture remains.
- Tests use synthetic email addresses. Source artwork and bundled assets are
  included; runtime does not require the author's Downloads directory.
- Added MIT licensing, AI-generation disclosure, and third-party font notices.
  Kept upstream API references and font license files clearly identified.
- GitHub receives a fresh one-commit snapshot, not the development Git history.
- Added asset consistency checks, a populated native Hub fixture, isolated
  installation checks, contribution guidance, and a redaction-aware bug template.

Validation completed locally: all 215 tests, generated portraits/walks/biome
mirrors, native empty/chat/populated-Hub checks, and isolated install/update/
uninstall with Swift compilation and instruction persistence. The README Hub
image uses synthetic projects and sessions.

Outstanding before public release: the fresh-tester interactive acceptance in
RELEASE.md, review of the final snapshot/visuals, and successful GitHub CI. Keep
private while these are being completed. No live agent end-to-end test is implied
by the automated install/render checks.
