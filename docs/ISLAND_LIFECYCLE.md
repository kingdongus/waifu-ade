# Island lifecycle and materialization

The authoritative companion/project membership still determines island presence. An idle companion keeps its island; zero work is never a disappearance signal. Lifecycle is cosmetic and cannot start or stop work.

New islands resolve over eight seconds: ground first, then scenery and landmark stone. A departing island keeps a visual snapshot for ten seconds: scenery leaves first, then ground, with a small spire trace last. Snapshots contain no departed companion members and expose no project/worktree controls. Returning during retirement reverses the same coverage value and keeps the saved terrain seed. Once absent, terrain, scenery, weather and flora draw caches are released. Previously persisted islands load as established, so restarting the application does not replay every arrival.

## Size and support

The handoff's independent size controller filters existing camp-size demand for eight seconds, quantizes it into target bands, uses a four-second dwell and twenty-second shrink grace, and eases accepted growth/contraction over eight/twelve seconds. Larger demand changes may take longer to stabilize through the bands. Camp size is normalized as `r/(r+256)`; this preserves unbounded actor arena sizes. New actors' minimum safe arena still takes precedence over cosmetic easing.

The Island growth slider scales the incoming floor-area demand (50–300%, default 150%); it does not alter lifecycle timing. Existing settings adopt 150% when the new field is absent.

The existing actor fitting, navigation, encounter and drag reservations remain authoritative. Unsafe contraction waits for supported relocation. No combat or navigation semantics changed.

Once a landmark is established, its biome is recorded in the persisted landmark slot. Every authored support ellipse, including separate arch feet, contributes to protected terrain corridors. Samples include support and raster-boundary margins. Landmark anchors, native scale, seed and identity remain fixed through size changes; requested ecology maturity can no longer erase an established landmark. Re-seeding intentionally creates a fresh slot.

Peripheral props use a support-margin opacity envelope: they resolve inside supported ground and reach zero before the support margin is lost. Existing ecology forms and candidates remain in use. Terrain material coordinates and candidates remain keyed to the existing fixed world domain.

## Layers and effects

Ground, background scenery and foreground scenery are separately retained. Lifecycle alpha is applied once per contribution; UI remains outside it. Spire and scenery lights fade with their owners and retain their normal baseline during settled growth. Existing resonance packets can drain while outgoing activity stops through the unchanged flow system; lifecycle never creates accounting or reception events.

The twelve verified handoff masks live under `app/assets/lifecycle`, with provenance under `docs/art/island-lifecycle`. Forest uses sage binding traces and loam fragments; Crystal Cavern uses violet facet stitches and chips. Other biomes receive the shared lifecycle/support behavior without invented biome-specific art.

Traces are gated to changing boundary samples or presence transitions. Active combat suppresses edge decoration on its island; actor/label regions and nearby resonance packets are excluded. Fragments move inward/outward by at most ten world units. Limits: twelve per island, forty-eight across visible islands; no tiny effects below 100px island width or offscreen. Assets retain their registered canvases, use nearest sampling and ordinary alpha blending, and follow ambient daylight. There are no extra lights or settled-state breathing effects.

**Settings → World rendering → Island materialization** disables the small edge effects while preserving support and presence behavior. Reduced motion removes fragment travel and animated trace frames and keeps the slow opacity transition.

## Validation

- 120 companion-hub unit tests, including noise/dwell/shrink blocking, reversible coverage and full landmark-footprint containment at intermediate extents across every biome and landmark variant.
- Companion-state settings tests cover persistence.
- Native recordings: `lifecycle-forest`, `lifecycle-crystal_cavern`, `lifecycle-reduced`, `lifecycle-off`, `lifecycle-growth`, and `materialization-landmark` in `scripts/smoke-hearth.py`.
- Native world diagnostics expose lifecycle coverage and separate ground/prop opacity, fragment count, landmark role/anchor/native scale, current seed and terrain radius.
