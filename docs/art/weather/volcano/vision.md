# Volcano Weather & Surface Response — direction

Sparse warm ash carried upward from fissure probes; existing lava lights stay authoritative. No new flashing ember lights.

## The three conditions

| Condition | Treatment |
|---|---|
| Calm | Six faint ambient motes; almost absent ground veil. Idle light is unchanged. |
| Caldera Haze | Restrained local veil; no event particles. Open center and silhouettes remain readable. |
| Ash Updraft | 48 maximum reference particles using `ember` motion; reduced veil and sparse foreground coverage. |

## Surface identity

Ash rises through local updrafts then fades; no additional lava, terrain heating, or fire damage.

No persistent terrain response is introduced. Flecks fade instead of painting permanent layers or silently changing walkability.

## Restraint

Use #716566 from this biome's existing palette as the effect tint. Individual event specks peak at 0.23 opacity, rear particles at 0.17; mist patches peak at 0.105 before mask coverage. Foreground veil is capped at 0.026. These are starting values, not additive allowances on top of the existing world atmosphere. Prefer fewer visible specks to brighter ones.

Weather should be perceptible during a pause but secondary to terrain, landmarks, enemies and resonance flow. Keep a stable, feathered clearance around actors, health labels, beacon and active combat. Avoid lightning, camera shake, flashing glints and abrupt fog changes. Do not drive weather from work completion or combat tiers.

## Preview boundaries

The same approved scenery, camera, scale and dusk multiplier appear in all three previews. A small fixed beacon light is illustrative and identical across states. The offline renderer does not reproduce the application's full lighting, receiver depth, water reflections, occlusion, or shared veil budget. No new illumination, heat distortion, foliage animation or water-ring integration is demonstrated. Production must preserve the already installed idle-emission system.

Local emitter probes are included in references/weather_scene.json. They demonstrate motion only and are not claims that those assets contain valid vent, overhang, colony or fissure sockets.
