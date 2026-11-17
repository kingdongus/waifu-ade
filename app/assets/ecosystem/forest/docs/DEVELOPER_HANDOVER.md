# Developer handover

## Load and place
Use asset_manifest.json for each PNG's dimensions, source-pixel ground anchor, proposed support footprint and role. Image origin is top-left. Place image top-left at projected ground anchor minus sprite anchor times the shared art scale. The anchor y is the last image row. Do not re-center images or append transparent rows to fit an old cell. Dimensions deliberately need not be multiples of 16.

If internal atlasing is required, extrude a transparent sampling gutter outside the source rectangle and retain the original dimensions/anchor. Runtime collision and support must not use that gutter or the sprite's full rectangular canopy bounds. Use nearest filtering, stable camera snapping consistent with the app, straight alpha input and exactly one premultiplication according to the existing renderer. No baked shadow disk is present; retain or derive runtime contact shadows from support geometry.

## Migration
migration_map.json covers all 20 old forest clutter assets. Keep instance IDs and world anchors. Some old appearances are retired and consolidated into a forest-native family; this is not a demand to spawn extra objects. Before replacing an instance, test the new footprint, projected silhouette and current actor clearance. If it would occlude the core or block required movement, use an eligible smaller form within that family or defer that specific replacement until safe. Do not silently reroll the island or move occupied objects.

New landmarks require a separately persisted optional slot. They do not replace every old oak and are not an extra stage in the three-stage oak growth chain. The proposed eligibility, rarity, dwell and hysteresis are in placement_profile.json and must be reconciled with the existing extent system. Support loss overrides decorative persistence. Fade before ground withdrawal, and never retain floating roots over unsupported void.

## Ecological growth
Retain the authoritative workload-derived extent, stable identity keys, ordinary tree stage thresholds and queued adjacent transitions from the copied prior ecology profile. Bind oak/pine/birch and fern to the new explicit chains in placement_profile.json. Each stage has a different source canvas and anchor: crossfade at a common WORLD ground point, not a common image corner. Test crown and support clearance before promotion. Larger characters require live footprint-based route clearance, plus projected torso/head readability checks.

Retire the old fern root_moss_patch companion slot only if it is no longer needed; otherwise keep the existing terrain moss/decal system. This package does not introduce a new moss-decal sprite. Deadwood never replaces a living actor or tree as a consequence of work completion. Ordinary clutter still follows the existing grove/understory/deadwood eligibility rules. The new landmarks do not grant progress and do not age with wall-clock time.

## Actor clearance and occlusion
Keep existing navigation semantics. Manifest footprint ellipses are starting probes for decorative support reservation, not automatically new colliders. Preserve the largest current actor's movement and encounter clearances; do not infer actor radius from its tall sprite. The reference route-width probe is twice maximum ground radius plus 8 art units, unless the existing rule is larger. Also protect the projected core and labels from canopy overlap.

A landmark should frame a character, not cover it. Place it toward rear or lateral shoulders. Use the existing foreground-occlusion treatment when required; avoid inventing new hiding behavior. The root arch is a single sprite with a transparent opening: do not assume walk-through navigation or independent front/back layering from that hole. If the app needs actors to pass through, split rendering/depth and author collision separately before enabling that behavior.

## Lighting continuity
Use the base PNGs as material textures in the existing dynamic-light pipeline. They contain palette-limited highlights but no haze or broad glow. Never replace day/night illumination with a fixed dusk tint. emission_manifest.json supplies new geometry-matched R8 masks for the fungi and log. Opaque black means off, white means full coverage; read the red channel as linear data, not the mask PNG alpha. Masks intentionally retain the matching sprite canvas and may have black bottom rows—do not trim masks independently.

Bind the existing primary fungi and secondary log idle-light IDs to the new matching asset instances and masks. Retain one primary and one secondary maximum, plus the existing spire; do not emit from every colony. Legacy red-toadstool slots may reuse the colony appearance but are NOT automatically eligible light sources. Retain the zero-work baseline, source/receiver clipping, owner fade and reduced-motion rules from the existing lighting integration. Do not stack old and new masks. Thin source pixels add emission; small pools illuminate supported receiving surfaces, never void, UI or neighboring islands.

## Preview limits and acceptance
The scale and island previews use the delivered assets. Island shapes are fixed offline composition studies, not new terrain algorithms or app captures. Day/dusk plates demonstrate material readability; dusk emission is a reference composite, not production dynamic lighting/occlusion. No Rust build or live app integration was tested.

Verify all sizes, all growth transitions, small/medium/large terrain extents, 96px/160px height probes AND the actual largest actors, day/dusk/night, camera zoom, landmark support, source disappearance, foliage occlusion and idle light behavior. Asset validators prove tight bounds, palette, hashes and mask registration; they do not prove gameplay clearance. Do not ship a blanket replacement without testing crowded saved islands.
