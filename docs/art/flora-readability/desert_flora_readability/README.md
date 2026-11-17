# Desert Flora Readability

A standalone readability pass for the four recurring flora forms visible in the supplied desert screenshot: agave, sunbaked grass, dry brush and barrel cactus. Eight individual, tightly cropped PNGs provide two distinct silhouettes for each family. No transparent bottom padding.

[Open the before/after viewer](previews/index.html) · [Normal zoom](previews/before_after_100.png) · [200% zoom](previews/before_after_200.png) · [Size-matched comparison](previews/size_matched_100.png)

The terrain is an untouched empty swatch sampled from the supplied screenshot. Before and after use the same terrain, eight ground anchors and placement density. Before uses the previous handoff sprites; after uses the new assets. The additional height-matched comparisons separate better drawing from changed scale. These are controlled on-terrain studies, not altered app screenshots or live-engine captures.

100% means one sprite texel per output pixel; 200% is exact nearest-neighbor doubling. The screenshot's device-pixel ratio and camera transform are unknown. These previews do not claim to reconstruct its exact viewport scale.

- [Vision](docs/vision.md)
- [Developer guidance and mapping](docs/developer_guidance.md)
- [Asset manifest](asset_manifest.json)
- [Validation](docs/validation.json)
- [Saved generation prompts](art/jobs.json)

Art was made with built-in image generation, one source per sprite, then prepared at native size with hard alpha, exact palette quantization and tight cropping. Original generated sources are in art/; only assets/ contains runtime PNGs. Rebuild with Python 3 and ImageMagick 7 using tools/build_assets.py and tools/build_previews.py. No third-party Python packages are required.

This package does not replace saguaro growth stages, mature 80px agave, dune flowers, dead trees, rocks or landmarks. The compact and spreading agaves target the existing young and developing slots; the other pairs are shape variants, not new growth stages. Existing handoffs are untouched.
