# Art direction

Weather should be apparent at normal gallery/island viewing size without searching for it. Calm supplies the quiet baseline; veil states introduce visible drifting banks; events add an unmistakable biome-specific motion and texture. Keep the central landmark and scene identity legible.

## Changes from the original direction

| Component | Original reference | Bold revision |
|---|---|---|
| Event candidates per reference island | Forest 64; other biomes 18 or 48 | Rain 192; drips, vents and spores 120; other events 180 |
| Near / far event opacity | Forest 0.23 / 0.16; other 0.23 / 0.17 | 0.88 / 0.68, before mask coverage and lifetime fade |
| Non-rain particle draw scale | 1 | 2.5; vent puffs 5 |
| Rain stroke | About 1px wide, 8px long in shared renderer | 2px wide, 24px vertical extent, 6px horizontal extent |
| Condensation stroke | 1px wide, 4px long | 2.6px wide, 13px long |
| Main / foreground mist patch opacity | 0.105 / 0.026 | 0.52 / 0.16 |
| Main / foreground mist drift | 8px / 5px amplitude, 48-second period | 42px / 30px amplitude, 8-second period |
| Event trajectory cycle | 2 seconds falling; 8 seconds drifting | 1 second falling; 4 seconds drifting |
| Surface effects | Restrained highlights and impacts | Larger, brighter impacts; stronger eligible material highlights |

These lengths are in the 1100 × 760 art reference canvas, before the 0.75 GIF scale. Opacity values multiply texture alpha; they are not a uniform opacity applied over the island. The per-biome profiles provide the brighter tint colors.

## Biome identities

| Biome | Veil | Event |
|---|---|---|
| Forest | Mist | Light rain |
| Abyssal Seafloor | Current haze | Marine snow |
| Ancient Ruins | Stone haze | Passing drizzle |
| Ashen Cathedral | Ash hush | Cinder snow |
| Cave | Mineral haze | Condensation drips |
| Clockwork Garden | Cooling haze | Vent breath |
| Crypt | Grave mist | Reliquary dust |
| Crystal Cavern | Mineral veil | Prismatic drift |
| Cyberpunk City | Street haze | Fine rain |
| Desert | Dust haze | Sand skimming |
| Dreamscape | Reverie veil | Memory drift |
| Flesh Garden | Humid veil | Spore release |
| Poison Swamp | Marsh mist | Marsh drizzle |
| Volcano | Caldera haze | Ash updraft |

State identifiers are deliberately unchanged for migration. Names such as `light_rain` identify the existing state; they do not require retaining its former faint rendering.

Preserve existing illumination, ecology, worker behavior, island growth, and weather scheduling. No lightning, camera shake, additive weather lights, new water bodies, or persistent deposits are introduced.
