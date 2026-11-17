# Poison Swamp Weather & Surface Response — direction

A thicker low humidity layer with soft rain; preserve dark pool boundaries and luminous flora.

## The three conditions

| Condition | Treatment |
|---|---|
| Calm | Six faint ambient motes; almost absent ground veil. Idle light is unchanged. |
| Marsh Mist | Restrained local veil; no event particles. Open center and silhouettes remain readable. |
| Marsh Drizzle | 48 maximum reference particles using `rain` motion; reduced veil and sparse foreground coverage. |

## Surface identity

Loam darkens subtly; impacts on exposed solid ground only. Water-only rings require actual pool masks and are deferred here.

The preview shows modest settled dampness on illustrative stone/ground probes. The runtime must derive eligibility from material masks; do not copy those coordinates.

## Restraint

Use #849060 from this biome's existing palette as the effect tint. Individual event specks peak at 0.23 opacity, rear particles at 0.17; mist patches peak at 0.105 before mask coverage. Foreground veil is capped at 0.026. These are starting values, not additive allowances on top of the existing world atmosphere. Prefer fewer visible specks to brighter ones.

Weather should be perceptible during a pause but secondary to terrain, landmarks, enemies and resonance flow. Keep a stable, feathered clearance around actors, health labels, beacon and active combat. Avoid lightning, camera shake, flashing glints and abrupt fog changes. Do not drive weather from work completion or combat tiers.

## Preview boundaries

The same approved scenery, camera, scale and dusk multiplier appear in all three previews. A small fixed beacon light is illustrative and identical across states. The offline renderer does not reproduce the application's full lighting, receiver depth, water reflections, occlusion, or shared veil budget. No new illumination, heat distortion, foliage animation or water-ring integration is demonstrated. Production must preserve the already installed idle-emission system.

Visible particle candidates are seeded and repeatable. The renderer uses ground and foreground planes, not full sprite-height occlusion.
