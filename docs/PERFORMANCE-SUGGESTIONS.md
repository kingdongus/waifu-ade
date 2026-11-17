# Performance: what to investigate next (2026-11-16)

A read of everything added since the last performance sweep (`7b0fb63f` to `136b9b86`): bold
weather, sky cycles, biome pillars, tiered combat choreography, the Rootmind, the chat overhaul,
the Waifudex and Bestiary rework, debug islands, folding pills and the minimized Ubermode bar.

**Nothing here was measured.** The screen was locked, and a locked screen invalidates timings.
Every item is a suspicion from reading the code, ranked by how much I expect it to matter. Each
says how to confirm it. The numbers in `docs/PERFORMANCE.md` describe `7b0fb63f` and are stale
for the current head; the first step is a fresh baseline.

## Status

A baseline has since been run and two regressions found and fixed (the weather layer's
candidate tests and the Rootmind's own timer): see "Regression check after a day of features"
in `docs/PERFORMANCE.md`. Of the items below, parts of 1 (per-particle lookups, the manifest
read, the per-island budget pass) and of 4 (path joins) are done; their effect under a forced
weather event is still unmeasured. Items 2, 3 and 5 to 10 are open.

## Step 0: a baseline, and a load generator

- Re-run `hub-hundred`, `-pan`, `-zoom`, `-idle` on the current head and add the results to
  `docs/PERFORMANCE.md`. The last table was 5.1 ms still, 3.9 ms panning and zooming.
- **Debug islands are now the cheapest load generator.** Twelve of them at 8 waifus with weather
  held on "Always a weather event" is the worst case most of the items below describe. A
  self-test flag that creates N debug islands at start (for example `--debug-islands 12:8:4:event`)
  would turn that into a repeatable bench case without fixtures.
- The profiling build (`--features hub-profile`, `WAIFU_SKIP=part`) has no part names for the
  new layers. Adding `weather`, `pillars`, `rootmind` and `sky` would let each be switched off to
  read its cost directly, as `scenery` and `spires` can be today.

## Ranked suspicions

### 1. Weather: three times the particles, each with per-frame allocation and lookup

`app/crates/companions/src/hub/weather.rs`

- **What changed.** The shared budgets went from 256 to 768 particles, 32 to 96 impacts, and one
  to two mist layers per island (`weather.rs:329-331`).
- **Per particle, per frame.** `weather_layer` builds a file name with `format!` (the splash
  frame), calls `Weather::asset` (`weather.rs:457`), which builds a `"{biome}/{file}"` key with
  another `format!`, then builds the same key a third time for the pivot lookup
  (`weather.rs:470`). That is up to about 2,300 small allocations a frame at full budget.
- **A possible disk read per particle.** `Weather::asset` re-reads and re-parses the biome's
  `asset_manifest.json` whenever the requested key has no pivot recorded (`weather.rs:104-114`).
  Every image that exists has a pivot, so this is harmless for those. But if a biome is asked for
  a file it does not have (the six-image biomes and `splash_NN.png` or `rain_short.png` are the
  candidates), the miss is never remembered, and the manifest is read from disk again for every
  such particle in every frame. **Check first:** count `fs::read` calls in `asset` over one
  second on a six-image biome with an event forced. A negative cache fixes it.
- **The per-island pass redoes shared work.** `weather_layer` runs once per island and each time
  rebuilds the list of visible islands, sorts it by distance to the camera, and recomputes every
  island's requested budget (`weather.rs:312-331`). With a dozen islands that is a dozen sorts
  and 144 budget computations a frame. Computing it once in `prepare_weather` removes it.
- **One draw per particle.** Each particle is its own `paint_weather_image` call, a third
  material kind beside plain images and background images. Worth checking in the Metal frame
  capture whether weather particles break batches between themselves and the sprites around them.
- **How to confirm.** `weather.update_us` is already recorded per frame and shown in
  `debug_state`; read it at calm and at a forced event. Then `WAIFU_SKIP=weather` once the part
  exists.

### 2. Weather: sixteen mist masks per island, built on the UI thread

`weather.rs:226-270`, `weather.rs:297-309`

- When an island's surface is built, sixteen "bank" masks are filled pixel by pixel beside the
  mist and damp masks. At the 256-pixel cap that is about a million `put_pixel` calls, then
  eighteen GPU textures, on the UI thread.
- The surface is keyed by the island's shape. **If the key includes the radius, an island that
  is growing (materialisation takes 8 s, and "Island growth" eases) rebuilds all of it every
  frame it grows.** That would be a visible hitch whenever a project appears. Check what `key`
  is made of and whether it changes during growth.
- Memory: `bytes` is recorded as width × height × 4 × 18, about 4.7 MB per island at the cap.
  A dozen islands is over 50 MB of mist textures. `mask_bytes` in the weather diagnostic shows
  the real figure.
- Possible fixes: build the banks on a background thread as the terrain already is; build fewer
  phases; or translate one mask in the shader instead of baking sixteen.

### 3. Combat: route checks in bursts

`app/crates/companions/src/hub/combat.rs` (the `slot.checked` block), `hub.rs` (the `safe_motion`
closure passed to `combat.draw`)

- Every 500 ms, each fighting waifu tests whether its choreography has room: up to five scales,
  each a 15 × 5 grid, each point a call to `safe_motion`, which fits the walker to its bounds and
  runs `field.route(...)` through the island's obstacle field. That is up to 375 route queries
  per fighter per check.
- Slots start with `checked == 0`, so fighters that start together check together, and then
  again together every 500 ms. Thirty fighters is up to about 11,000 route queries in one frame,
  twice a second.
- **How to confirm:** a debug island with 30 working waifus; look for a frame-time spike every
  half second in the gap percentiles.
- Possible fixes: stagger the checks by a hash of the key; cache the result until the waifu's
  home or the obstacle field changes (both are rare); test the rectangle's corners and edges
  before the full grid.
- Smaller: `combat.draw` builds a `format!("combat:{key}:{id}")` receipt per fighter per frame
  for a map lookup.

### 4. Pillars: per-particle paths and a raster per brightness step

`app/crates/companions/src/hub/resonance.rs` (`Spires::draw`), `hub.rs` (the `blockers` list)

- **Per island, per frame**, the Hub builds a `Vec<Occluder>` of every plant on the island, each
  with a freshly joined `PathBuf` (`hub.rs`, before `spires.draw`), plus
  `repo.join("app/assets/pillars")` and a `format!("spire:{project}")`. An island has dozens of
  plants.
- **Per particle, per frame**, `draw` joins the particle sprite's path (`root.join(&sprite.path)`)
  to look its raster up.
- The pillar's own image is drawn through `idle_quad` with its glow quantised to 32 steps. Each
  step is a different cached raster, so a pillar that fades in or out builds up to 33 rasters
  per stage per island, and each build is CPU work. Check `pixel_resamples` and
  `pixel_cache_kib` while a pillar changes stage.
- `masks` keeps the full RGBA of every plant image that ever occluded a particle, decoded on the
  UI thread on first use (`image::open` in `draw`). That is a first-frame hitch and memory that
  never shrinks.
- Possible fixes: build the occluder list when the island's plants change, not per frame; key
  sprites by index, not path; keep an alpha-only mask (a quarter of the memory); decode off the
  UI thread.

### 5. The Rootmind: a view of its own that redraws on a timer

`app/crates/companions/src/hub/settlement/rootmind.rs`

- It is a cached view (`hub.rs`, `rootmind_view.cached(...)`) with its own timer and `notify`,
  drawing a 768 × 512 base and several full-size masks with changing opacity, plus particles.
- A changing opacity on full-size layers is the same shape as "cause 2" in
  `docs/PERFORMANCE.md` (the materialisation wrapper that defeats the view cache). Check how
  often it notifies and what one of its redraws costs: `rootmind.debug()` has the counters.
- Its `load` blurs and recolours the art pixel by pixel at construction, on the UI thread. That
  is startup time; measure it against the time to first frame.

### 6. Sky: small, but every frame

`app/crates/companions/src/hub/sky.rs`

- `prepare_sky` runs every frame. With "Sync time to system clock" on it calls
  `local_clock_hour()` each frame; that is a local-time conversion per frame for a value that
  changes once an hour.
- It writes two files every ten seconds, and on every sky event change, on the UI thread
  (`Sky::save`). So does weather (`Weather::save`) and the pillars (`Spires::save`). Each is
  small; together they are three synchronous writes on a ten-second beat. Worth moving to the
  background executor in one go.

### 7. Hover on a worktree pill is quadratic in waifus

`hub.rs`, the `hovered_workspace` test in the field loop

- While a pill is hovered, every waifu drawn runs
  `self.members.iter().any(|m| m.key() == key && ...)`, and `m.key()` allocates a string. A
  hundred waifus is ten thousand comparisons and allocations a frame, only while hovering.
- A set of the hovered worktree's keys, built when the hover changes, removes it.

### 8. The chat

`app/crates/companions/src/chat.rs`, `chat/presentation.rs`

- Each render calls `sync_local_draft` and `sync_pins`, and each calls `term_info(cx)` and
  builds a scope string before finding that nothing changed. Two allocations and two core reads
  per chat render; cheap, but the chat renders at tick rate while a reply types.
- Animated portraits: `talking_until` flips a frame every fourth tick and blinking adds redraws
  on an idle chat. A chat that used to rest between messages now redraws a few times a second.
  Compare `renders=` in the chat's `debug_state` over ten idle seconds before and after
  `d9567a63`.
- Every scroll event redraws the whole chat (`on_scroll` → `notify`), which the scroll fix of
  `bd1f761c` kept. The list is virtualised, so this should be cheap; `avg_render_ms` during a
  scroll confirms it.

### 9. Panels that sort and lower-case in render

`waifudex.rs`, `bestiary.rs`, `memories/browser.rs`, `inventory_ui.rs`, `hall.rs`

- Each filters by `to_lowercase()` of every candidate and sorts inside `render`. That is fine
  for a keystroke, and wasteful for redraws that change nothing (a hover, a tick). 126 characters
  and a few hundred creatures make it small today; it grows with the roster.
- The Waifudex stage (`waifudex/stage.rs`) and the Bestiary preview run their own timers. Check
  that they stop when the panel is folded or behind another window: `renders=` in the menu's
  `debug_state` while the panel is covered.

### 10. Main is redrawn more than it needs

`app/crates/companions/src/main.rs`

- `Main::render` refreshes the board, the observer and the inbox, pushes toasts, and calls
  `set_presentation` on every chat and tab, on every redraw. Anything that notifies Main at
  frame rate pays for all of it. The first cut of the minimized Ubermode bar did exactly that
  and was changed in review; it is worth auditing what else notifies Main at tick rate
  (`cx.observe(&hub, ...)` does whenever the Hub's members change).
- The debug island popup rebuilds its biome list from the catalogue on every Main render while
  it is open. Trivial, and only while open.

## What I looked at and do not suspect

- **Debug islands.** Their members are built when an island changes, not per tick; biome and
  weather lookups compare strings without allocating; the public member list is a slice.
- **Folding pills.** One enum comparison per title and per pill per frame; a closed pill has
  fewer elements than before.
- **The minimized Ubermode bar.** The chat view redraws itself at tick rate while minimized, with
  sixteen image elements. Main is not redrawn.
- **Sky cycles keeping the Hub awake.** `sky` is a new entry in `MOTION`, but `companions`
  already keeps the Hub drawing whenever anyone is on the field, and both give way to reduced
  motion.

## Suggested order

1. Baseline on the current head (step 0), with a debug-island bench case.
2. Item 1's disk-read check: five minutes, and potentially the largest single cost.
3. Items 1 and 3 with a forced weather event and thirty fighters: these are the two I expect to
   show in frame times.
4. Item 2 while an island materialises.
5. Items 4 and 5 through `WAIFU_SKIP` parts.
6. The rest are cleanups to take when the file is open anyway.
