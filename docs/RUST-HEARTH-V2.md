# Hearth V2: ruined sanctuary

The Rust app uses **Ruined sanctuary** (`sanctuary_v2`) as its only Hearth.
Saved layout choices from earlier versions are ignored and dropped on the next
settings save. All other preferences are preserved. Test previews and native
benchmarks use this same scene.

The supplied native art and handoff are in `app/assets/hearth/sanctuary_v2`.
Reimport from the art team's working directory with:

```sh
node scripts/import-hearth-v2.ts /path/to/assets/v2
node scripts/import-hearth-v2.ts /path/to/assets/v2 --check
```

The importer validates dimensions, anchors, source hashes, binary transparency
and the 16-color palette before writing. It copies the native PNGs unchanged;
source cutout masks and high-resolution illustrations are not reapplied. The
32 drawable sprites include the five reference assemblies, body layers, common
foundation and crown pieces. Emission masks retain their authored coverage.

## Composition and navigation

The 1280×900 authored layout is translated uniformly at 0.84 world scale. Its
Beacon ground anchor `(650,565)` maps to the established world anchor `(0,30)`.
The Beacon is enlarged a further 30% around that anchor in every stage; its
foundation, body, crown pieces, hit bounds and core effects share the transform.
The complete foundation supplies the top, shelf, steps and underside; no
procedural terrain or additional cliff skirt is stacked underneath. Six supplied
paving patches sit above it. The rear aperture stays transparent and unlit.

Navigation uses a manually authored top polygon, excluding the cliff underside
and decorative shelf risers. PNG alpha never defines walkability. Existing
wildlife uses that polygon and the usual building clearance. The Beacon's
clearing and footprint do not expand with growth.

All 11 supplied action keys route through the existing menu controller. The
app's additional manual action remains on a small reading slate beside the
cloister, so all 13 existing Hearth targets, including the Beacon inspector,
remain accessible. Pointer hover adds a gold sprite outline and compact label;
keyboard focus and selected panels keep their label underline. The Beacon's
outline follows its crossfading body and moving crown pieces. Glow pixels never
expand click targets or stay selected after the pointer leaves. The Tavern and
Signal Bell have no count bubbles; counts remain in the ordinary toolbar.
Keyboard navigation remains available.

## Beacon growth

The signal is still the deduplicated count of currently working companions.
Waiting, resting, completed and failed companions contribute zero. The count
has no cap. Existing bands are preserved:

| Busy companions | Appearance |
| --- | --- |
| 0 | Dormant |
| 1–2 | Stirring |
| 3–5 | Gathering |
| 6–9 | Resonant |
| 10+ | Ascendant |

`hearth::growth::normalized` maps these bands to values inside the supplied
0.15/0.35/0.60/0.82 boundaries. Hysteresis is 0.025; rise/fall time constants
are 1.2/2.2 seconds. Initialization starts at the first valid workload. A lost
connection holds the last target; a valid zero allows recession. Completion
effects never award growth or lock a stage.

The renderer draws the shared foundation once, mixes only the aligned body
layers, and positions up to three independent crown pieces from their authored
centers. The upper six pixels of the foundation are the intended body mount;
the lower foundation remains identical through every stage. Body transitions
use 16 cached premultiplied-alpha mixes over 0.45 seconds. Emission coverage uses
the same transform and weights. Pieces interpolate and fade from their own
crown vicinity, never from the world origin. Bobbing is at most one source pixel
and stops under reduced motion.

Stage-specific core coordinates drive both the local light and completion wisp
destination. Confirmed completion IDs still pass through the existing bounded,
deduplicated Energy model. The V2 scene has no orange window wash and no
light-filled aperture. It uses small teal emissions, three quiet building lights
and at most twelve analytic edge motes; what shows how busy the party is from
afar is the sky beam (below). Reduced motion disables
travel/bobbing and retains brief static success feedback.

## Sky beam

A column of light stands on the Beacon's core while anyone works
(`hearth::skybeam`). Its strength is `ln(1 + busy)` of the same deduplicated
count as the Beacon's, with no cap: nothing at zero, a thread for one or two,
and wider, taller and brighter for each waifu more. It eases to a new count as
the Beacon does (1.2 s up, 2.2 s down) and holds while the core is down. The
first known count, and the count after the Hub was not shown for a while, is
taken at once. Each arrival of the resonance flow at the Beacon runs up
it as a pulse (1.6 s, at most six at a time).

The Beacon's light source grows with the beam, in reach and in brightness, so a
busy party lights more of the Hearth's ground and buildings; three faint discs
around the core tint the air there. A turn of work that ends well makes the
beam flare when its wisp lands (1.1 s): the column brightens, most at its top,
and a burst with a glint appears near the top, kept inside the view so it shows
wherever the camera is. Reduced motion has no flare.

Motes swirl up around the Beacon in proportion to the work (`skybeam::swirl`):
four for each working waifu, by the same eased count as the beam, at most 160.
Each rises from the Beacon's foot to well above its core in six to eleven
seconds on a spiral that tightens towards the top, a little faster the busier
the party (the beam keeps the swirl's own time, so a change of pace moves no
mote); it fades in and out at the ends, is fainter on the far side of the
Beacon, and leaves a short trail. Nothing else is simulated: a mote's place
follows from its number and that time. They take the beam's colours, are
fainter and without trails below half zoom, are not drawn under reduced
motion or out of view, and with 100 working
waifus leave the frame time unchanged (`hub-hundred` 4.60 → 4.59 ms).

While any waifu is in Ubermode the beam turns from teal to Ubermode's red
(`skybeam::tint`, by the same gain as Ubermode's own effects, so it fades in and
out with them), and the Beacon's light turns red with it as far as the beam is
what makes it.

It is drawn over the field as 28 stacked bands in four widths (halo, glow, body
and a hot thread) with a bloom at the core, in the Beacon's teal and the
emission's warm white. It is anchored to the core at every zoom and is drawn
when only its upper part is in view. Reduced motion shows the column at its
strength without shimmer or pulses. With 100 working waifus the frame time is
unchanged within the noise of the benchmark (`hub-hundred`); see
`docs/PERFORMANCE.md`.

## Rendering and verification

Ground, architecture and the animated Beacon are separate retained GPUI
siblings. Nesting the animated entity under the static one invalidates that
parent's cache, so these must remain separate. Authored foreground buildings
are tested not to intersect the Beacon, and wildlife avoids its complete
silhouette. The Beacon owns a separate bounded pixel cache. All world art uses
the existing nearest-neighbor, device-pixel-snapped renderer; labels and input
geometry stay in logical coordinates.

Model tests cover workload bands, disconnect versus valid zero, recession,
reduced motion, fragment/core placement, foundation invariance, mask alignment,
alpha compositing and asset bounds. Native fixtures in `scripts/smoke-hearth.py`
cover all stages, every destination, hover exit, small/distant views, growth,
recession and successful-work arrival. They use an isolated fake core and never
send work to real companions. Static-scene render counts are checked while the
Beacon animates.

Native application captures: Dormant (capture archived separately),
Ascendant with three crown pieces (capture archived separately), and
600×620 viewport (capture archived separately). These use isolated test state.

Serial 12-second native release measurements use six busy companions, night
lighting and a 1600×1000 viewport at 85% zoom:

| Diagnostic | Ruined sanctuary |
| --- | ---: |
| Stationary draw construction, p95 | 2.56 ms |
| Pan draw construction, p95 | 5.95 ms |
| Peak RSS, stationary / pan | 276 / 292 MB |
| World preparations, stationary / pan | 3 / 3 |

These short runs include startup and are not a presentation-FPS comparison:
macOS presentation callbacks had uneven coverage, especially in the sanctuary
pan run (74 presentation samples versus 501 draws). The stationary sanctuary
retained its ground and architecture for 819 field frames with eight static
renders. [Raw measurements](media/hearth-v2/performance.json). Reproduce with
`scripts/bench-rust-ui.py hearth-sanctuary hearth-sanctuary-pan --seconds 12 --output /tmp/hearth-v2-perf`.

The subsequent [satellite terrain pass](RUST-SATELLITE-TERRAIN.md) applies a
shared ground projection and persistent landforms to the surrounding projects.
It keeps this authored Hearth as the visual benchmark.
