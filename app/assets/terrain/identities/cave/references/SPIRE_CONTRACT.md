# Developer Handoff — Resonance Spires V1

## Goal

Make each satellite island feel like part of the Hearth's shared energy network, while keeping the overworld interactive and the agent-state model authoritative.

## Asset and coordinate contract

- 14 biome identities, one *static* base sprite and one same-size emission mask per biome.
- Base and mask: `48 × 64` RGBA PNG, no decorative frames, width and height divisible by 16.
- Ground anchor: local **`[24,63]`**, measured from top-left of the 48×64 image.
- Wisp emission anchor: biome-specific local `wisp_origin` from `manifest.json`, measured from the *same top-left*.
- Spire world position: a **stable island-local origin**, never a newly recomputed bounding-box centre.
- Sprite top-left in world coordinates: `(islandOrigin.x - 24, islandOrigin.y - 63)`.
- Wisp origin in world coordinates: `spriteTopLeft + manifest.wisp_origin`.
- `forest` is the satellite forest identity. The unique Hearth island uses its existing central Beacon rather than this mini Spire.

**Invariant:** The spire world anchor must not change when the island gains or loses inhabitants, redraws its polygon, or changes its visual bounds. If islands can move as complete graph nodes, translate the *entire island* with its spire together; never translate the spire relative to its island.

## Layout / visual clear zone

- Reserve an uncluttered central sanctuary of ~40–60 world pixels radius around the Spire anchor, tuned to island size but capped so large islands do not develop vast empty centres.
- Characters and encounter slots live outside that sanctuary and can wander locally.
- Foliage placement avoids the Spire's screen-space footprint and the reserved walking lanes.
- Never draw the spire on top of terminal nameplates, worktree UI, tooltip regions, or mouse hit targets.
- The spire has **no collider**, but treat its occupied illustration footprint as a *decorative placement exclusion*.
- Use existing ground-contact shadow logic with the anchor. Do not bake a shadow into the sprite.
- Draw the Spire in world space, with pixel-art nearest-neighbour filtering and correct depth ordering; mask and base must use the same transformation matrix.

## Renderer-owned lighting

Render base art normally. Tint the white emission mask using the biome colour specified in the manifest, then add a small halo, rune pulse, and optional charging ring. Keep emission limited and visually distinct from existing attention markers and completion wisps.

Recommended state choreography (tune at normal world zoom):

| State | Trigger | Visual | Duration |
|---|---|---|---|
| Idle | No active work | Static base; optionally tiny resting inlay | indefinite |
| Active | At least one harness actively working on island | Gentle, low-intensity pulsing of masked inlay | indefinite |
| Charge | Authoritative successful work episode | Short intensity build / inner ring | 200–350 ms |
| Release | Following charge | Bright core pulse, then **existing completion wisp** from `wisp_origin` | 120–250 ms |
| Cooldown | Wisp is launched | Fade mask tint back to active or idle level | 300–650 ms |

**Never delay the underlying completion event or Beacon accounting while waiting for animation.** The visual ceremony is an optional acknowledgment of already-recorded work.

## Event mapping and independence from quests

- `episode_started` / `agent_working`: optional active state, no wisp.
- `episode_waiting_for_input`: lower pulse (do not confuse with attention-required icon).
- `episode_completed_successfully`: one charge/release, one visual wisp.
- `episode_failed`, `cancelled`, `disconnected`, or unknown outcome: no victory wisp.
- A quest may aggregate several episodes. Avoid double-counting the same work when the quest wrapper closes.
- Deduplicate using the authoritative `episode_id` / event ID. Make visuals best-effort, data idempotent.
- Concurrent successes may be coalesced into one larger visual pulse to avoid flashing; keep all underlying records.
- If the app reconnects after downtime, restore active/idle state from a snapshot; **do not replay old victory wisps**.

## Dynamic island size & zoom

- Spire authored size remains fixed at 48×64; do **not** stretch it with the island's radius or force it into a dynamic bounding box.
- Use the same camera transform as other world sprites. At distant zoom, tone down runtime emission intensity rather than enlarging or distorting the sprite.
- Island surface clipping masks should not chop the upper part of the Spire; only the lower terrain/contact region may be depth-occluded where appropriate.
- Emission glows should be layered above the base but below important UI and nameplates.
- In reduced-motion mode, show a brief static core brightness change instead of a moving ring/beam.

## Test cases / acceptance

1. A forest island grows 2→10 inhabitants then shrinks back to 2: Spire remains at identical island-local world coordinates.
2. The camera pans and zooms: mask and base stay pixel aligned; emission and wisp positions do not drift.
3. A crystal island and a volcanic island each use their own correct unlit art and coloured rune masks.
4. A direct (no quest) terminal episode completes successfully: Spire emits from core, existing wisp travels to central Beacon.
5. An episode fails/cancels: no completion pulse or wisp.
6. One quest wraps multiple agent episodes: no duplicated Beacon contribution when the quest itself closes.
7. Two successful episodes finish simultaneously: no excessive particle storm; event accounting is correct.
8. The Spire never consumes pointer input meant for characters or menu UI and remains distinguishable from enemy/combat effects.
9. No sprite changes dimensions or shifts its ground anchor when swapping biomes; both dimensions are multiples of 16.

## Suggested implementation order

1. Import `manifest.json`; draw static Spires at island origins.
2. Integrate existing central reserved-space and decoration exclusion rules.
3. Draw/animate emission masks with the renderer's current glow effect.
4. Redirect wisp emission source from island body to `wisp_origin`.
5. Wire authoritative agent episode completion events and test deduplication.
6. Validate dynamic growth and concurrent islands before tuning polish.
