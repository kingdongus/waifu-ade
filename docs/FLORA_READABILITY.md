# Flora readability overhaul

The 15 handoff packages supply 158 exact replacement PNGs across all 14 biomes: the original eight-sprite desert pass and the 150-sprite remaining collection. Source manifests, guidance and validation reports are preserved under `docs/art/flora-readability`.

Run `node --disable-warning=ExperimentalWarning scripts/import-flora-readability.ts [handoff-root]` from the repository root to reproduce the import. The importer checks source hashes, dimensions, binary alpha, palettes, tight crops and bottom-row anchors. Authored sprite pixels are copied unchanged to `mod/companion/flora_readability`.

The separate readability catalogue overlays the existing ecosystem catalogue. Migration retains deterministic candidate identity and world contact. Revised supports conservatively cover authored footprints, the bottom contact pixels and the previous reservation. Clearance still protects terrain edges, obstacles, actor camps, routes and large silhouettes. A replacement that cannot fit falls back to the prior art at the same contact. Growth retains the existing schedule, with a safe stage ceiling; family frames share a common canvas without cropping. Desert variants are selected deterministically per candidate. Landmarks and structural props are not replaced.

Nineteen affected idle-light sources have sparse masks remapped to the new silhouettes. The importer explicitly identifies core/gill/aperture regions per subject, clips masks to opaque pixels, and retains source identity, tint, gain, radius and light origin relative to the ground anchor. It does not treat all bright pixels as emitters. The unchanged masks remain available for fallback art.

Validation includes ecosystem unit tests for registration, growth frame containment, ground support, deterministic migration, landmark persistence and mask alignment. `scripts/smoke-hearth.py` supplies `flora-{biome}` native renderer cases for all biomes, plus `flora-forest-night` and `flora-desert-zoom`. Recorded frames assert replacement art is present at native scale, stable contacts and valid growth mixtures.

This is an appearance update: density, island growth settings and growth timing are unchanged. Tight locations can deliberately retain previous flora artwork.

The 200% desert capture exposed missing rectangular terrain chunks even after a 30-second settle. Flora registration checks pass, but that capture is not a clean terrain-rendering visual pass; the terrain issue remains unresolved by this appearance-only change.
