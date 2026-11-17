# Developer guidance — Crypt

## Replace by stable asset identity

Each assets/<id>.png maps one-to-one to the same prior ID in crypt_ecosystem_art_overhaul. The package's scope.json lists revised and retained IDs. Keep persistent instance IDs, growth state, world anchors and deterministic selection seeds. Do not touch retained landmarks or unrelated rocks/buildings/devices.

Every ordinary principal growth family selected here includes its young/developing/mature members, or the equivalent sapling/juvenile/mature forest sequence.

## Ground contact and rendering

Use the new anchor_px, not the old cropped image center or prior pivot. Draw at projected_ground - anchor_px × scale. All PNGs are tight on all four sides; the last row has opaque pixels and there is no bottom padding. The supplied pivot follows the lower contact run. Do not introduce an automatic baseline offset because source artwork previously had one.

Native scale stays 1. Preserve the existing camera projection and ground-position sort key. Nearest-filter pixel sprites. Camera 200% means 2 logical pixels per asset texel before device-pixel scaling; avoid confusing generated source resolution, native sprite dimensions and physical screen pixels. Use the application's normal final screen-grid snap without quantizing persistent world positions.

## Support and layout

Footprint radii are proposed decorative reservations, not gameplay colliders. Review trunks/feet and any wide multiple-root form before adopting them. The original footprint metadata remains in references/prior_manifest.json. Some silhouettes broaden at unchanged height: verify terrain support and overlap clearance before introducing them. If a replacement cannot fit, retain the old instance temporarily or reserve a compatible placement; never slide an established landmark or actor to fit a decorative sprite.

Preserve existing ecology density, stage thresholds and stable growth anchors. Only activate a new-stage silhouette when its support footprint fits. Fade outgoing peripheral ecology before terrain contracts. Do not reseed plants on zoom, weather changes or size updates.

## Light and emission migration

This handoff changes base-color silhouettes. Old emission masks cannot be overlaid at their old texture coordinates, even when asset height is unchanged. Retain existing world-space idle light sources and their scheduling; do not disable idle illumination as a side effect of swapping art. Remap any per-pixel emission to the actual new aperture/gill/flower core after reviewing it in-engine. A prior emission manifest is included where available for that audit; its coordinates are reference only, not validated new emission data.

Do not classify every pale pixel as emissive. These previews demonstrate base-art readability, not a rebuilt light-mask package. Preserve weather/resonance behavior, avoid additive halos around the whole sprite, and keep UI above scenery. Bloom must not erase the stronger silhouette achieved here.

## Placement character

Keep mature trees as occasional upper-canopy structure, medium flora in loose sheltered groups, and low flora as sparse ground punctuation. Retain this biome's existing terrain eligibility rules: flora belongs on its approved soil, sediment, host stone or planted sockets. No generic radial scatter across cliffs, water or encounter lanes.

Use stable sprite variants only where a prior variant system exists. Growth stages are not random appearance variants. Avoid mirroring asymmetrical upper-left material lighting to manufacture variety. Preserve negative space for large enemies and labels.

## Assets and preview provenance

Runtime assets are binary-alpha RGBA PNGs with exact palette colors. Original generated sources, prompts and generation records live under art/ and are not runtime inputs. tools/build_package.py reproduces the native sprites and test panels from these sources; no image-generation service is needed to rebuild.

The comparison uses two existing biome material swatches where available, tiled into a fixed review stage. Tiling here is a test background, not a proposed terrain algorithm. Before and after use identical anchors, density and material pixels. Both sides target the prior native heights. Tight alpha trimming leaves weeping_mourning_willow_developing at 108 px rather than 109 px; use its supplied ground anchor and do not compensate with a scale change. The 200% files are exact nearest-neighbor doubles. HTML keeps the full image dimensions and permits horizontal scrolling rather than silently fitting oversized panels.

## Acceptance checklist

- Review at native size over both material values, then at 200% for edge quality.
- Confirm tight bounds, binary alpha, palette membership, native height and ground-anchor metadata using tools/validate.py.
- Swap an existing instance in place: its world anchor, sort key and ID must remain stable.
- Check growth-stage transitions, wider support needs and current terrain eligibility masks.
- Test day/dusk/night and remap emissive cores without losing idle lights or adding new unapproved ones.
- Test camera zoom/DPR, giant actors, labels and occupied encounter areas.
- Check growth/contraction: no pop to new random positions and no unsupported visible feet.

Live-engine integration is not performed by this asset handoff. Geometry, lighting and gameplay acceptance remain with the developers.
