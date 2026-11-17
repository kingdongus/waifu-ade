# Ashen Cathedral Weather & Surface Response — direction

Wide, slow descending ash with a sideways wobble; extinguished flakes, not a shower of orange sparks.

## The three conditions

| Condition | Treatment |
|---|---|
| Calm | Six faint ambient motes; almost absent ground veil. Idle light is unchanged. |
| Ash Hush | Restrained local veil; no event particles. Open center and silhouettes remain readable. |
| Cinder Snow | 48 maximum reference particles using `ash` motion; reduced veil and sparse foreground coverage. |

## Surface identity

Ash expires on first solid contact. No wet sheen, soot repainting, or persistent accumulation in this first pass.

No persistent terrain response is introduced. Flecks fade instead of painting permanent layers or silently changing walkability.

## Restraint

Use #99958F from this biome's existing palette as the effect tint. Individual event specks peak at 0.23 opacity, rear particles at 0.17; mist patches peak at 0.105 before mask coverage. Foreground veil is capped at 0.026. These are starting values, not additive allowances on top of the existing world atmosphere. Prefer fewer visible specks to brighter ones.

Weather should be perceptible during a pause but secondary to terrain, landmarks, enemies and resonance flow. Keep a stable, feathered clearance around actors, health labels, beacon and active combat. Avoid lightning, camera shake, flashing glints and abrupt fog changes. Do not drive weather from work completion or combat tiers.

## Preview boundaries

The same approved scenery, camera, scale and dusk multiplier appear in all three previews. A small fixed beacon light is illustrative and identical across states. The offline renderer does not reproduce the application's full lighting, receiver depth, water reflections, occlusion, or shared veil budget. No new illumination, heat distortion, foliage animation or water-ring integration is demonstrated. Production must preserve the already installed idle-emission system.

Visible particle candidates are seeded and repeatable. The renderer uses ground and foreground planes, not full sprite-height occlusion.
