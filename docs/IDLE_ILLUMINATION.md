# Idle illumination

The fourteen biome handoffs and Hearth handoff are installed. **Workshop →
Lighting → Idle illumination** defaults on. It preserves the existing ambient
clock, world exposure, activity state, ecology, navigation and success effects.
The switch adds local illumination without replacing existing lights; the two installed Hearth
props remain in place so this switch changes lighting, not geometry.

## Binding and source budgets

`app/assets/idle_illumination/catalogue.json` holds the typed biome profiles.
The importer preserves all original PNG bytes and writes a SHA-256 inventory.
All 42 biome albedo bindings were checked against the actual runtime assets.
Opaque grayscale masks are read from the red channel as linear coverage, never
from their opaque alpha and never from albedo brightness.

Each island has one resting spire and at most one existing primary and secondary
accent. Selection prefers the previously selected stable scenery instance ID;
newly appearing props cannot steal its slot. The renderer checks current terrain
support and never spawns missing accents. Existing habitat placement rules apply.
Mirrored or ecological replacement forms without registered matching masks are
omitted, including mature replacement canvases that differ from the supplied
sprite. The spire remains the zero-work floor in these cases. Existing plant
visibility transitions carry emission with the final sprite composite; ground
spill receives that same visibility once. The source radius stays fixed in world
units while the island grows.

The Hearth uses one Beacon, the two archive apertures sharing one emission mask,
one refectory aperture, a teal lantern beside the stairs and a bowl on the
lower-left path margin. Their persistent anchors are in the sanctuary's authored
coordinate system. Neither prop introduces a collider or a hit target. The
optional lichen and alternate ivory lantern are imported but not placed.
Archive/cloister point lights remain active alongside the new window materials;
existing unrelated building artwork is unchanged. The five logical idle groups
produce six receiving pools. Beacon stage blends retain normalized weights and
the existing baseline; work increments remain separate.

## Rendering and controlled receiver approximation

This extends the existing GPUI/Metal world-image path. A cached material stores
albedo in its upper half and linear additive radiance in its lower half. The
fragment shader samples both with nearest filtering and computes:

```
linear = albedo_linear * existing_world_illumination + owner_local_radiance
output = linear_to_srgb(clamp(linear, 0, 1))
```

Local radiance is authored-mask emission plus albedo times the small local
receiving field. The existing normalized linear tint conversion is reused;
received overlap is capped at 1.4 per channel. The lower texture is linear data
encoded at half scale (range 0–2), and is never gamma-decoded. Original art is
not changed, emission is not painted into albedo, and opacity applies to the
completed sprite once. Materials cache independently of ambient and camera pan;
zoom reuses the existing bounded nearest-neighbor image cache.

The implementation intentionally uses the handoff's permitted controlled 2D
receiver approximation, rather than adding shadow simulation. Ground fields
are baked into the owning terrain/foundation/paving; source-local fields affect
only that source's visible pixels. Recesses use small front-biased elliptical
fields below their aperture. The Beacon pedestal explicitly receives its ground
pool. Normal depth ordering hides ground under opaque props. These fields never
enter the shared lightmap, so they cannot illuminate a different island, text,
UI, background veils, or a rear building through a foreground wall. This is not
full geometric light-to-surface ray occlusion or a normal-map renderer.

Reference ground units map 1:1 to native world units. Satellite ground radius Y
uses the island projection; Hearth pools use 0.5 depth scale. The profile's
initial gains are retained. Small source-local response is constrained to twelve
source pixels; facade response is mapped through its actual sprite scale.
The global lightmap retains all pre-existing sources and transient activity bonuses.
The toggle only adds or removes the new local emission and receiving pools. No new
bloom, pulse, heartbeat, fauna behavior or work signal is introduced.

## Review and reproduction

The existing `WAIFU_LIGHTING_PASS=emission|spill|base|ambient` selftest views also
cover these materials. `WAIFU_LIGHTING_EMITTER` isolates `beacon`,
`sanctuary:archive`, `sanctuary:tavern`, `spire:<project>`,
`idle:<project>:local_primary`, `idle:<project>:local_secondary`, or the two
`idle:<prop-id>` devices. Project world recordings include selected accent IDs,
mask paths and pool data. The Hub log reports whether idle illumination is on.

```sh
python3 scripts/import-idle-illumination.py /path/to/handoffs
python3 scripts/smoke-hearth.py idle-hearth-night-off idle-hearth-night-on --output /tmp/idle-review
cargo run --manifest-path app/Cargo.toml -p companion-hub --example idle-proof --offline -- /tmp/idle-review
```

Native review uses isolated fake-core state, not real sessions or user settings.
The core/settings suites and authored-mask tests verify profile budgets,
registration, nonempty sparse masks, linear R8 semantics, transparency, existing
world geometry and persisted settings. The native proof compares fixed-camera
lighting pairs, verifies unchanged header/footer-background samples (interactive hover states
are excluded), and rejects changes
covering a quarter of the frame or more.


Validation completed: 111 Hub tests and 26 state/settings tests passed. The
native matrix passed all 94 cases: all 15 owners at day/dusk/night with the pass
on/off, plus four isolated Hearth material views. Five further lifecycle cases
cover ecological growth, Hearth growth/recession, zoom and hover. The recorded
forest growth sequence contains 178 frames; its resting spire stays enabled and
all selected accents correspond to live supported scenery IDs (at most two).
The native Metal material proof matches the linear reference exactly (0/255
channel error), both unclipped and clipped, while the adjacent UI stays unchanged.

The existing scenery lifecycle uses a 320 ms fade, shared by its sprite and
idle light rather than introducing a separate 500 ms light-only tail. Unsupported
scenery is removed before terrain withdrawal. The optional local accents may
therefore vanish before a terrain shrink instead of leaving an invisible light.

The 45 on/off pairs changed 26,723–39,625 pixels per 2360×1720 frame (less than
1%). Captures and comparisons are in `/tmp/idle-review`: `hearth-comparison.png`,
`night-gallery.png`, and the full day/dusk/night comparison sheets. Gallery
order is Hearth, then alphabetical biome ID. `pixel-proof.json` records every
pair. Lifecycle recordings are in `/tmp/idle-lifecycle`.

Serial end-frame GPU samples in `/tmp/idle-performance/metrics.json` were
4.25/4.28 ms for Hearth off/on, and 4.99/5.00 ms for forest off/on. These include
the whole world and are snapshots, not isolated average shader timings. Retained
pixel caches increased from 25,623 to 41,741 KiB for the Hearth and 48,310 to
77,445 KiB for the focused forest scenario (including startup/other-world scales).
The radiance half trades texture memory for static, owner-safe light without
per-frame CPU image regeneration. Existing per-cache 64 MiB eviction remains;
reported totals sum several caches. Other devices still need performance review.
