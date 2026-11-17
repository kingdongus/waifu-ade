# Swamp terrain asset guide

Eight PNGs accompany the art direction. Import them for a renderer trial using [asset_manifest.json](../asset_manifest.json). All have 128 × 128 canvases and descriptive names. Source sheets are preserved under `art/`; the PNGs are quadrant extractions reduced with nearest sampling. Generated alpha coverage is retained on bank sprites.

## Materials

| Asset | Use |
|---|---|
| `dry_fibrous_peat_128.png` | Dry supported ground; muted soil fibers and moss |
| `wet_olive_silt_128.png` | Mud around pools and damp transitions |
| `still_dark_water_128.png` | Quiet dark pool interior with sparse ripples |
| `fractured_violet_shale_128.png` | Exposed rock patches; adapt sampling orientation for underside faces |

These are opaque, unprojected material patches with top-left origin. Their dimensions do not change the existing 16 × 16 terrain-grid contract. A 128-pixel patch can cover a bounded 8 × 8 tile region, but slicing it into 64 tiles does not make those tiles interchangeable. No seamless edge guarantee is provided. Use geometric material masks and a seam-safe integration strategy before unrestricted repeat.

Ground uses the shared ground projection; it must not be pasted as an upright billboard. Keep material selection and UV coordinates fixed in island space throughout extent changes. Do not rotate water ripples arbitrarily or enlarge grain size with workload.

## Bank detail sprites

| Asset | Upper-lip anchor in canvas pixels | Use |
|---|---|---|
| `moss_capped_peat_bank_128.png` | (64, 64) | Selected front peat cuts |
| `moss_capped_shale_bank_128.png` | (64, 64) | Exposed front rock ledges |
| `hanging_root_bank_128.png` | (64, 44) | Damp front cliff segments with space below |
| `eroded_silt_bank_128.png` | (64, 44) | Low front banks beside silt |

Anchors are proposed attachment points near the central upper lip, not feet or collision origins. Canvas padding is intentional; never trim at import without updating anchors. The root sprite is a hanging cliff decoration, not ground vegetation. The supplied sprites face the viewer; they are not authored for back/side slopes. Do not rotate them around an island outline or stretch them to fill arbitrary edges.

Use straight-alpha RGBA with nearest sampling. Preserve source transparency; test the engine's alpha blend convention against light and dark backgrounds. Sprite geometry is cosmetic; derive support and nav from the terrain model. Do not build whole shorelines by repeating these fragments. Their fixed baked light direction makes arbitrary rotation unsuitable.

## Source and review images

- [Concept board](../art/swamp_identity_concept.png): aesthetic target and illustrative growth compositions; no measured camera, geometry or stable-object guarantee.
- [Asset contact sheet](../art/asset_contact_sheet.png): labeled preview at 2× nearest scale, not an import atlas.
- `ground_material_source.png` and `bank_fragment_source.png`: original generated 1254 × 1254 source sheets. Each quadrant is 627 × 627 before reduction.
- [Prompts](../art/PROMPTS.md): exact prompts used with built-in image generation.

The PNGs are integration prototypes with generated shading, not hand-cleaned exact-palette production tiles. Source colors approximate the target palette, and edge sprites retain fractional alpha. Review at actual application size before treating the art as final. No animations, emission masks, full shoreline autotile set or new foliage/fauna are included. Pool edge geometry and bank shading are specified as renderer-generated work.

## Existing library dependencies

The included reference manifests are snapshots; their paths resolve against the original assets library, not this handoff folder:

- Foliage: `static/biomes/All_14_Biomes_Foliage_Anchor_Fixed_v2/poison_swamp/`
- Existing terrain: `static/biomes/tiles/All_Eight_Remaining_Terrain_Biomes_16px_V1/Poison_Swamp/`
- Spires: `resonance_spires/`
- Fauna: retain the currently integrated swamp fauna and its existing placement contracts.

Use the existing corrected foliage anchors. Do not use the illustrative concept tree or crystal as replacement sprite sources.
