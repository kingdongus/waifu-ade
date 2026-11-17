# Hearth v2 ruined sanctuary

A complete first art pass for the Hearth: seven redesigned destinations, four navigation monuments, a new Beacon and broken aperture, terrain and a sage canopy tree. The settlement is a partially functioning remnant of one magical sanctuary. Violet masonry, oxidized green surfaces and restrained spectral light replace the earlier orange-lit fantasy town.

## Start here

1. Inspect [the assembled Hearth](previews/hearth_composition.png), [the sprite overview](previews/asset_contact_sheet.png), and [the action map](previews/hearth_layout_annotated.png).
2. Read [the vision](docs/VISION.md) and [developer guidance](docs/DEVELOPER_GUIDE.md).
3. Import the environment PNGs under `runtime/` using `runtime_manifest.json`. Replace the legacy static Beacon drawing with [the five-stage Beacon system](beacon_growth/README.md), using `beacon_growth/manifest.json`. The old 19-file set remains for compatibility. All native exports are transparent and on canvases divisible by 16.
4. Use `layout.json` for the supplied composition. Begin with the complete island foundation; switch to procedural geometry when its composition and silhouette are matched.

## Package contents

The next shared satellite-island pass is specified in [Satellite terrain handover](docs/SATELLITE_TERRAIN_HANDOVER.md), with [review and acceptance checks](docs/SATELLITE_TERRAIN_ACCEPTANCE.md). These are developer instructions for the next implementation; the existing sprite package does not include a new satellite terrain renderer.

| File or directory | Purpose |
|---|---|
| `runtime/` | The actual game sprites to import |
| `runtime_manifest.json` | Native dimensions, ground anchors and action mapping |
| `layout.json` | Stable authored positions in a 1280 × 900 logical canvas |
| `palette.json`, `palette.png` | Eight agreed colors plus eight fixed midpoint shades |
| `docs/VISION.md` | Mood, architectural identity, composition and material rules |
| `docs/DEVELOPER_GUIDE.md` | Import, terrain, sorting, interaction, lighting, animation and acceptance views |
| `terrain_recipe.json` | Starting parameters for procedural island construction |
| `lighting_motion.json` | Explicit initial lighting and motion values to tune in the app |
| `beacon_growth/` | Five reversible growth stages, separated layers, emission masks, workload guidance and Rust controller example |
| `sprites/` | Preserved high-resolution generated source artwork; not the recommended direct imports |
| `masks/`, `manifest.json` | Source cutout geometry and processing metadata |
| `previews/` | Rendered examples assembled from the delivered art; not atlases |
| `sources/generation_log*.json` | Full prompts and generation provenance |
| `tools/` | Reproducible source import, preview and package validation scripts |

## Status and limits

The delivered runtime sprites have been rendered together and checked for transparency, dimensions, anchors and palette membership. The main composition shows the gathering Beacon stage; dormant and ascendant views are supplied separately. The preview is an offline assembly, not a screenshot from the Rust application. Source illustration shading is baked into the sprites; they are not physically neutral albedo or normal-mapped art. Dynamic light should be restrained and tested on these surfaces.

The foundation is a fixed, non-tileable sprite with decorative elevation. Cliff, stair, wall and paving pieces are non-tileable overlays. Procedural terrain, real elevation, navigation and live effects are specified for the developers; this package does not claim to implement them in the app. No character or enemy redesign is included in this Hearth environment pass.

All new work is contained in this `v2` folder. Earlier assets remain available unchanged.
