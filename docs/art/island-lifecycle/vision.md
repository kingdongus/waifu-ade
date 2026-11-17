# Vision and timing

The island is a persistent place with a changing perimeter. Its landmark is the visual memory of that place. Never move, shrink, stretch or resample the landmark to make a changing island fit.

## Forest

Ground gathers through low, irregular edge bands. Fine desaturated sage traces suggest root binding along the forming edge; a few small mineral/loam fragments settle inward. The core and its hollow oak remain still. New peripheral plants emerge after the ground has settled. Contraction reverses the priority: peripheral plants retire first, then roots and soil loosen at the margin. No roots crawl over the entire scene.

Tint: #709F94; terrain follows existing mineral green and violet shadow colors. Trace opacity peaks at 0.16, fragment opacity at 0.20 before texture alpha. There is no new light source.

## Crystal

The same stable-core rule is expressed in gently staggered angular sectors. Short facet-like stitches resolve near the edge, with sparse angular chips aligning inward. Sector delays give the impression of mineral assembly without levitating giant crystals or snapping whole wedges into place. Peripheral crystalline ecology fades in at fixed anchors only after its support is complete.

Tint: #967EB5; existing indigo/violet materials and crystal illumination remain authoritative. Do not add a prism flash, rainbow bloom or full-island pulse.

## Clip timing

| Study | Timing in the 12-second preview |
|---|---|
| Emergence | 0–1.2s faint outline; terrain resolves 1.2–5.4s; props resolve 5.4–7.8s; beacon establishes its baseline; hold settled scene. |
| Growth | Hold 1s; shell expands 1–8s with small sector offsets; peripheral prop visibility follows a 1s-delayed support envelope; hold. |
| Contraction | Hold 1.8s; shell recedes 1.8–9.8s; peripheral props use a 1s-ahead support envelope, disappearing before support is lost; core landmark remains fully present. |
| Dissolution | Props fade 1–4.1s; terrain fades 4.3–8.8s; beacon trace is last, ending by 10.3s; hold empty space. |

These are direct art studies after a lifecycle transition has already been accepted. They do not demonstrate demand smoothing, dwell times or shrink grace; those belong to the runtime controller. The contraction study compresses the runtime's suggested 12-second shell transition into 8 seconds of motion plus hold time. The supplied profile distinguishes runtime transition durations from clip length.

## What stays invariant

- Landmark ground anchors: forest hollow oak (310,475), crystal organ (305,470) in the preview's fixed 1100×760 layout.
- Every surviving prop's ground anchor, pivot, texture and native scale.
- Island origin, camera, seed, dusk illumination and central beacon anchor.
- Stable world-space terrain texture coordinates and retained instance IDs.

Only the perimeter geometry, peripheral membership/opacity and lifecycle effects change. Terrain support is authoritative; decorative opacity never authorizes placement in unsupported space.

## What these studies simplify

Ground is a schematic radial mesh, not production biome terrain. Growth is shown as continuous edge motion, not individually lifted rock slabs. Forest/crystal identity is conveyed by sector timing and tiny edge traces; the binding primitives are intentionally modest. No combat, navigation, live shader depth, full idle-emission system, resonance traffic, weather or audio is simulated. Existing runtime systems must be preserved during integration.
