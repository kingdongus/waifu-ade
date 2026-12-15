# Performance review

## Retained interface and a 60 Hz world — 13 November 2026

With the default settings the Hub redraws the window whenever a companion or a
creature exists, in the background too. A profile of that steady state showed
no hot spot in the app's own code: a frame cost 1.5 ms of main-thread work at
the Hearth, nearly all of it GPUI building, laying out and painting elements,
at about 6 µs each. Removing every companion sprite, label and pill saved 13%.
The rest was interface that looks the same from one frame to the next.

- Worktree pills and project titles are views of their own
  (`hub/retained.rs`), built from a key and built again only when the key
  changes. A change of place or size is drawn in the same frame (GPUI's own
  check); the frame a key changes in, the part is drawn in the field's own
  layout, uncached, so its content is never a frame old.
- The tab bar and the bottom bar's buttons are retained the same way
  (`chrome.rs`). Main works out what each shows every frame; the frame that
  changes, the bar is drawn in the flow as before, so nothing is shown late.
- The Beacon is drawn again only when it would look different: a shard on
  another device pixel, a growth step, a pulse. It was rebuilt every frame.
- The backdrop's silhouettes are tessellated once per size and translated;
  its bands and stars are computed once. The sprite cache keeps its byte
  total as images come and go instead of summing every entry each frame, and
  the draw order within a clearing is sorted on keys worked out once.
- The world steps at 60 frames a second at most, on a schedule of its own: a
  120 Hz display calls back twice as often, and a call well ahead of the next
  step only asks for the next call. A late call still steps. This is the one
  change that can be seen: motion on a ProMotion display is as smooth as on
  any other, no smoother. The owner's decision.

Companion labels are deliberately not retained. GPUI replays a retained view
primitive by primitive, while a freshly painted line of text is ordered once:
with 48 labels overlapping, replaying cost 9% more than building them.

Paired runs on this Mac (M5 Pro, 120 Hz), baseline `54e78de`. Draw time is
GPUI's CPU time per frame from a `hub-profile` build, the median of
alternating six-second runs, before the 60 Hz step:

| Scene | Draw, median per frame |
| --- | ---: |
| Hearth, 6 companions | 1.58 → 1.12 ms |
| One island, 18 companions | 1.49 → 1.13 ms |
| 48 companions, 118 lights, particles at 400% | 2.66 → 2.21 ms |

Process CPU over 15 seconds including startup (`scripts/bench-rust-ui.py`,
release + selftest, single runs), with everything above:

| Workload | CPU seconds | Field drawings |
| --- | ---: | ---: |
| `hearth-sanctuary` | 5.15 → 2.67 | 1,937 → 1,045 |
| `hearth-sanctuary-pan` | 4.83 → 2.64 | 1,936 → 1,059 |
| `hub-crowded` | 4.91 → 2.66 | 1,935 → 1,041 |
| `hub-pan` | 4.96 → 2.71 | 1,931 → 1,069 |
| `biome-identities` | 6.52 → 3.48 | 1,926 → 1,066 |
| `swamp-busy` | 6.54 → 3.56 | 1,935 → 1,047 |
| `hub-effects` | 7.24 → 5.00 | 1,940 → 1,048 |
| `hub-effects-pan` | 6.81 → 4.58 | 1,938 → 1,062 |
| `journal` | 5.53 → 3.10 | 1,923 → 1,065 |
| `hub-resize` | 8.84 → 7.13 | 1,923 → 1,157 |
| `chat-1000` | 1.34 → 1.03 | 307 → 178 |

Peak memory moved by a few MiB either way. Timings drift by several percent
between runs with the machine's load and clock speed, so every comparison
alternated the two builds; a number from one day is not comparable with
another day's.

What it does not change: pills, titles, labels and both bars match the baseline
pixel for pixel in the scenes compared (the first version of the pills did
not: GPUI rounds half device pixels toward zero in the coordinates of a layout
root, so an overhanging glyph box rounded the other way inside its own view;
retained parts now start 64 px up and left of their box). The backdrop's
vertices differ from before by float rounding, far below a pixel.

### Remaining costs

At the Hearth a frame now costs about 1.1 ms: 0.3 ms is an empty GPUI window
drawing and presenting, 0.2 ms the separate render pass Metal needs for the
backdrop's paths (one batch: the pass could be issued before the main pass in
the vendored renderer, saving an encoder), and the rest the companions,
retained scenery replays and lighting. `hub-resize` is bounded by terrain
regenerated while an island's extent eases, not by drawing.

Every animated frame is still a whole-window frame. Most are not identical to
the one before (lights flicker and the backdrop travels continuously), so
skipping them would change what is seen.

### What keeps the Hub drawing

The Hub asks for frames only while it is watched, shown and something moves, and a frame costs
about the same whether one thing moves or ten. The self-test's `hub:` line ends with `moving=`,
the names of what moves, in the order `HubView::animating` asks them (`MOTION` in `hub.rs`):
`mail`, `flow`, `uber`, `satellites`, `lifecycle`, `companions`, `residents`, `particles`,
`rewards`, `hearth`, `weather`, `background`, `lighting`; `none` when nothing does, and
`paused:` in front while the Hub is not watched or not shown and so draws nothing.

With the settings as shipped an idle Hub never reports `none` (measured 2026-11-14: a Hub with
two companions reports `lifecycle,companions,residents,hearth,weather,background,lighting`;
`lifecycle` ends eight seconds after an island appears). What each source needs:

| Source | Moves while |
|---|---|
| `companions`, `residents` | anyone is on the field, or residents are drawn; not with reduced motion |
| `hearth` | the Hearth is in view or anyone works; with reduced motion only while energy flies or the Beacon settles |
| `weather` | the weather setting is on; not with reduced motion |
| `background` | background depth is on and the static background is off; not with reduced motion |
| `lighting` | lighting is on and its ambient light is changing |
| `mail`, `flow`, `rewards`, `satellites`, `lifecycle`, `particles`, `uber` | something of theirs is under way, also with reduced motion (`uber` excepted) |

So the drawing stops when the window is out of view, when "Pause the Hub in the background"
(`pause_unfocused`) is on and another app is in front, or, with the window in front, only under
reduced motion once nothing is under way. Turning weather and the background's drift off is not
enough by itself: companions, residents and the Hearth in view keep the Hub drawing.

### A hundred companions on a dozen islands (2026-11-15)

The target is a Hub that stays smooth at that size, above all while the camera moves. New
workloads in `scripts/bench-rust-ui.py`: `hub-hundred` (the whole field), `hub-hundred-close`,
`hub-hundred-idle`, and `hub-hundred-pan` and `hub-hundred-zoom`, which move the camera in every
frame (`--glide pan|zoom`, ten seconds of it) as a hand on the trackpad does; the older pan demo
nudges it ten times a second.

Where it stood (`f5c69570`), median draw time per frame, profile build:

| Workload | Draw | What it means |
|---|---|---|
| hub-hundred | 15.7 to 17 ms | over the 16.7 ms a 60 Hz frame has: about 46 frames a second |
| hub-hundred-pan | about 20 to 25 ms | every scenery layer rebuilt in every frame |
| hub-hundred-zoom | did not finish | every sprite resampled in every frame; the main thread did nothing but draw |

Of the 15.7 ms of the still view, the field was 14.3: the companions 10.8 (108 µs each), their
labels 2.2. A sampled frame was GPUI's element pipeline throughout: building and requesting
layout 31%, painting 28%, prepainting 18%, layout 8%, with `memmove` of element structs and the
paint-order tree on top by self time. An element costs about what it always did; there were
simply some fifteen per companion.

**Companions are painted, not laid out** (`hub/sprites.rs`). A clearing's companions are a list
of things to paint (rasters as `pixels::Quad`, outline rings), one list of hit areas with one set
of pointer listeners, and the field's labels are one list painted from one element. Ubermode's
aura and sparks stay elements, in their place in the order. An encounter returns quads. Hover,
press, carry, click and the menu are handled by the hit layer; a screenshot of the crowded Hub is
the same as before but for one label line that sat a pixel lower and is now snapped as layout
snapped it. `hub-hundred`: 15.7 ms to 10.1 ms in the one valid run so far.

**No resampling while the zoom moves** (`pixels::set_zooming`). A raster is kept resampled to
its exact size on screen, so that GPUI's linear sampling shows pixel art pixel for pixel, and was
keyed by that size: a continuous zoom resampled every sprite and uploaded a texture for it in
every frame. While the zoom is in motion the raster a sprite already has is drawn at the new
size, scaled by the GPU; 140 ms after the last change everything is drawn exactly again. During
a zoom the art is therefore slightly soft, and crisp the moment it stops.

**Scenery is painted from kept lists** (`hub/scenery.rs`). A scenery layer (ground, background,
foreground of an island) is a list of rasters at places in its box, painted by one element. While
the camera moves, the list worked out a moment ago is painted again, moved with the island and
scaled by the GPU; it is worked out exactly again when the camera rests (140 ms), or sooner once
the window is no longer within what was prepared. Terrain half a screen beyond the view is in
the list, so what a pan brings into view is there. A pan does not make rasters stand in for
other sizes: that is for a moving zoom only. Rasters outside the
window are not painted, and labels outside it are not shaped.

**Islands that count as established** (`--established`): for the first eight seconds of a run
every island is materialising (see below), which a short run spent half its time in. The
`hub-hundred` workloads start with islands established.

Median draw time per frame, profile build, 15 s runs on a quiet machine, after all of the above:

| Workload | `f5c69570` | Now |
|---|---|---|
| hub-hundred | 15.7 to 17 ms | 5.1 ms |
| hub-hundred-close | | 3.7 ms |
| hub-hundred-pan | about 20 to 25 ms | 3.9 ms |
| hub-hundred-zoom | did not finish | 3.9 ms |
| hub-hundred-idle | | 5.0 ms |

Frame gaps are steady at the display's 16.6 ms in all five.

Still to do: the Hearth's layers rebuild their elements in every frame of a pan or zoom and want
the same treatment; while an island materialises or retires its layers are wrapped in a changing
opacity (cause 2 below); terrain chunks can show faint seams while the zoom moves.

Seen while checking this, and not caused by it: in the `swamp-busy` fixture an island is drawn
without its ground from about eight seconds into a run (companions, plants and edge pieces stay).
The build from before the scenery change does the same. Not looked into yet.

### A regression since the sweep, and its first cause (2026-11-14)

Thirty-second alternating runs of `4829ebf` (where the sweep above ended) against `bd951960`,
profile builds, median draw time per frame: hearth-sanctuary 1.17 ms to 2.34 ms, hub-crowded
1.13 ms to 2.19 ms, CPU +50%. The whole difference arrived with `73fd6999`.

A profiling build can now leave named parts of the window undrawn (`WAIFU_SKIP=part,part` with
`--features hub-profile`; the names are where `crate::skip` and `hub::part` are called), so a
part's cost is the difference against a run that draws everything. On the crowded Hub that
showed weather, atmosphere, lighting, backdrop and scenery at under 0.1 ms each, and the
companions' combat encounters at 0.55 ms.

**Cause 1, fixed.** For every companion in an encounter, in every frame, `combat::draw` built the
list of all the biome's creatures and sorted it by a hash of a freshly formatted string, to look
up the one creature it had chosen when the encounter began. The creature is now chosen once and
looked up by id. Measured before and after on the same build otherwise: hub-crowded 2.19 ms to
1.75 ms, hearth-sanctuary 2.34 ms to 1.67 ms.

**Cause 2, not fixed.** While an island materialises (eight seconds after it first appears) and
while it retires (ten seconds), its scenery layers are wrapped in a changing opacity, and GPUI's
view cache keys on opacity: one layer per island is rebuilt every frame for that time
(`scenery_renders` 1,290 in six seconds against 24 at `4829ebf`). Benchmarks start with new
islands, so a run under eight seconds is entirely inside this phase; an app whose islands are
established does not pay it. Runs meant to measure the steady state have to be longer than that.

**Still open.** About 0.5 ms per frame against `4829ebf` is not yet attributed. After the fix
the crowded Hub's parts read: companions 0.39 ms (encounters 0.16), the Hearth 0.33, labels 0.20,
pills 0.10, bar 0.12, tab bar 0.08, a dozen layers at 0.03 to 0.07 each, and 0.41 ms with the Hub
not drawn at all. The same breakdown of `4829ebf` is needed to say which of these grew.

### The architecture work did not change frame cost

Alternating runs of `73fd6999` (before it) and `16733987` plus the motion fix (after 30 commits
of it), profile builds, median draw time per frame:

| Workload | Before | After | Rounds |
|---|---|---|---|
| hearth-sanctuary | 2.37 ms | 2.38 ms | 3 of 6 s |
| hub-crowded | 2.41 ms | 2.33 ms | 6 of 8 s |
| biome-identities | 4.06 ms | 3.99 ms | 3 of 6 s |

A first run of hub-crowded with three rounds read +7%; six rounds read -3%. Differences of this
size are noise.

## Hub lighting and frame pacing

The post-lighting pass targets the Rust Hub's GPU work and animation timing.
The original shader evaluated every selected light at every map pixel. At
118 lights this cost 6.9 ms on average in the crowded benchmark.

- The lightmap now selects lights per 32×32 tile in the vertex shader. Pixels
  evaluate only lights touching their tile, preserving the original float32
  accumulation order, falloff, resolution and source budget.
- Active world animation advances on GPUI's display callbacks, with one pending
  callback per Hub (since capped at 60 steps a second, above). The 80 ms fallback handles housekeeping and hidden/reduced
  scenes. It does not compete with the display clock while animation is active.
- Party grouping, layout, plan signatures and walker-boundary lookup are retained
  until membership/state/name, biome or viewport changes. Replacing a companion
  in an unchanged-size worktree refreshes its session identity too.
- The image cache sorts eviction candidates every 32 frames instead of every
  frame; exceeding its 64 MiB budget still triggers an immediate sweep.

No particle counts, sprite resolution, animation assets or lighting settings
were reduced. Two stress fixtures use a 1600×1000 logical window at 2× display
scale, 400% particle density, a 128-light budget and active combat/letters.
The stationary fixture has 48 companions across three crystal islands; the
panning fixture has 36 companions across three biomes.

Paired 15-second runs against `7940d11` on this Mac:

| Stress scene | Mean lighting GPU, production | CPU draw p95, profiled | CPU draw p99, profiled |
| --- | ---: | ---: | ---: |
| 48 companions, 118 lights, ~450 particles | 7.21 → 0.98 ms | 4.58 → 3.88 ms | 7.91 → 4.74 ms |
| 36 companions, camera pan, ~420 particles | 4.38 → 0.51 ms | 4.27 → 4.04 ms | 7.89 → 7.72 ms |

The profiled runs' median presentation intervals were 16.7 ms; p99 was about
24 ms, so occasional slower frames remain. An unchanged world prepared only
three times across roughly 1,020 draws, with one lightmap allocation. Peak RSS
in the production stress scenes rose by about 3 MiB. CPU process time fell
5.05 → 4.83 s and 5.06 → 4.45 s in those scenes, but did **not** uniformly fall
in the lighter workloads (startup included). Draw counts vary with presentation
pacing and are not FPS. [Raw measurements](media/hub-lighting-performance.json)
include all six workloads and the separate profiled runs.

Optional `--features hub-profile` builds record GPUI's complete CPU draw
histogram, including native layout and paint. This instrumentation is excluded
from normal builds. The old timer rarely marks consecutive frames as GPUI
animations, so its presentation-interval samples are too sparse for a fair
before/after FPS comparison. GPU command-buffer times and CPU draw times are
reported separately; neither alone is an end-to-end frame-rate guarantee.

```sh
python3 scripts/bench-rust-ui.py hub-effects hub-effects-pan --output /tmp/hub-after
python3 scripts/bench-rust-ui.py hub-effects --sample --output /tmp/hub-cpu-sample
cargo run --release --manifest-path app/Cargo.toml -p companions --features selftest --example lightmap-proof
```

`lightmap-proof` compares actual Metal output with the original lighting equation
at 13 light counts (0–128, including every 32-bit mask boundary) and three map
resolutions. Partial tiles, offscreen lights, tiny radii and overlapping lights
are covered. All 39 cases stayed within 1/255 per colour channel. Existing
native captures also verify that terrain, foliage and companion pixels receive
light while toolbar and label pixels remain unaffected.

## Rust native UI — 2026-11-12

The native sweep covered chat/history, world composition, animation clocks, panel
caching, transcript indexing, terminal output batching and background observers.
The largest repeated costs were offscreen chat elements and static world scenery.

- Chat mounts only visible rows plus 400 logical pixels of overscan. Fixed row
  heights preserve the full scroll range; selection/copy uses the complete text
  model, including unmounted history. Wrapped rows are shared rather than cloned
  on every blink or typewriter tick. New replies follow the bottom only when the
  reader is already there.
- Chat and Archive tabs retain their views. Hidden/folded chats pause cosmetic
  animation and poll messages once a second. Permission heartbeats continue at
  the same two-second interval; active chats still poll at 240 ms.
- Satellite terrain/background foliage and foreground foliage retain separate
  drawings. Camera, viewport, display scale, terrain generation and composition
  changes invalidate them; walking, combat and wildlife do not. The Hearth also
  now retains its actual drawing between animations.
- The animated parent is deliberately **uncached**: GPUI 0.3.12 sets its refresh
  flag while rebuilding a cached parent, which forces nested cached children to
  rebuild too. Retaining the parent had defeated the child caches. Counters now
  record actual scenery/Hearth render calls, not just invalidation requests.
- That sweep introduced a 16 ms animation clock, since replaced by the display
  callbacks described above. Sprite animation rates still use their authored
  timings. Hidden/reduced-motion behavior, culling,
  population budgets, pixel alignment, shadows and all visual assets are retained.

A paired run on this Mac used release/selftest builds, isolated fake core/state,
1,000 alternating chat messages, and identical 15-second workloads. CPU time is
user + system time from macOS `time -lp`, including startup; RSS is peak process
memory. These are single-run diagnostics, not GPU timings or guaranteed FPS.

| Workload | CPU seconds before → after | Peak RSS MiB before → after |
| --- | ---: | ---: |
| 1,000-message chat tab | 9.35 → 0.96 | 434.6 → 243.4 |
| 18 companions, combat and wildlife | 1.95 → 1.61 | 208.5 → 226.3 |
| Six companions with horizontal camera pan | 1.97 → 1.80 | 201.2 → 230.8 |
| Quest journal over the animated Hub | 2.16 → 2.15 | 305.3 → 332.8 |

The crowded Hub drew its animated field 225 → 567 times in the same workload.
Static retained scenery trades a modest amount of memory for less repeated work.
The chat mounted 12 of 1,500 layout rows; average element-construction time fell
from 15.46 ms to 0.67 ms (including initial layout). This timing excludes native
layout, painting and presentation. A single unusually large message is still one
row; this pass bounds history elements, not every line within that message.

Reproduce with a release build compiled with `--features selftest`:

```sh
python3 scripts/bench-rust-ui.py --binary /tmp/before-waifu-ade --output /tmp/perf-before
python3 scripts/bench-rust-ui.py --output /tmp/perf-after
python3 scripts/smoke-hearth.py scenery-retained chat-history chat-history-top chat-history-select chat-history-small chat-history-stream chat-history-reader
```

Each benchmark writes screenshots, native diagnostic logs and `metrics.json`.
The smoke cases assert bounded chat rendering, copied visible text and complete
history selection, reader scroll preservation, new reply arrival, and actual
static-layer reuse. Existing camera, dragging, hover, reduced-motion and panel
checks cover the shared rendering changes. No live sessions are used.

The subsequent [dynamic lighting pass](RUST-LIGHTING.md#performance-snapshot--12-november-2026)
adds a reusable Metal illumination map while preserving those retained layers.
Its 32-light concurrent-work fixture averaged 1.53 ms for the light pass and
allocated the target once. The paired 15-second Hub benchmarks add 0.63–0.92 CPU
seconds and roughly 6–7 MiB peak RSS; chat changes from 1.33 to 1.40 CPU seconds.
Full measurements, test scenes and limitations are in the lighting handoff.

## Historical Herdr mod sweep

The November 2026 sweep covered Hub rendering, chat and panel updates, background
observers, transcript processing, and workspace discovery. Measurements used
Herdr 0.1.14 and Node 24 on macOS. Toolkit counts below measure JavaScript work
submitted to Herdr; they are not GPU frame timings.

| Workload | Before | After |
| --- | ---: | ---: |
| Walking frame, 2 projects / 10 companions: elements | 723 | 154 |
| Same frame: toolkit calls | 5,456 | 1,190 |
| Same frame: new terrain paths | 61 | 0 |
| Walking frame, 20 projects / 60 companions: toolkit calls | 27,250 | 7,078 |
| 10 unchanged chats / 10 companions over 10 seconds: permission-file reads | 500 | 50 |
| Same workload: explicit panel notifications / global shared writes | 50 / 5 | 0 / 0 |
| 375 KB synthetic transcript: layout | 16.18 ms | 6.30 ms |
| 128 KB unbroken token: wrapping | 1,503 ms | 6.23 ms |
| Unchanged subagent poll: bytes read | 15.90 MB | 13.8 KB |
| Same poll, warm process-independent cache | 52.2 ms | 0.8–1.3 ms |
| Workspace discovery, 9 terminals / 3 worktrees | 230 ms | 54 ms warm |
| Same discovery: Git subprocesses | 12 | 3 cold / 0 warm |

The observer measurements used a copied local state snapshot and produced the
same displayed results. Source transcript contents are not stored in the cache.

On the live Hub with two projects and six companions, paired eight-second
samples of the Herdr process measured **34.7% → 25.3% of one CPU core**. Scenery,
window size, and companion count were unchanged. This is a short observation,
not a universal frame-rate guarantee. Native screenshots and status checks
confirmed the scene remained intact and reported no render errors.

## Changes

- Scenery and atmosphere live in retained views. Walking invalidates the actor
  layer; geometry and decoration trees are reused until terrain changes.
- Closed context menus are constructed only when opened. Terminal data crosses
  the native bridge once per walking frame.
- Poll coordination spans independent mod copies without shared-state writes for
  locks or timestamps. Only changed display data triggers global redraws.
- Transcript watches match exact data paths, excluding heartbeat files and
  similarly named terminals. Unchanged reads do not reparse or redraw chats.
- The Hub does not load an invisible transcript or poll an invisible portrait.
- Companion mail watches a bounded metadata feed, with one small backup read per
  second per visible Hub. Reads and animation pause on an unshown tab or inactive
  window, without replaying missed deliveries. A separate retained layer redraws at 30 FPS only during flights;
  broadcasts are capped at six concurrent letters and 24 queued deliveries.
  It does not notify scenery, scan transcripts, or start helper processes.
- Closing a floating chat explicitly releases its JavaScript references and
  timers. Disposal targets that instance, preserving other views of the session.
- Long unbroken words wrap in linear measured work and preserve Unicode.
- Background observers cache derived display data across helper processes.
  File identity, size, modification time, and change time invalidate transcript
  entries. Quota expiration is recalculated even when the source is unchanged.
- Workspace display uses one combined Git probe with a cache of at most 30
  seconds. Launch and deletion checks still inspect current state directly.

## Regression checks

```sh
node --test test/observers.test.ts
```

Tests assert work counts and invalidation behavior instead of machine-dependent
timing thresholds. Native checks exercise initial terrain and completed retained
scenery, with and without foliage. Existing tests cover interaction behavior.

## Remaining costs

The Hub now owns its pan/zoom camera and culls whole islands outside its viewport.
At the performance fixture's default view, both 8-project and 20-project worlds
submit 145 elements / 1,177 builder calls per walking frame. This depends on how
many islands are visible; a zoomed-out overview still includes the entire party.
Camera pan retains scenery; percentage-based geometry also survives zoom without
new script path construction. Background movement invalidates only its retained
view. Ambient drift runs at most once per second and skips unchanged pixel positions.
The remaining live profile includes native layout, scene materialization, and
painting; retaining script views does not eliminate that host-side work.

CLI startup is approximately 93 ms in the measured environment. Herdr's compact
terminal listing omits labels, requiring individual lookups for discovery. Agent
completion hooks still parse historical transcripts when a turn ends. These
costs remain candidates for a later pass; they do not cause idle transcript scans.

## Second pass (9 November 2026)

Measured with 13 companions on a Mac under a load average of 60–80 at the
time, so absolute times are several times what an idle machine shows; the
ratios and frequencies hold. The main thread's profile was layout and the
image cache, with script at about 4%: the costs were process starts and the
size of what was rebuilt per frame, not script speed.

| Cost | Before | After |
| --- | ---: | ---: |
| Claude status line, per report (after each message, every 30 s, every session on the machine) | 1.3 s Node CLI boot | ~0.35 s shell under load (a bare `sh -c true` was 0.12–0.25 s) |
| Hub observers per minute | ~24 processes (quest board 5 s, workspaces 10 s, subagents 5 s) | 4–5 `observe` runs (5 s busy, 20 s idle) |
| Terminal listing | `hc ls` + one `hc get` per terminal (17 processes) | the first line of `hc events --json` (1 process) |
| Chat with a typing message | every visible row rebuilt per 40 ms tick | one retained row redrawn per tick |
| Hub with its tab hidden or Herdr in the background | 80 ms walk and redraw | islands finish building; no walk, no redraw |

Live, with two floating chats open and companions replying, the main thread
had been busy about 68% of the time; with the Hub shown, no chat open and
five agents working, Herdr measured 3.8% of a core after the pass.

## Changes

- `bin/companion-statusline` keeps Claude's raw report for the observers and
  runs the previous status line, from plain-text sidecars written at install
  and launch. The subagents observer computes vitals when it reads them.
- `waifu observe` returns the quest board, workspace rows and children from
  one terminal listing; the mod polls it at one adaptive interval and
  publishes once per completed load. `Herdr.terminals()` reads the events
  snapshot and falls back to `ls` and `get` on an older core. The CLI entry
  enables Node's compile cache before loading the rest.
- Chat rows are retained `ChatRow` views, re-propped only when their drawing
  changes; typing, effects and selection notify the rows they touch. A chat
  on an unshown tab skips the animation.
- The Hub's scene frame and ambient drift, and the chats' portrait polls,
  pause while the view is on a hidden tab or the window is inactive.

## Remaining costs

Each prompt, message and turn-end hook, and every `waifu` command an agent
runs, still boots the CLI (0.6–1.2 s here with the compile cache). A
long-lived helper or a bundled entry would remove that; the hooks' latency
is also felt by the agents, which wait for them. Sessions launched before
the status-line change keep the Node collector until they restart.

The November 13 dynamic-lighting restoration changes the local equation to
projected ellipses and a local-gain cap. `lightmap-proof` now tests that equation;
`restoration-proof` and the `restoration-*` smoke cases supersede the old
`lighting-proof` scenery coordinates for the current sanctuary artwork. See
[DYNAMIC_LIGHTING_RESTORATION.md](DYNAMIC_LIGHTING_RESTORATION.md) for native
receiver measurements, source bindings, and the before/after cost sample.


Resonance flow has a global six-packet budget (gathering included), two per route,
three trail samples per packet, a 64-source pending window and two receiving rings.
The pure scheduler tests include 80-source fairness and pause/removal handling.
Travel uses 64-sample arc-length tables and bounded history; sprite sampling emits
one quad per physical pixel so zooming out does not multiply alpha. Foreground
art and world labels mask packets. Receiving masks add linear teal radiance to the
existing Beacon material with 16 cached envelope levels and the existing image-cache
budget; they never brighten the entire scene. Native smoke cases `flow-*` record
packet counts, arrival envelopes and rendering counts alongside world frames.

## Regression check after a day of features (2026-11-16)

`7b0fb63f` (the head measured in "A hundred companions on a dozen islands") against the head a
day later, which adds bold weather, sky cycles, biome pillars, combat choreography, the
Rootmind, the chat overhaul, debug islands, folding pills and the review flow. Profile builds,
alternated three times each, ten seconds a run, medians. Draw time is the p50 of
`frame-profile: draw`.

| Case | Before | As found (`cc672357`) | After the fixes (`8a5966e3`) | CPU, after |
|---|---|---|---|---|
| `hub-hundred` (still) | 5.27 ms | 4.71 ms (see below) | 5.08 ms (−4%) | +2% |
| `hub-hundred-idle` | 5.28 ms | 4.97 ms (see below) | 5.16 ms (−2%) | +5% |
| `hub-hundred-pan` | 3.87 ms | 4.02 ms (+1%) | 3.98 ms (+3%) | +4% |
| `hub-hundred-zoom` | 3.87 ms | 4.09 ms (+5%) | 3.97 ms (+2%) | +4% |
| `hub-hundred-close` | 3.69 ms | 4.06 ms (+10%) | 3.77 ms (+2%) | +4% |

Every case is now within a few percent of the earlier head, which is about what three rounds
can tell apart. A second comparison after a review's changes put the zoomed-in case at +6%
(3.64 → 3.84 ms) and the still view at −3%, so read the zoomed-in case as 0.1 to 0.2 ms slower,
not as level. Two things were found and fixed on the way.

**Zoomed in was a tenth slower, all of it in the weather layer.** With weather skipped
(`WAIFU_SKIP=weather`) the two heads drew alike; with it, the new one was 0.45 ms slower. It was
not what is painted (the case shows twelve particles) and not a render pass (weather images are
ordinary sprites). The particle budget had tripled, from 256 to 768 candidates a frame over the
islands in view, and each candidate was tested against the pixels of every plant on its island
and against the island's outline, and only then asked whether it can be seen at all. In calm weather an event particle has no opacity, so nearly
all of them paid for the tests and were dropped. The faint ones are now dropped first.

**The still view looked 11% faster and was not.** It drew about 760 frames in a run where 680
are due: the Rootmind stepped itself on a 33 ms timer of its own and so had the window drawn
between the Hub's 60 Hz frames. Those extra frames are cheap, which pulled the median down
while the CPU time went up. The Hub now steps the Rootmind with its own frames; the frame count
is level (676 against 675) and the median is an honest 5.1 ms.

How it was found, for the next time:

- Single runs differ by a few tenths of a millisecond. The first per-part numbers, from single
  runs, put two-thirds of the cost on the pillars; medians of three alternated rounds put it on
  the weather. `abk.py CASE none weather spires` in the scratch scripts does the latter.
- A run with the screen locked reads about a millisecond high on both heads. Check the
  frontmost app (`lsappinfo front`) before and after.
- A changed frame count is a finding in itself: compare `frames`, not only the median.

Also changed, with no effect these cases can show: an island's particle images are looked up
once a frame, not per particle; the islands' budget shares are worked out once a frame, not
once an island; a mist bank with no strength is not painted; a biome's manifest is read once;
the pillar layer joins its file paths once.

**What this does not cover.** The fixture runs the weather's natural cycle, with no event
forced and few fights. A forced weather event at full particle budget, thirty fighters and an
island materialising are untested by these cases.

## The sky beam and the denser flow (2026-11-17)

The Hearth now shows how busy the party is with a beam over the Beacon, a flow of packets that
grows with the work, a wider Beacon light and a flare on success (`docs/RUST-HEARTH-V2.md`,
"Sky beam"). Draw time, median of three alternated 8-second runs with 100 working waifus on
twelve islands:

| Case | Before | After | Change |
|---|---|---|---|
| `hub-hundred` (beam alone, against `7b0fb63f`) | 4.81 ms | 4.88 ms | +1% |
| `hub-hundred` (flow, light and flare, against the beam alone) | 4.89 ms | 4.82 ms | −1% |
| `hub-hundred-pan` (same) | 3.96 ms | 3.97 ms | 0% |
| `hub-hundred-close` (same) | 3.76 ms | 3.65 ms | −3% |

All four are inside the run-to-run noise of these cases (about ±3%). The flow went from at most
6 packets in flight to at most 18 without costing frame time because a packet's pixels are now
tested against the buildings and plants near it and no longer against every one in the Hub.
One earlier round of this comparison gave 9 to 15 ms for both builds alike and was discarded:
something else was using the machine.

## Splitting the large files (2026-11-17)

`hub.rs`, `chat.rs`, `menus.rs`, `panels.rs` and `main.rs` were split into 25 smaller files
without editing the code moved. The compiler may still inline differently across the new
module boundaries, so the builds before and after were compared (draw time, median of
alternated 8-second runs, 100 working waifus):

| Case | Before | After | Change |
|---|---|---|---|
| `hub-hundred` | 4.49 ms | 4.59 ms | +2% |
| `hub-hundred-pan` | 4.11 ms | 4.16 ms | +1% |
| `hub-hundred-zoom` | 4.12 ms | 4.03 ms | −2% |
| `hub-hundred-close` | 3.51 ms | 3.27 ms | −7% |

`hub-hundred` is from three rounds; the screen locked during the third round of the other
three, so theirs are from two (the locked round read 5 to 17 ms for both builds and is not
counted). The differences are inside the noise of these cases.

## Island loading, camera movement and fades (2026-12-15)

A trace of the 100-waifu field put six of the longest draws in the first
second. Terrain arrives two islands at a time. Each arrival built local mist
and dampness masks on the main thread, walking the entire coastline up to
five times per pixel. Each row now shares three sets of shoreline crossings,
and all pixels share the 16 mist phase offsets. The coverage rule is the same
at edges and inlets.

The Hearth uncovered a different cost. GPUI redraws a cached view when its
parent's opacity changes. During island fades we can reuse the same scenery
quads and apply the current opacity. A change to the art still invalidates
them, and the end of a zoom still gets an exact raster.

During animation, the field shares the layout, batches sprites and skips
empty mail and reward work. Combat checks the full movement again when its
inputs change, including the pose and terrain. Camera movement reuses the
Rootmind's hit regions. Sprite scaling copies the nearest RGBA pixels directly.

Compared with `ef4734ee` using alternating release builds with `hub-profile`
and `scripts/bench-rust-ui.py --seconds 10` at 1600 × 1000. Each column
reports the median across runs. Draw percentiles measure CPU time in GPUI,
including island loading. CPU seconds cover the whole process. Field draws
include self-test redraws.

| Case | Pairs | Draw p50 (ms) | Draw p95 (ms) | Draw p99 (ms) | CPU (s) | Field draws |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `hub-hundred` | 4 | 5.15 → 4.92 | 9.86 → 6.99 | 62.0 → 19.1 | 5.39 → 4.82 | 658 → 678 |
| `hub-hundred-pan` | 4 | 6.12 → 5.43 | 12.00 → 6.64 | 66.5 → 18.6 | 6.06 → 5.15 | 640 → 680 |
| `hub-hundred-zoom` | 3 | 5.91 → 5.52 | 10.79 → 7.34 | 66.8 → 19.3 | 6.06 → 5.17 | 638 → 676 |
| `hearth-sanctuary` | 4 | 3.13 → 3.08 | 8.79 → 7.84 | 16.9 → 14.0 | 3.67 → 3.42 | 670 → 685 |
| `swamp-busy` | 2 | 3.51 → 3.56 | 10.85 → 8.84 | 33.2 → 18.6 | 4.49 → 3.93 | 659 → 685 |

The still and pan cases each include one extra pair because one new still
run drew only 428 frames and one baseline pan drew 369. Both low counts
remain in the medians. Typical presentation intervals stayed near 16.7 ms.
The p99 interval dropped from 79 to 30 ms while panning and from 82 to
28 ms while zooming. Some draws still miss a 60 Hz frame budget.

The Hearth and swamp median draws varied more between runs than between
builds. At the Hearth, median scenery builds per run fell from about 1,847
to 36. All four baseline runs failed the scenery reuse assertion after
logging their timings. All four new runs passed.

Two native checks now follow the renderer's budgets. The population total
includes the Hearth and every island colony. The sky can reuse textures
across up to 48 cells, while the depth layer still allows ten unique images.
Both builds produced 13 critters in the three-island swamp and 24–32
background instances during the zoom check.

Single pairs for `hub-hundred-idle` and `hub-hundred-close` put p99 draw
at 60.6 → 14.5 ms and 67.6 → 18.0 ms respectively. The highest peak RSS
of these cases was in the close-up, 699 → 691 MiB.
