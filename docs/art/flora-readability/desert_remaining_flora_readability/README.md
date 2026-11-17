# Desert Flora Readability

Standalone handoff: 6 individual cropped PNG replacements, preserving named growth stages and native heights. Every runtime sprite has binary alpha and no transparent bottom padding. Existing landmarks and primarily structural props are retained; see [the exact scope](scope.json).

[Compare normal and 200% views](previews/index.html) · [Normal comparison](previews/before_after_100.png) · [200% comparison](previews/before_after_200.png)

- [Vision](docs/vision.md)
- [Developer guidance](docs/developer_guidance.md)
- [Assets and anchors](asset_manifest.json)
- [Validation](docs/validation.json)
- [Generation prompts](art/jobs.json)

Before and after use identical anchors and existing biome terrain material swatches. 100% is one asset texel per output pixel; 200% is an exact nearest-neighbor double. These are controlled art comparisons, not live app captures or replacement terrain layouts. Native-height comparisons isolate the drawing change; source growth stages are not arbitrarily enlarged.

Only assets/ contains runtime PNGs. Images were made with built-in image generation, one source per sprite; prompts and generated source files are included in art/. Preparation rejects low-alpha fringe, samples at native resolution, quantizes to the approved biome palette, and tightly trims the result. New ground pivots are supplied.

Rebuild using Python 3 and ImageMagick 7: `python3 tools/build_package.py`, then `python3 tools/validate.py`. No third-party Python packages are required. The Arial path in the preview tool may require adjustment on another platform.

This package completes the six remaining ordinary desert flora assets. It supplements, rather than replaces, the earlier eight-sprite Desert Flora Readability handoff.
