# Abyssal Seafloor terrain asset guide

Use [asset_manifest.json](../asset_manifest.json) for eight integration-prototype PNGs. All use 128 × 128 canvases and straight-alpha RGBA. Original generated sheets and exact prompts are preserved. Quadrant extraction and nearest sampling prepare import files without creative repainting or alpha thresholding.

## Ground materials

| File in assets | Role |
|---|---|
| `abyssal_sediment_128.png` | quiet blue gray fine sediment with sparse current streaks |
| `reef_limestone_128.png` | muted pale gray green porous reef limestone |
| `vent_basalt_128.png` | dark blue charcoal basalt with subtle fractures |
| `shell_grit_128.png` | desaturated lavender gray shell grit in sparse clusters |

Materials are opaque, top-down and unprojected. Their origin is canvas top-left. Apply the shared ground projection, not billboard placement. Preserve world-anchored sampling during growth. These are finite patches, not certified seamless tiles or a complete terrain atlas. Do not arbitrarily repeat, rotate or stretch directional grain, panel seams or strata.

## Edge sprites

| File in assets | Role |
|---|---|
| `reef_shelf_edge_128.png` | porous pale reef shelf over dark sediment |
| `basalt_vent_edge_128.png` | blunt dark basalt ledge with subtle mineral stain |
| `sediment_bank_edge_128.png` | low blue gray sediment bank |
| `reef_buttress_edge_128.png` | unequal chalky reef buttress with a dark recessed underside |

Read each sprite's upper-lip attachment anchor from the manifest. The anchor is at the central visible lip, not at the bottom of the transparent canvas. It is a proposed art attachment point to review in the engine. Do not trim at import without adjusting it. Supplied fragments face the viewer; side/back faces require procedural shading or future authored variants.

Geometry owns collision and support. These fragments add detail only. Preserve transparent margins and hanging pixels; test front-edge depth ordering against actors. Sample nearest and use straight-alpha blending, or explicitly convert once to the engine's premultiplied convention. Generated fractional edge coverage is retained; inspect against light and dark backgrounds.

## Art sources and limitations

- [Concept board](../art/identity_concept.png): mood, landform and illustrative size studies; not an app screenshot, measured projection or stable-object test.
- [Contact sheet](../art/asset_contact_sheet.png): labeled 2× nearest preview; not an import atlas.
- `art/materials_source.png` and `art/edges_source.png`: original source sheets. Exact source rectangles are recorded in the manifest.
- [Prompts](../art/PROMPTS.md): built-in image generation prompts used for all three sources.

The generated images approximate the intended palette and have not been hand-cleaned to an exact indexed palette. The original flora/fauna and spire remain the runtime sources, even when similar objects appear in the concept. No new functional buildings, animation sheets, emission masks or orientation-complete terrain transitions are included.

## Existing library

Resolve foliage paths under `static/biomes/All_14_Biomes_Foliage_Anchor_Fixed_v2/abyssal_seafloor/` and spire paths under `resonance_spires/`. The package includes contract snapshots, not duplicate PNG libraries. Existing terrain files may use different directory capitalization; use their original manifests rather than constructing paths from the biome ID.
