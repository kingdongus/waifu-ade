# Cyberpunk City — Ecosystem Art Overhaul

Standalone handoff · 16 individual clutter PNGs · three rare landmark alternatives

Derelict infrastructure quietly reclaimed by synthetic vegetation. Muted indigo concrete with rare cyan lenses and magenta leaf accents; no advertisements.

[All pieces review](previews/all_pieces_review.png) · [Native scale lineup](previews/scale_lineup.png) · [Individual assets](previews/catalog.html) · [Growth families](previews/growth_families.png) · [Day/dusk stages](previews/ecosystem_stages.png) · [Legacy comparison](previews/before_after.png)

## Integrate
Read [art direction](docs/VISION.md), [developer contract](docs/DEVELOPER_HANDOVER.md) and [legacy audit](docs/MIGRATION_AUDIT.md). Load asset_manifest.json, placement_profile.json, migration_map.json and emission_manifest.json. Every runtime clutter piece is its own transparent PNG in assets/. No sprite sheets are supplied. Zero transparent bottom padding, binary alpha and a fixed biome palette are validated.

Two established families each have young/developing/mature art. Three large landmarks are alternatives, never simultaneous default clutter. Seven additional props and accents complete the local palette. All 20 legacy visuals have an explicit migration decision. Source/host/terrain behavior is not changed by retiring a decorative appearance.

The handoff contains prepared runtime assets, previews and guidance. Full built-in image-generation prompts are recorded in art/generation_records.json. Original generation images, which have larger source canvases, are supplied in the optional sources archive; they are not runtime assets. Extract sources beside this package to run tools/prepare_assets.py. Use Python 3 and ImageMagick to run tools/validate_assets.py. Existing handoffs are unchanged.

Preview scenes are fixed composition studies with schematic ground, not live app captures. Production placement, lighting, occlusion, saved-island migration and actor clearance require dev validation.
