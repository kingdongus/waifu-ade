# Ambient Life — Behaviour State Machines

All behaviours are *visual only* and their state is local to the environment renderer. Nothing in this document affects the agent harness, work completion, quests, combat, HP/MP, or rewards.

## Wanderer

`rest (idle, randomized 3–8s) → walk toward a nearby safe point (move) → rest (idle) → occasional signature animation → rest`

Target distances should generally be 8–36 px at native world scale. Do not choose long cross-island destinations. Return or idle when blocked.

## Percher

`perch (idle, randomized 8–24s) → occasional takeoff (signature) → hop/relocate to another perch (move) → settle (idle)`

If no alternative perch exists, remain at the original point; do not fly indefinitely into the void.

## Drifter

`hover near anchor (idle) → drift a few pixels (move) → occasionally land/fold wings (signature) → hover`

The Crystal Moth does not require a ground collider. Keep hover bounds well inside the island silhouette.

## Animation contracts

- `idle`: repeatable.
- `move`: repeatable while the controller moves the sprite through world space.
- `signature`: one-shot; when it completes, return to idle.
- `frameDurationMs` is specified per animation in `manifest.json`.
- Flipping for left direction is performed at runtime; no duplicate art is included.

Motion and animation are separate. **The sprite sheet does not itself perform world translation.**
