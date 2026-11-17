# Swamp terrain identity

Make the poison swamp recognizable through dark connected pools, fibrous peat banks and broken shale shelves before adding any vegetation. Terrain features determine material, habitat and safe worker space together.

This is a new, standalone topic handoff. It does not replace or modify the Hearth, Beacon-growth or shared satellite-geometry packages.

## Start here

1. [Art direction](docs/ART_DIRECTION.md) defines the visual target.
2. [Developer handover](docs/DEVELOPER_HANDOVER.md) specifies generation, placement, growth and rendering.
3. [Asset guide](docs/ASSET_GUIDE.md) explains the eight supplied prototype PNGs and their limits.
4. [Acceptance checks](docs/ACCEPTANCE.md) define the return review.

![Swamp visual target](art/swamp_identity_concept.png)

The concept includes illustrative small, medium and large compositions. These are art studies, not screenshots or deterministic growth tests. Preserve the existing spire and foliage assets in the application; their drawn counterparts in the concept are mood references.

## Deliverables and status

- Four 128 × 128 ground material patches and four transparent 128 × 128 bank-detail sprites, listed in [asset_manifest.json](asset_manifest.json). These are importable integration prototypes, not a seamless tile set.
- [swamp_profile.json](swamp_profile.json): proposed engine-neutral tuning values, with units and safety priorities. It is not a Rust configuration API already supported by the app.
- Source art, contact sheet, exact [generation prompts](art/PROMPTS.md), and local snapshots of existing integration contracts.
- [QA_REPORT.json](QA_REPORT.json): file-level validation. Live navigation, performance and growth behavior require developer implementation and review.

Use the shared satellite generator and its selected projection. This package adds the swamp profile, material regions and habitat rules. The existing asset library is still required; reference manifests retain library-relative paths. No new buildings or fauna are supplied.
