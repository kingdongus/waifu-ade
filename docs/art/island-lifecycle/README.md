# Island Lifecycle & Materialization

Standalone forest and crystal developer handoff. Islands gain and shed peripheral ground while their established landmarks remain fixed in world space and at native scale.

Open [the animated comparison](previews/index.html) or [the overview sheet](previews/lifecycle_overview.png). There are four 12-second studies for each biome: emergence, growth, contraction and dissolution. Playback is opt-in; clips reset when replayed and are not seamless loops. Each study holds the camera and dusk light fixed.

- [Vision and timing](docs/vision.md)
- [Developer guidance](docs/developer_guidance.md)
- [Lifecycle settings](lifecycle_profile.json)
- [12 individual effect PNGs](asset_manifest.json)
- [Rust size-controller reference](tools/lifecycle_controller.rs)
- [Validation results](docs/validation.json)

The protected terrain core includes the landmark's full support footprint and a margin. Peripheral props keep their original anchors; they fade in only after support exists and retire before it recedes. Zero activity retains the smallest supported island. Disappearance requires a separate lifecycle signal.

This is an offline timing and geometry study, not a live application implementation. Terrain is schematic. Existing scenery PNGs are copied unchanged from the approved ecosystem handoffs; this package does not replace their art. New assets are small white coverage masks for root-like binding traces, facet stitches and edge fragments, tinted at runtime. Fixed FX canvases intentionally retain registration borders.

Rebuild previews on macOS with Python 3, ImageMagick 7 and Swift/AppKit by running `python3 tools/build_previews.py`. Source geometry and all reference imagery are included. `tools/build_assets.py` rebuilds the procedural FX masks and tinted preview copies. Run `python3 tools/validate.py` after rebuilding to check geometry, source-frame motion, assets and Rust tests. Frame PNGs are excluded from the ZIP to keep the handoff compact. These preview tools are not runtime dependencies.
