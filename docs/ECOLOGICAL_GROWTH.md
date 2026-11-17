# Ecological growth

The native Hub uses the 14 `*_ecological_growth` handoffs from the v2 asset delivery. Thirty plant families share one reversible growth model. The importer copies 60 supplied PNGs unchanged, generates one mirrored moss patch, and records source SHA-256 hashes, alpha bounds, dimensions and anchors in `app/assets/ecology/catalogue.json`. Mature endpoints continue to use the existing biome library.

```sh
node scripts/import-ecology.ts /path/to/v2/handoffs
cargo test --manifest-path app/Cargo.toml -p companion-hub --offline
python3 scripts/smoke-hearth.py ecology-forest-cycle ecology-swamp-held ecology-forest-night
cargo run --manifest-path app/Cargo.toml -p companion-hub --example ecology-proof -- /tmp/ecology-verified
```

## Size and identity

Ecological input is `clamp(0.22 + (requested_radius - 240) / 600, 0, 1)`. The requested radius encloses target camp homes plus target camp radii and the existing 28-unit margin. It does not use elapsed time, actual eased terrain extent, or land retained to support occupied camps. Existing work accounting, spire energy, worker routes and island shape seeds are unchanged.

The versioned `ecology-v1` stream determines fixed neighborhood cells, candidate IDs, species, roots, mirror choices and threshold offsets. This intentionally changes the previous vegetation layout once when adopting this generation version. Rebuilding or resizing a given island never rolls new candidates. Reload settles deterministically to the requested extent rather than replaying accumulated promotions.

Primary neighborhood slots favor the supplied growth families; fixed accent species and understory retain their biome identities. Growth chains receive a fixed scale capped at 80% of the neighborhood reservation budget, ensuring broad species remain reachable. Each candidate reserves its maximum aligned silhouette before support filtering, so maturing cannot displace its neighbors. The profile coverage fraction bounds the local reservation budget; this is a conservative neighborhood rectangle budget, not a measured union of opaque pixels over the whole island. Existing terrain-specific habitat rules and protected camp clearings still apply. Ceiling assets require hosts and remain excluded.

## Transitions and rendering

- Hidden → early → developing → mature thresholds: 0.14 / 0.44 / 0.76; forest: 0.12 / 0.42 / 0.75. Two-stage fern uses the first and last forest thresholds.
- Stable per-candidate threshold offset ±0.04, hysteresis ±0.025, continuous promotion dwell 3 seconds and demotion dwell 2 seconds.
- Adjacent-stage 450 ms dissolves, at most four active dissolves per island. Interrupted transitions reverse from their current mixture. Reduced motion uses static switches with the same eligibility and dwell rules.
- Subordinate growth slots have stable early/developing ceilings; feature slots can reach maturity. Companion ground cover uses the handoff thresholds.
- Logical updates run every 80 ms independently of drawing/culling. A changed quantized mixture invalidates only scenery, not terrain.
- Sources are aligned using each stage's anchor, premultiplied and combined into one raster before lighting. Thirty-two mixture steps share the existing bounded pixel cache. Art stays upright, pixel sampled, and receives the restored dynamic lighting without adding emitters.
- Growing plants receive live contact shadows. Logical support withdrawal removes them immediately; rendering additionally checks the currently uploaded terrain outline, preventing a new root from appearing ahead of terrain upload.

Fauna uses fixed scenery as perch hosts. Growing families are excluded from perch selection, including mature forms, until explicit host binding can track canopy transitions. Ground and hovering fauna retain their existing safe placement and movement rules.

## Fuller initial islands

Six fixed inner/rear neighborhoods stay available on sparse seeds, and one ground slot per neighborhood favors permanent baseline cover. All candidates still pass support and habitat filters. Rejected oversized forms do not consume their smaller neighbors’ coverage budget.

Outside those starter neighborhoods, satellite selection rises from `0.43 × habitat density` to `0.52 × habitat density` (about 21% more attempts). The shared island flora budget increases 15%. These are budgets, not guaranteed visible counts: habitat, coverage and camp clearings can reject candidates. Ambient fauna budgets rise to three on smaller islands and four above 300,000 units of habitat area; species maxima, valid habitats and the existing simultaneous movement limit still apply.

## Validation

The core suite includes deterministic support/identity round trips across 20 seeds in every biome, reachability of all 30 growth families, all 89 stage frames and their mirrored alignment, premultiplied alpha checks, threshold jitter, interrupted dwell, repeated blend reversal, immediate support withdrawal, reload, reduced motion, and a simulated ten-minute small-island idle period. The existing ambient, navigation, terrain, combat and work-accounting tests remain part of the same suite.

Native smoke cases are named `ecology-<biome>-small`, `-medium`, and `-large` (1, 6 and 20 workers). The selftest-only `WAIFU_ECOLOGY_SEED` override supports reproducible alternative island seeds. World recordings include candidate IDs, families, roots, mixture weights and requested radius; the smoke validator checks fixed roots/species, normalized mixtures, at most four blends, worker support and eventual terrain settling.

Review output is stored under `/tmp/ecology-verified`: rows in each `review-<biome>.png` are seeds `birch`, `fern`, `moss`; columns are small, medium, large. `chains/` contains native-pixel stage and half-blend proofs with cyan root markers (normal above mirrored). These offline alignment sheets supplement native screenshots; they do not simulate the native lighting pass.

Completed review on the development Mac: 105 Rust tests, 339 JavaScript tests, TypeScript checking, native release build and 134 native smoke cases passed. The native matrix covers all 14 biomes × three sizes × three seeds. Additional cases cover reduced motion, disconnection, occupied shrink and dawn/day/dusk/night. Final settled diagnostic samples contained up to 77 candidates with ecology ticks between 0 and 24 μs; these are sampled CPU update timings, not peak GPU/frame-time guarantees.

The 46-second forest cycle recorded 187 native frames, requested radius 236.16 → 588.65 → 236.16, and all oak/pine/birch stages plus both fern forms. Its observed peak was three simultaneous blends. The occupied-swamp recording kept actual radius 424.71 while requested radius fell to 330.43, with supported workers throughout. Frame sequences, JSON diagnostics and local `review.html` playback are in the respective `motion/*-frames/` directories. Playback uses an approximate fixed cadence; the captured native frames are authoritative.
