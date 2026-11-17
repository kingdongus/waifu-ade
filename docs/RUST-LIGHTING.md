# Rust world lighting

## Renderer and integration

The macOS app uses GPUI 0.3.12 and its native Metal backend. There is no DOM,
Bevy or wgpu world. Terrain is a cached, procedurally rasterized image; sprites
and atlas frames are drawn through `hub/pixels.rs`. Satellite background and
foreground layers and the Hearth retain their GPUI primitives. Actors, effects,
labels and interactive controls are composed above/between those layers.

The camera maps world points to logical screen pixels as `world * zoom - pan`.
The Hub's window offset and display scale are applied afterward. Terrain uses
its existing coarse pixel grid; sprite proportions remain independent of it.
`PixelImages` caches nearest-neighbour rasters at physical display resolution
and snaps their placement. This avoids GPUI's ordinary linear image sampling
blurring pixel art. Hit testing continues to use unsnapped logical coordinates.

GPUI has internal Metal offscreen targets and pooled instance buffers, but no
public custom-shader or post-processing hook. The extension in `app/vendor/`
adds one reusable, half-resolution **RGBA16Float illumination map** to that
renderer. World colour composition is fused into the existing sprite fragment
shader. There is no second engine, CPU relighting, screenshot readback in normal
rendering, or full-scene colour copy. UI images/text remain on the original path.

The lightmap is rendered before the world on the same Metal queue. Its uniforms
contain linear ambient RGB and at most 128 compact point lights; application
selection defaults to **32 visible lights**. Each light contributes
`colour * intensity * max(0, 1 - distance² / radius²)²`. Illumination is capped
at 3; the resulting linear scene colour is capped at 1 before sRGB conversion.
World image RGB is decoded from sRGB, multiplied by the map, and encoded back.
Original straight alpha and GPUI's blending/order remain unchanged.

The lightmap uses 32×32-pixel tiles. Each tile's vertices build a 128-bit mask
of lights whose radius touches its bounds; fragments iterate only those lights
in ascending index order. This preserves the original float32 summation,
falloff, clamping and map resolution. It needs no CPU light binning, extra
texture, additive half-float blending or reduction in source counts. Partial
tiles at the viewport edges use the actual map dimensions.

Only images explicitly opted into world lighting sample the map. Terrain,
building bases, foliage, characters, wildlife and enemies use that path.
World pixels use nearest-neighbour sampling; only illumination is sampled
smoothly. Emission masks, contact shadows, the Interstice, labels, tooltips and
application panels keep their separate drawing paths. Opaque label backplates
keep text contrast stable under changing illumination.

Lighting metadata is replayable with GPUI's retained scene. The existing static
scenery layers therefore stay cached while lights move. The map is reused when
its contents are unchanged and allocated only when its resolution changes.
Metal retains in-flight resources; no CPU wait is introduced. A disabled Hub
uses a cached 1×1 white map, preserving the original world colours.

Baseline: the preceding release's six-companion native fixture reports 0.07 ms
average Hub update work; this is **not** total frame or GPU time. The previous
full native sweep measured 1.61 CPU seconds over a 15-second 18-companion test,
with 226 MiB peak RSS. Known costs are native layout, image resampling during
zoom and scene materialization. The lighting pass must be measured separately,
and paired native benchmarks will be recorded with the implementation.

The renderer patch targets the current macOS Metal client. Other backends keep
their unlit baseline. There are no cast shadows, normal maps, occlusion,
directional sunlight, bloom, or new art in V1. A light illuminates all world
surfaces within its 2D radius, including scenery behind another object. The
existing glow/pillar effects remain separate from actual surface illumination.

## State, sources and settings

`companion-hub::lighting` owns validated profiles, ambient interpolation,
radius-based culling and deterministic priority selection. The native Hub
adapter derives sources from existing authored scenery and normalized work
events. `app/assets/lighting.json` supplies:

- Four ambient presets in **linear RGB**, with a 1.1-second smooth transition.
- Source profiles: sRGB hex colour, world-space radius, intensity, optional
  `enabled` (default true), and `constant`, `flicker` or `pulse` motion.
- Window/prop anchors normalized to their source PNG canvas, and biome prop
  matching rules. The Spires use their own authored biome colour and emission anchor.

Sources have stable IDs derived from their object/project/flight. A source whose
head is offscreen stays active if its radius overlaps the viewport. Completion
wisps and responding Spires have priority over ambient decorations when the cap
is reached. Flicker is smooth and seeded by source ID, without per-frame randomness.
The config loads at app launch, with the bundled validated configuration as fallback.

Workshop → **Light & atmosphere** exposes lighting on/off, ambient-only fallback,
Morning/Day/Dusk/Night, brightness, and **Steady lights**. Choices persist in
`app-settings.json`. The default is Day, 100% ambient brightness, 50% lightmap
resolution, and 32 visible lights. Steady/reduced-motion mode removes ambient
flicker and preset transitions. Reduced motion uses the existing static success
feedback and suppresses traveling wisps. There is no automatic day/night clock.

Set `WAIFU_LIGHTING_DEBUG=1` before launching to expose the lighting lab:
source bounds, diagnostic overlay, test-light toggle, intensity/radius controls,
25–100% lightmap resolution, and a 1–128 light budget. The diagnostic includes
selected light count, physical map dimensions, source-building CPU time,
light-pass encoding CPU time, light-pass GPU time/mean, world/UI-pass GPU time,
texture allocations, and map reuse count. GPU readings arrive asynchronously
from command completion; a reused map retains its last measured GPU cost.

## Work-event and camera contract

Lighting does not inspect terminal output or award progress. The existing
Resonance model deduplicates confirmed successful episodes and emits bounded,
finite flights. `Energy::lights` uses exactly the same `beam_point`, seed,
arrival target, alpha envelope and frame timestamp as the visible wisp. The
Beacon's arrival pulse uses the existing Energy state. Failed/cancelled work,
historical reconnects and duplicate quest closures do not create contributions.
The Beacon's displayed value remains the current count of busy companions.

Spire positions remain at the stable project origin with the authored emission
offset. The light adapter applies `world * zoom - pan`, then the actual Hub
layout offset, then display scale. Culling includes light radius. Rendering
snap does not change logical light positions, workspace geometry, or input
bounds; the lighting canvas has no input handlers.

## Emission-mask contract for art

- Supply a transparent **RGBA8 PNG** on exactly the same canvas as its unlit
  base. Dimensions must remain divisible by 16; preserve the base's ground
  anchor, aspect ratio and transparent padding.
- White RGB plus straight alpha defines emitting coverage/intensity. Zero alpha
  is non-emissive. Runtime supplies the tint and overall opacity; PNG RGB does
  not bake a coloured halo, beam or bloom.
- The renderer multiplies mask alpha by base alpha before caching it. This
  prevents optional detached geometry from glowing when absent from the base.
  The supplied stage-4 Beacon mask has 54 such pixels; source PNGs stay unchanged.
- Draw the mask at the base's exact rectangle and anchor, through the same
  nearest-neighbour cache. It remains unlit so ambient darkness cannot suppress
  its emission. Tint/scale changes invalidate the cache; pulses change opacity only.
- A local point-light profile controls illumination of nearby objects separately.
  Spires use `emission_point`; Beacon stages use the existing shaft/ground anchor.

The current Hearth's body/crown masks and all fourteen Spire masks use this
contract. Hearth composition, light anchors, native captures and reproduction
instructions are documented in [Hearth V2](RUST-HEARTH-V2.md).

The separate `lighting-wisp` fixture feeds a confirmed success through the
existing episode/Spire path and checks for exactly one ceremony and flight.
Test fixtures never touch live sessions or progress stores. Native benchmark
workloads in `scripts/bench-rust-ui.py` exercise the shipping scene, including
48 companions, capped lights and particles.
