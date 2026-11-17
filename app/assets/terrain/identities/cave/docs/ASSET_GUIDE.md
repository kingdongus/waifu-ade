# Cave terrain asset guide

Use [asset_manifest.json](../asset_manifest.json) for eight integration-prototype PNGs. All use 128 × 128 canvases and straight-alpha RGBA. Original generated sheets and exact prompts are preserved. Quadrant extraction and nearest sampling prepare import files without creative repainting or alpha thresholding.

## Ground materials

| File in assets | Role |
|---|---|
| `limestone_floor_128.png` | broad muted gray beige limestone plates |
| `cave_dust_128.png` | quiet desaturated warm gray mineral dust |
| `damp_calcite_128.png` | dark blue gray damp calcite with sparse dull streaks |
| `broken_slate_128.png` | charcoal slate facets with subtle layered cracks |

Materials are opaque, top-down and unprojected. Their origin is canvas top-left. Apply the shared ground projection, not billboard placement. Preserve world-anchored sampling during growth. These are finite patches, not certified seamless tiles or a complete terrain atlas. Do not arbitrarily repeat, rotate or stretch directional grain, panel seams or strata.

## Edge sprites

| File in assets | Role |
|---|---|
| `limestone_bench_edge_128.png` | layered limestone bench with chipped lip |
| `calcite_drip_edge_128.png` | low calcite ledge with short blunt drips |
| `slate_fault_edge_128.png` | offset dark slate fault ledge |
| `mineral_crust_edge_128.png` | dust capped pale mineral crust over gray stone |

Read each sprite's upper-lip attachment anchor from the manifest. The anchor is at the central visible lip, not at the bottom of the transparent canvas. It is a proposed art attachment point to review in the engine. Do not trim at import without adjusting it. Supplied fragments face the viewer; side/back faces require procedural shading or future authored variants.

Geometry owns collision and support. These fragments add detail only. Preserve transparent margins and hanging pixels; test front-edge depth ordering against actors. Sample nearest and use straight-alpha blending, or explicitly convert once to the engine's premultiplied convention. Generated fractional edge coverage is retained; inspect against light and dark backgrounds.

## Art sources and limitations

- [Concept board](../art/identity_concept.png): mood, landform and illustrative size studies; not an app screenshot, measured projection or stable-object test.
- [Contact sheet](../art/asset_contact_sheet.png): labeled 2× nearest preview; not an import atlas.
- `art/materials_source.png` and `art/edges_source.png`: original source sheets. Exact source rectangles are recorded in the manifest.
- [Prompts](../art/PROMPTS.md): built-in image generation prompts used for all three sources.

The generated images approximate the intended palette and have not been hand-cleaned to an exact indexed palette. The original flora/fauna and spire remain the runtime sources, even when similar objects appear in the concept. No new functional buildings, animation sheets, emission masks or orientation-complete terrain transitions are included.

## Existing library

Resolve foliage paths under `static/biomes/All_14_Biomes_Foliage_Anchor_Fixed_v2/cave/` and spire paths under `resonance_spires/`. The package includes contract snapshots, not duplicate PNG libraries. Existing terrain files may use different directory capitalization; use their original manifests rather than constructing paths from the biome ID.
