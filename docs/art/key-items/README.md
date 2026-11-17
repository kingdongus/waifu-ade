# Hearth Key items — implementation handover

Compact artifact inventory with scope beneath each title and a separate text detail pane. No collections.

Start with [interactive preview](previews/index.html), [native-size catalog](previews/catalog.html), and [developer handover](docs/DEVELOPER_HANDOVER.md). Open the HTML locally; no build, network, or dependencies are needed to use the preview. Demo edits reset on reload.

## Contents
- 128 distinct artifact identities, 640 transparent PNGs: 40/80px rows, 48/96px details, 128px masters.
- Six reusable stone UI assets, their slice dimensions in [asset manifest](asset_manifest.json).
- [Artifact catalog](artifact_catalog.json) with immutable IDs, friendly names, export paths and exact source crops.
- Editable HTML/CSS/JS reference with 10, 100 and 150-item scenarios, search, scope filters, note/reference editing and image reassignment.
- [Asset guide](docs/ASSET_GUIDE.md), [readability review](docs/READABILITY_REVIEW.md), and [validation record](docs/QA.md).
- Source atlases, generation prompts, crop overrides, original approved layout, and build/validation tools.

The demo is a visual/interaction reference, not a replacement for application persistence or file-reference handling. Artwork names are picker labels, not inferred meaning or item titles. No live application files were changed.

## Rebuild and validate
From this directory: `python3 tools/build_assets.py` (Python 3 and ImageMagick 7), then `node tools/test_model.js` and `python3 tools/validate_package.py`. Exported assets and preview work without these tools.
