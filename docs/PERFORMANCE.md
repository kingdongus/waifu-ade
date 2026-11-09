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
