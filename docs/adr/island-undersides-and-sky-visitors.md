# Island undersides and sky visitors

## Decision

Attach one silhouette per biome to the exposed front cliffs of a project
island. Keep the highest contrast and most frequent motion on the surfaces
where people work. A visit belongs to the whole sky, so adding more projects
never increases encounter frequency.

## Terrain

The terrain worker composites `app/assets/terrain/undersides/<biome>.png`
while rasterizing a satellite. The top fifth of the art blends into the
local cliff colour and follows the front edge. The lower part hangs from
that join. Keep attachments in the upper band and leave room for a
recognizable silhouette below it. Use subdued colours and check the join
on recessed and projecting ledges. The Forest waterfall uses a dithered
fade. Flesh Garden uses teeth and sinew without a pulsing focal point.

This shares lighting, caching and island fades with the terrain. Undersides
are static and have no navigation, collision or hit targets. Empty chunk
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
Use the ecology cases to check scale, occlusion and cliff attachment.
