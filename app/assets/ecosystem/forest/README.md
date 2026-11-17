# Forest Ecosystem Art Overhaul

Standalone handoff · 22 individual clutter PNGs · three rare landmarks · explicit growth forms

[Scale lineup](previews/scale_lineup.png) · [Growth families](previews/growth_families.png) · [Browse individual pieces](previews/catalog.html) · [Small/medium/mature day and dusk](previews/ecosystem_stages.png) · [Legacy/new comparison](previews/before_after.png)

## Start here
1. Read [vision](docs/VISION.md) and [developer handover](docs/DEVELOPER_HANDOVER.md).
2. Load [asset manifest](asset_manifest.json), [placement profile](placement_profile.json) and [migration map](migration_map.json).
3. Use individual files in assets/; use separate aligned files in emission/ only for the two nominated idle-light sources.
4. Review the [20-asset migration audit](docs/MIGRATION_AUDIT.md) and run `python3 tools/validate_assets.py` (Python 3 + ImageMagick).

All runtime clutter PNGs have binary transparency, the exact 16-color agreed palette and zero transparent bottom padding. No sprite sheets are supplied. Nine tree forms cover three species at sapling/juvenile/mature stages; two fern forms support growth; three landmarks offer large-scale silhouettes.

The handoff ZIP contains prepared runtime assets, previews, profiles and docs. Original generation PNGs are kept separately in the optional sources ZIP; extract it beside the package to rerun tools/prepare_assets.py. Built-in image generation was used, one individual prop per call, followed by deterministic technical preparation. The full prompts and generation records are in art/generation_records.json. Existing handoffs are unchanged.

Visual studies are not application captures. In-app clearance, projection and lighting acceptance remain with the devs.
