# Reusable assets

artifact_catalog.json is the source of truth for 128 IDs and image paths. Every artifact has a transparent, centered 128px master plus 40, 80, 48 and 96px exports. Masters fit within a 116px bounding box; transparent padding prevents edge clipping. Generated art is raster illustration, not hand-edited pixel art. Use the supplied size/density pair with normal image sampling.

Art direction: weathered ivory, slate/lavender stone, moss/patina, old brass and muted jewel accents. Distinct whole-object silhouettes carry identity: tablet, key, lens, seal, bell, vessel and so on. The image does not promise a text category, rarity, permission or scope.

The 40px version is the approved minimum. Do not reduce it to a 16px glyph or judge it only at 200%. Use the neutral title/selection UI if a smaller representation is unavoidable. Original atlases are authoring sources, not runtime sprite sheets; export cells individually to prevent neighboring art from bleeding in.

## Stone components
asset_manifest.json gives exact pixel dimensions and top/right/bottom/left slices. frame_light and panel_recess use 16px source slices drawn with 8px borders. Stone buttons and ivory hover overlay use 16/18/16/18 source slices drawn with 10px borders. Fill the stone panel/button center; the glow overlay is border-only. Keep corners fixed and stretch edges/center. key_items.png draws at32px (64px source). selection_inlay.png is an optional inherited accent; the preview uses a CSS ivory selection border instead.

## Reproducibility and provenance
art/generation.json holds four ordered 32-image prompts/names. art/sheets contains four cleaned source sheets and one targeted readability sheet. art/readability_overrides.json records the exact nonuniform source crops for 15 revised icons. art/readability_prompt.txt and background_cleanup_prompt.txt record additional image-generation edits. tools/build_assets.py performs only technical cropping, centering and scaling. references/approved_layout.png records the approved row/detail composition. references/provenance.json identifies copied UI sources and generated file hashes. checksums.sha256 covers packaged files except itself.
