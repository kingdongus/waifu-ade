# Hearth v2 sprite catalog

Import these native exports using `runtime_manifest.json`. All coordinates are in native pixels.

| Sprite | Size | Ground anchor | Action |
|---|---|---|---|
| [archive_of_echoes](../runtime/buildings/archive_of_echoes.png) | 192 × 176 | 96, 168 | archive |
| [cloister_library](../runtime/buildings/cloister_library.png) | 224 × 112 | 112, 106 | guide |
| [oath_tablet_quest_board](../runtime/buildings/oath_tablet_quest_board.png) | 112 × 96 | 56, 85 | quests |
| [refectory_of_returning_workers](../runtime/buildings/refectory_of_returning_workers.png) | 224 × 128 | 139, 113 | agents |
| [resonance_workshop](../runtime/buildings/resonance_workshop.png) | 224 × 160 | 112, 143 | settings |
| [roofless_hall_of_remembrance](../runtime/buildings/roofless_hall_of_remembrance.png) | 208 × 192 | 104, 180 | progress |
| [signal_belfry_dispatch](../runtime/buildings/signal_belfry_dispatch.png) | 160 × 192 | 64, 182 | dispatch |
| [ashen_sage_canopy_tree](../runtime/foliage/ashen_sage_canopy_tree.png) | 208 × 176 | 139, 160 | Scenery |
| [broken_aperture_crown](../runtime/landmarks/broken_aperture_crown.png) | 400 × 272 | 200, 258 | Scenery |
| [fractured_resonance_beacon](../runtime/landmarks/fractured_resonance_beacon.png) | 96 × 144 | 48, 137 | Scenery |
| [awakening_plinth_work](../runtime/navigation/awakening_plinth_work.png) | 64 × 48 | 32, 35 | work |
| [inscribed_slate_codex](../runtime/navigation/inscribed_slate_codex.png) | 64 × 64 | 32, 50 | codex |
| [sealed_reliquary_unlocks](../runtime/navigation/sealed_reliquary_unlocks.png) | 48 × 80 | 24, 71 | unlocks |
| [waystone_home](../runtime/navigation/waystone_home.png) | 64 × 64 | 32, 51 | home |
| [broken_terrace_retaining_wall](../runtime/terrain/broken_terrace_retaining_wall.png) | 160 × 64 | 80, 48 | Scenery |
| [fractured_cliff_face](../runtime/terrain/fractured_cliff_face.png) | 192 × 128 | 96, 26 | Scenery |
| [fractured_processional_paving](../runtime/terrain/fractured_processional_paving.png) | 96 × 64 | 48, 32 | Scenery |
| [sanctuary_island_foundation](../runtime/terrain/sanctuary_island_foundation.png) | 1024 × 512 | 512, 256 | Scenery |
| [worn_processional_stair](../runtime/terrain/worn_processional_stair.png) | 112 × 80 | 56, 66 | Scenery |

## Reversible Beacon system

The original `fractured_resonance_beacon` entry is retained for compatibility. Use [the Beacon growth manifest](../beacon_growth/manifest.json) and [integration guide](../beacon_growth/README.md) for five aligned stages, eight layers and twelve emission masks. All stage canvases are 128 × 256, with ground anchor (64, 244).
