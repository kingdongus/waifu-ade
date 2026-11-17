# Resonance Spires V1 — Satellite Island Landmarks

## Contents

- `sprites/base/` — 14 transparent, **unlit** biome spire illustrations, one per satellite biome; 48 × 64 RGBA PNG.
- `sprites/emission_masks/` — 14 matching 48 × 64 RGBA PNGs. White opaque pixels define areas eligible for renderer-driven glow; transparent pixels remain dark.
- `manifest.json` — file IDs, colours, image dimensions, ground anchors, and emission origins.
- `previews/` — enlarged nearest-neighbor QA contact sheets and optional runtime lighting demonstrations. Previews are **not** game assets.
- `docs/DEVELOPER_HANDOFF.md` — placement, island resizing, event mapping, animation, and acceptance tests.
- `docs/INTEGRATION_EXAMPLE.ts` — renderer-agnostic TypeScript positioning and state-management example.
- `QA_REPORT.json` — automated checks and scope limitations.

## Design principles

Each rendered **satellite island** has exactly one miniature Spire, fixed to its stable island-local logical origin. The Hearth itself keeps its existing full-size Beacon; it does not receive a mini Spire. Island geometry grows and shrinks *around* the Spire. The Spire is a decorative, pass-through world object, not a button or collision obstacle. Keep an uncluttered central ring so agents and enemies remain readable.

Every Spire has a distinctive biome material and a recognizable bright central inlay. The base PNG contains **no glow, beam, radiating particles, or animation**. Inlay colours are part of its material design. Apply glow via the mask at runtime, and emit existing completion wisps from `wisp_origin`, not from the island boundary.

Default state sequence: **idle → active (optional, if agents work) → charge → release → cooldown → idle**. Only a *confirmed* successful agent-work outcome may cause the release/wisp sequence. Unfinished work may show the subtle optional active treatment; it must not be misrepresented as earned progress. Quest association is optional. Work completed directly in a harness counts under the same event source, and completion must not be counted twice when a wrapper quest also closes.

## Asset quality notes

These are first-pass 48 × 64 game-ready exports from our generated concept illustration, re-framed without aspect-ratio stretching, with surrounding backdrop removed and hand-defined local emission regions. They are intentionally kept lightweight for tiny island views; some fine pixel edges may deserve an individual manual cleanup pass when viewed at very high zoom. Validate visual scale in the actual application.
