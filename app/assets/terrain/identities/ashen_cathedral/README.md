# Ashen Cathedral terrain identity

A fractured ceremonial floor buried under pale ash, its linear ribs and dark stone suggesting a lost monumental structure.

This standalone handoff adds a biome-specific terrain profile to the shared satellite geometry system. Existing flora, fauna, one spire and workload semantics remain in use. No new functional buildings are introduced.

## Read in order

1. [Art direction](docs/ART_DIRECTION.md)
2. [Developer handover](docs/DEVELOPER_HANDOVER.md)
3. [Asset guide](docs/ASSET_GUIDE.md)
4. [Acceptance checks](docs/ACCEPTANCE.md)

![Ashen Cathedral visual target](art/identity_concept.png)

## Concept interpretation

Read [the art review notes](docs/CONCEPT_REVIEW.md) before translating illustrative height, framing or glow into runtime geometry.

## Included

Four ground material patches and four transparent edge sprites, all on 128 × 128 canvases; source sheets; a concept board with illustrative growth studies; [asset manifest](asset_manifest.json); [terrain profile](terrain_profile.json); local reference contracts; [prompts](art/PROMPTS.md); and [file QA](QA_REPORT.json).

The art is an integration prototype. Materials are finite patches, not certified seamless tiles. Concept growth studies are compositions, not validated deterministic geometry or measured camera calibration. The existing asset library is required; paths inside reference manifests remain library-relative. Developer implementation and live review are required for navigation, timing, performance and growth correctness.

This package is independent of other biome packages. Existing Hearth, Beacon, swamp and shared geometry handoffs are not modified.
