# Island undersides and sky visitors

## Decision

Attach a seeded sequence of silhouettes to the exposed front cliffs of a
project island. Keep the highest contrast and most frequent motion on the surfaces
where people work. A visit belongs to the whole sky, so adding more projects
never increases encounter frequency.

## Terrain

Each `app/assets/terrain/undersides/<biome>.png` holds three 320 × 148
compositions stacked vertically. The terrain worker picks the centre from
the island seed. Once it reaches 600 world units, the two sides grow
independently. They use the other two designs first. Further pieces vary
in width, order and orientation. Existing pieces keep their identity when
an island grows, shrinks or comes back into view.

The top fifth blends with the exposed cliff. Leave open space between
recognizable shapes below that join. Check that each shape can hang from
above. Ancient Ruins uses carved masonry and a suspended mask. Flesh
Garden uses teeth and sinew without a pulsing focal point.

Forest has one waterfall. Each open city drain releases a slower strand
of ooze. `terrain/underside.rs` maps the source pixels in `outlets` through
the same scale, reflection and seam as the art. Update these coordinates
when moving an outlet. The cached raster owns the resulting positions so
water never moves ahead of a cliff during a terrain rebuild.

The Hub reuses one animated texture per liquid, drawn over the retained
ground with the same island fade. Reduced motion holds a still frame.
Undersides have no navigation, collision or hit targets. Empty chunk
margins are trimmed before caching to limit the cost of long, thin details.

## Encounters

Each wait is uniformly distributed from 65% to 135% of the selected mean
interval, measured between starts. The first visit gets the same wait.
Hiding the Hub pauses the clock. Restarting the app starts a fresh wait.
Changing frequency preserves the fraction left. There is no catch-up burst.

Visitors use west-facing 6 × 4 sheets in `app/assets/atmosphere/visitors`.
The renderer decodes just the active visitor on a worker, grades it once
for one of three distances, then releases the frames after the crossing.
Distant visitors are smaller, less saturated, fainter and move less when
the camera pans. The animation uses the existing background clock.

For review, build with `selftest` and run the `sky-visitors-shoal` and
`sky-visitors-off` cases in `scripts/smoke-hearth.py`. In a selftest build
`WAIFU_TEST_VISITOR` accepts a sheet stem to start partway through a pass.
Use the ecology cases for small islands and `underside-<biome>` for six
clearings. The Forest and Cyberpunk City cases record frames for checking
flow direction and alignment.
