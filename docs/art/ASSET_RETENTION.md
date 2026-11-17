# Asset retention

Source handoffs and historical captures removed in the November 2026 asset cleanup are archived separately by the maintainer. Original handoff documents and manifests retain source paths as provenance; those source paths do not imply bundled files.

The repository retains runtime art, active character build inputs, test fixtures and measurement JSON. Terrain importers omit the archived concept/contact/source PNGs in `art/` and their checksum entries. Key-item catalogs mark the omitted 128px originals as `archived_master`; the four runtime resolutions remain bundled.

The cleanup also removes superseded combat enemies, unused chat sample portraits/icon exports, documentation images and the unreleased overweight-bunny atlas/manifest. Active combat uses `app/assets/combat/enemies.json` and its `rosters/` paths. Chat retains its copy/pin PNGs and wine-drop effect.

Do not regenerate archived reference media into the repository during routine asset builds. Exact duplicate files that have active runtime paths remain in place.
