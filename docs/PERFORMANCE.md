# Performance review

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
node --test test/hub-performance.test.ts test/performance.test.ts test/observers.test.ts
HERDR_APP=/path/to/herdr-app scripts/ci-herdr-check.sh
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
