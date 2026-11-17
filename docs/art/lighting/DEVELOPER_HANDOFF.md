# The Hearth — Dynamic Lighting Renderer V1

**Developer handoff**\
**Priority:** Next rendering milestone\
**Stack:** Rust; extend the existing renderer\
**Scope:** Renderer and integration only; art production is deferred to V2\
**Goal:** Make the 2D floating-island overworld feel alive through dynamic, biome-aware lighting while preserving crisp pixel art and readable UI.

## 1. Product goal

Create a shared real-time 2D lighting system for the floating-island overworld, inspired by the interaction of pixel art, atmosphere, and illumination in HD-2D games.

The world contains the Hearth hub, dynamically sized satellite islands, terrain, buildings, foliage, characters representing terminal-backed coding agents, enemies, ambient critters, and agent-completion wisps. The Hearth has a central Beacon; each satellite island has a fixed, biome-specific Resonance Spire. Existing Beacon/Spire assets include unlit base sprites and emission masks.

**The central acceptance requirement:** when a moving completion wisp passes near a tree, the tree, the ground beneath it, and nearby character sprites visibly respond to the wisp's light. A floating glow overlay alone does **not** count as world lighting.

Lighting is cosmetic: it must not alter agent execution, terminal interactions, quest outcomes, combat logic, or progress accounting.

## 2. Discovery and constraints

Before coding, document:

1. Which Rust graphics stack and backend we currently use (e.g., `wgpu`, Bevy, custom graphics abstraction), and which parts are DOM/native UI versus world-rendered.
2. How sprites, island terrain, building props, masks, particles and labels are composited.
3. Camera pan/zoom coordinate conventions, world-to-screen transform, effective logical pixel scale, and existing sprite filtering.
4. Whether the renderer supports offscreen render targets, custom shaders, resource reuse, and post-composition passes.
5. The frame-time baseline and current performance bottlenecks.

**Do not introduce a second engine or rewrite the renderer solely for lighting.** Integrate with the existing Rust rendering stack, then state any limitations of the chosen approach.

## 3. Rendering pipeline (conceptual)

Maintain clearly separated passes:

### 3.1 Unlit world pass

Render to an intermediate scene-colour texture:

- Island terrain and exposed cliff/underside geometry
- Buildings and their surrounding decorations
- Trees, foliage, rocks, other props and ambient wildlife
- Companions/agent sprites and enemies

Keep original alpha, layering, aspect ratios and native pixel-art sampling. **Use nearest-neighbor filtering for world sprites.**

Do **not** bake UI into the lighting pass: quest windows, terminal panels, tooltips, nameplates, status text and clickable controls render afterward so they stay legible at night.

### 3.2 Light accumulation pass

Accumulate the global ambient colour plus world-space local lights into a light buffer. Every light supports at minimum:

- Stable light ID
- World-space position
- RGB colour (prefer linear RGB internally)
- Intensity and radius
- Enabled state
- Optional source entity association

Lights may have animation profiles such as constant, subtle flicker, pulse, charge and moving source. Use smooth distance-based attenuation; clamp/tonemap combined brightness to avoid colour blowout. Ensure coordinate transforms are shared with the world camera.

Begin with a **half-resolution light buffer** as a tunable default, with smooth sampling for light only. Sprites remain crisp. Avoid allocating new render textures every frame.

### 3.3 Composite and colour handling

Combine ambient and local lights with the unlit world scene so nearby surfaces visibly brighten. Preserve premultiplied-alpha/alpha conventions as appropriate for the existing renderer. Handle sRGB-to-linear and output conversion consistently to avoid overly dark or washed-out colours and transparent-edge halos.

### 3.4 Emission pass

Support authored emission masks as a separate channel from an object's base PNG:

- The central Hearth Beacon
- The 14 satellite Resonance Spires
- Other glowing objects when authored later

A mask marks the parts of a sprite that emit light (runes, crystals, circuitry). Runtime code controls emission colour, intensity, bloom/halo as optional post-processing, and optionally an associated local point light. **Never require an image with baked glow.** Align the emission mask with the exact source sprite rectangle and anchor.

### 3.5 UI pass

Render nameplates, quest labels, terminal controls, toolbar, windows and other interaction elements in their normal UI layer after lighting. Ambient darkness and nearby world lights must not change UI contrast, click targets or focus states.

## 4. Required light sources for V1

| Source | Typical colour | Behaviour | Location |
|---|---|---|---|
| Tavern / building windows | Warm amber | Constant | Hearth building sprite |
| Torches and lanterns | Amber/orange | Gentle flicker | Existing props |
| Central Beacon | Turquoise | Idle emission; completion pulse | Stable Hearth position |
| Satellite Resonance Spires | Biome-dependent | Soft activity emission; charge/release | Stable island-local origin |
| Completion wisps | Cyan or biome-dependent | Moving point light | Existing wisp trajectory |
| Crystal deposits | Purple/cyan | Constant or slow pulse | Crystal Cavern props |

All intensities and radii must be data-driven/configurable. Avoid hard-coded values in rendering branches for individual biome types.

### Beacon / Resonance Spire event contract

- A Spire is placed at its island's **stable logical origin**, not a newly computed geometric centroid after each resize.
- Use the supplied *ground anchor* and separate *wisp emission anchor* from asset metadata.
- A working agent may cause subtle, non-progress-implying rune activity.
- A **confirmed successful work outcome** causes a charge/release light event and emits the existing completion wisp at the Spire's wisp origin.
- The moving wisp carries a light, and the Hearth Beacon briefly pulses when the wisp arrives.
- The rendering effect must not decide or delay whether work succeeded. The underlying event is authoritative and must be deduplicated independently.
- Concurrent completion events may be visually coalesced, but never lose or duplicate their underlying work accounting.

## 5. Day/night ambient lighting

Implement four selectable presets initially:

| Preset | Direction |
|---|---|
| Morning | Cool shadows, warm low-angle sunlight |
| Day | Brightest terrain and most legible natural colours |
| Dusk | Warm light, cooler shadow tones; building lights become prominent |
| Night | Cool dark ambient palette with restrained windows, torches and magical emissions |

For the MVP, expose manual switching and smooth interpolation between presets. No real-world clock synchronization yet; no gameplay effects. Include an option to freeze the selected preset and an easy lighting-off baseline comparison. Maintain enough night ambient light for agent sprites and scenery to stay identifiable.

## 6. Pixel-art and camera invariants

- All original sprite textures stay nearest-neighbor; no nonuniform scaling.
- Smooth falloff is permitted in lightmaps; this should not blur the sprites themselves.
- World-space light positions use exactly the same pan/zoom transform as terrain and sprite anchors.
- No light drift during camera pan, zoom or island resizing.
- Prevent alpha-edge halos, seams at atlas boundaries, pixel jitter and blurring at common zoom factors.
- Build lights as noninteractive decorations: they never block clicks or alter hit testing.
- Lighting must not accidentally illuminate/darken screen-space application UI.

## 7. Performance requirements

Test with several islands and concurrent terminal activity. Implement:

- Viewport culling for lights and light-emitting objects
- Reuse/pooling of GPU buffers and textures
- Adjustable resolution of the light buffer
- Configurable cap or efficient batching of visible local lights
- Cheap fallback mode: ambient-only lighting
- Reduced-motion accommodation for flicker/pulse transitions
- Instrumentation of lighting-pass cost separate from overall rendering cost

**Initial tuning baseline:** 32 visible local lights, half-resolution lightmap. These are *starting test values*, not hard-coded product limits.

## 8. Debug tools

Provide a developer-only overlay or panel with:

- Master lighting on/off
- Ambient-only mode
- Manual Morning/Day/Dusk/Night selection and ambient brightness
- Light positions and radius outlines
- Active-light count and lightmap size
- Per-pass GPU/CPU timings where available
- Intensity/radius editing for test sources
- Quick screenshot comparison between lit and unlit scene

## 9. Acceptance test scenes

### A. Hearth at dusk

Place the Tavern (lit windows), two torches, one tree, one companion, the central Beacon and an existing paving area. Verify that local lights visibly brighten **terrain, the tree and the character**, not just themselves. Ensure all nearby menu/nameplate text stays unaffected.

### B. Satellite-to-Hearth completion wisp

Trigger a confirmed successful work episode on one satellite island:

1. Spire emission increases at the expected fixed anchor.
2. Existing completion wisp launches from the correct emission point.
3. Its local light follows the same trajectory.
4. Nearby terrain/foliage/characters change illumination as it passes.
5. The central Beacon pulses on arrival.
6. Panning, zooming and island resizing do not desynchronize light or anchors.
7. The work outcome is accounted for once, independent of visual timing.

### C. Three-biome compatibility

Display Hearth, Desert and Crystal Cavern at once. Verify that one pipeline supports warm windows/torches, desert ambient surfaces and coloured crystal emission without bespoke renderer paths. All three must remain legible when transitioning to Night.

### D. Concurrent-light load test

Run multiple work episodes with static lights, charging Spires and simultaneous traveling wisps. Verify frame time, culling, cleanup and fallback behaviour. Repeatedly open UI and pan/zoom to check for regressions.

## 10. Rust-side API shape (illustrative)

Use the existing ECS/component architecture if applicable; this is an example **contract**, not a required implementation:

```rust
#[derive(Debug, Clone, Copy)]
pub struct WorldPoint {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone)]
pub struct LightSource {
    pub id: u64,
    pub position: WorldPoint,
    pub radius: f32,
    pub color: [f32; 3], // linear RGB
    pub intensity: f32,
    pub enabled: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct AmbientLighting {
    pub color: [f32; 3], // linear RGB
    pub intensity: f32,
}

pub trait WorldLighting {
    fn set_ambient(&mut self, ambient: AmbientLighting);
    fn upsert_light(&mut self, light: LightSource);
    fn remove_light(&mut self, id: u64);
    fn set_enabled(&mut self, enabled: bool);
}
```

Prefer a normalized world-state/event adapter over parsing terminal output directly in the renderer. Keep agent state/progress semantics outside lighting code.

## 11. Non-goals

Defer these to later phases:

- Physically accurate cast shadows and general-purpose occlusion
- Per-sprite normal-map authoring
- Full 3D geometry/lighting
- Heavy volumetric effects or ray-marched fog
- Weather and real-time day/night clock scheduling
- Any game-mechanical changes to agents, combat, quests or progress
- Mass-production of new torches, lamp variants, or emissive asset masks

Existing contact shadows may remain unchanged for V1.

## 12. Definition of done

- [ ] Existing renderer backend and composition architecture documented
- [ ] World draw pass and UI pass separated for lighting
- [ ] Ambient light preset changes the actual world rendering
- [ ] Nearby local lights illuminate terrain, foliage and character sprites
- [ ] Existing Beacon and Spire emission masks supported
- [ ] Moving completion wisp lights nearby world objects
- [ ] All lighting anchored during island resize, camera pan and zoom
- [ ] No sprite distortion, blur, obvious edge halos or UI readability regression
- [ ] Three-biome compatibility test succeeds
- [ ] Concurrent-light load test meets established performance budget
- [ ] Debug lighting controls and measurable pass timings available

## 13. What art direction needs back before V2

Please return:

1. **Rendering backend and integration approach** (e.g., renderer API, offscreen passes and shader strategy), with limitations noted.
2. **One still or recording:** Hearth at dusk, showing a warm window/torch visibly lighting a companion and a tree.
3. **One recording:** a moving wisp crossing near existing foliage and causing localized world illumination.
4. **One performance snapshot:** typical number of visible lights and lighting pass cost at current normal zoom.
5. **Emission-mask contract:** exact texture format/alpha convention, required alignment, and how colour/intensity will be controlled by the renderer.

Once the prototype passes, art production can add biome lighting accents, explicit emission masks for selected props and dedicated light-source metadata. **Do not start that asset batch until the lighting prototype is validated.**

---

**Art-direction note:** Keep the everyday lighting restrained. If everything glows, completion events stop feeling special. The default world should be comfortably readable, while successful work briefly brightens the Hearth in a memorable but non-disruptive way.
