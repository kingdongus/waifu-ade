# Asset and renderer guide

## Runtime files
rootmind_384.png:384×256 (texture density, not world draw width). rootmind_768.png:768×512 (2×). rootmind_1536.png:1536×1024 (4×). All are RGBA with genuine transparency, identical framing and no detached particles. Use the 768-space metadata regardless of chosen texture resolution. Do not trim each density independently.

pulse_paths.svg/png and hover_roots.svg/png are white alpha masks, each 768×512. Their strokes are hand-authored overlays registered against this specific sprite. Tint, blur and composite using the developer formulas. For native implementation, either render the path arrays in tools/effects.js OR use these masks; do not draw both. The exported pulse mask is 3 px wide and hover mask 2 px wide: use the vector paths for exact multi-width strokes, or approximate wider bloom by blurring the masks. Raster masks do not encode an entire finished glow. The interactive/GIF previews use the vector reference.

droplet.svg/png is 16×24 and mote.svg/png 8×8. The portable sampler draws equivalent procedural teardrop/diamond shapes at the listed particle sizes; texture-based renderers can use the supplied sprites. Their visible size should match the reference rather than their file resolution. Normal alpha blend; no hue-shifting of the whole base sprite.

## Source and visual limits
art/rootmind_source.png is the cleaned 1536×1024 generated source. Current generation prompt is art/revision4_prompt.txt; art/generation_prompts.txt retains superseded history. references/approved_concept.png is the approved v4 full-scene concept. It has no inset and is not a runtime asset. Source and exports were reviewed against light grey to check for dark matte contamination; no visible surrounding haze remains. Asset identity is soft lavender flesh, branching brain folds, thin sage roots, without any stone cap.

The interactive preview shows the sprite enlarged to make motion easy to review; actual world size is renderer-dependent. Recheck it at the real map zoom and sampling mode. Use normal sampling for fractional world transforms, or the app's established pixel-art policy at integral scale. Do not apply sharpening or shrink it into a toolbar icon; the latter needs a dedicated simplified design.

## Rebuild
Requirements: Node.js, sharp (SVG rasterization), ImageMagick 7 (sizing/GIF encoding), Python 3 (validation/packaging). No dependencies are needed to view the delivered HTML/GIF/PNG files.

1. node tools/build_assets.js regenerates SVG paths and metadata.
2. node tools/render_frames.js /path/to/temporary-frames emits 120 SVG frames using the same sampler as the HTML preview.
3. node tools/export_rasters.js /path/to/temporary-frames rasterizes effect masks and frames with sharp.
4. python 3 tools/encode_gif.py /path/to/temporary-frames encodes the 10 second GIF (8/8/9 centisecond frame-delay pattern).
5. node tools/test_effects.js and python 3 tools/validate_package.py validate the package.
6. python 3 tools/package.py refreshes checksums and the sibling handoff ZIP.

Base resolution exports are technical resizes of art/rootmind_source.png, not newly generated images. Preserve source alpha. Changing the source anatomy requires registering overlay paths and emitters again; these coordinates are not generic brain detection.

## Memories menu additions

Run `python3 tools/build_memory_icons.py` to rebuild icon crops, density exports, memory_icon.json and native-size sheets. The menu includes copied light-stone materials under assets/ui; source provenance is recorded in references/provenance.json. After any asset rebuild run `python3 tools/refresh_manifest.py`, then validate and package. UI concepts are preserved under menu/references; use the menu spec for actual component dimensions.
