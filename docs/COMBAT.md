# Overworld combat

Combat is a visualization of a companion's work episode. It changes no agent
instructions, permissions, quests, currency or Beacon progression. A direct
prompt gets an encounter without needing a quest.

## Signals

The CLI bridge writes a small, atomic `episodes/<terminal>.json` feed in its
state directory. The terminal, spawn and prompt ID identify an episode. Sixteen
recent episodes preserve outcomes that occur between GUI polls. Queued messages
and tool calls do not create new encounters. Repeated final events cannot reopen
an episode or repeat its victory. These files contain IDs and states, not prompts
or tool output, and are removed with the companion's other state.

| Signal | Visualization |
| --- | --- |
| Working | Stable biome enemy, tier-based attack/counter exchanges |
| Permission/input needed, blocked, waiting | Same enemy; attacks paused; attention marker |
| Tool error | Brief warning/stagger; encounter remains active |
| Explicit successful turn | Enemy dissolves, victory sparkle, completion wisp |
| Failed/cancelled/unknown ending | Neutral cleanup; no victory or wisp |
| Companion relay | Existing letter flight plus a brief signal effect |

Claude's normal `Stop`, Codex's `agent-turn-complete`/native `task_complete`, and
OpenCode's final `finish: stop` are explicit turn completions. This means the
**response finished normally**, not that every claim or tool result was correct.
Claude API errors use `StopFailure`; tool errors use `PostToolUseFailure`, which
cannot end an encounter. See the [Claude hook reference](https://code.claude.com/docs/en/hooks).
Codex abort events and OpenCode abort/error events remain distinct. OpenCode
length limits, content filters, generic `done`, and idle alone do not earn wins.

Existing sessions without episode records get a conservative encounter keyed by
their latest prompt. Unknown endings clean up quietly. New Claude error hooks and
the updated OpenCode plugin load when those harnesses next start; existing prompt
and Stop hooks already use the updated CLI. Reconnecting restores active identity;
historical completions at GUI startup are baseline, not replayed celebrations.

The Beacon still counts current busy companions. Combat uses its existing bounded
energy-flight renderer and never mints progress. Quest sessions leave their wisp
to the existing quest-completion delivery so rewards are not duplicated.

## Rendering

- 420 enemies across all 14 biomes, each with a normal and hit PNG; the 25 existing
  VFX sheets and authored worker motion recipes remain in use.
- All five art tiers are registered explicitly (six enemies per tier per biome).
  A session/episode/biome seed selects an enemy at encounter creation.
  Its ID stays fixed across redraws and island growth. Art tiers do not imply game difficulty.
  Enemies always spawn nearby, on the inward side of their companion, without
  terrain, pathfinding, character, label or clearing-boundary restrictions.
- All enemies use the same 0.5 world-unit/native-pixel scale. Large creatures are
  not shrunk separately to squeeze into small islands. Forest has its own roster.
- All tier 1–3 enemies use the recoil profile (252 creatures): recoil/hop on
  impact, then a telegraphed rush that the companion dodges diagonally. Tiers 4–5
  use absorb (168 creatures): a restrained hit reaction, then a shove against a
  visible shield that pushes the companion back. Counters are unrelated to tool errors.
- A 12-second loop contains phrases of 3.4, 4.0 and 4.6 seconds. Each starts
  with anticipation, attack, contact and recovery. Only phrases one and three
  counter. The hit PNG appears for 160 ms at each companion impact.
- Sprite translations use smoothstep interpolation. Both actors return to their
  registered ground anchors; there is no accumulated motion or damage. Native
  rendering keeps sprites upright (the reference prototype's whole-image tilts
  are not applied). Enemy relative scale and normal/hit registration remain intact.
- Contact effects use the companion-facing edge of the registered enemy bounds
  at a reachable height, rather than the center of a giant. These are generic
  roster-wide anchors, not individually art-directed anatomy points.
- A visible-time clock starts with an episode-seeded quiet interval. Waiting,
  input requests, errors, reduced motion, distant zoom and offscreen gaps cancel
  exchanges. Resume starts at rest without replaying cancelled contact cues.
- Movement is checked against the companion's fitted clearing and biome terrain
  routes. Smaller admitted exchanges shorten both movement and standoff distance;
  cramped clearings use a stationary casting cue without counters. Giants retain
  their size. Cached clearance is rechecked twice per second and on placement changes.
- Ground anchors, contact shadows, uniform scale and the existing device-pixel
  nearest-neighbour cache. World geometry, UI text and camera controls are unchanged.
- Crowding never hides an enemy; cosmetic overlap or overhang is allowed.
  Dragging suspends the encounter and recomputes its anchor on release.
- Per-island cap of three ordinary effects and one strong effect. An admitted
  shove reserves an ordinary slot for its whole defensive response; optional effects
  cannot consume its shield slot. A shove without capacity is skipped. Offscreen art
  is culled. Sheets decode/crop once, and scaled frames share the world's bounded cache.
- Reduced motion keeps enemies and action/status icons static. Distant zoom omits
  detailed impacts. There is no enemy HP, countdown, or simulated completion percentage.

Pure Rust and TypeScript tests cover lifecycle, replay, geometry and asset contracts.
`scripts/smoke-hearth.py combat-desert combat-crystal combat-small combat-crowded
combat-reduced combat-waiting combat-needs-input combat-success combat-cancelled
combat-failed combat-historical combat-click combat-drag combat-mail` exercises
isolated native windows; no live agent tasks are sent by these checks.

## Enemy roster import

`scripts/import-enemy-rosters.py` imports the 13 replacement handoffs and the Forest
handoff from the asset staging folder. Only runtime PNGs and source manifests are
copied into `app/assets/combat/rosters`; source art and previews stay outside the
app. Every imported PNG is SHA-256 checked against its handoff. Legacy PNGs remain
on disk but are not selected by the new catalogue. The renderer loads chosen
frames on demand through its existing bounded pixel cache.

Native `enemy-roster-<biome>` smoke cases require at least one hit-pose draw, in
addition to the existing combat lifecycle and interaction checks. Pure tests check
all 840 image dimensions, both-pose bounds, tier counts, impact duration, reduced
motion and non-working-state suppression. Right-facing mirroring is not introduced;
the authored oblique view is retained consistently for both poses.

## Choreography validation

`combat::choreography` tests cover every roster tier, both reaction profiles,
mirrored motion, quiet phrases, contact/defense timing, reservation budgets,
interruption/reentry and repeated long-running cycles without drift. Native
`combat-choreography-recoil`, `combat-choreography-absorb` and
`combat-choreography-crowded` cases exercise the renderer; the first two record
frames and require actual counter draws. Existing combat state smoke cases remain
applicable. The timing reference is the November 2026 combat-choreography handoff;
its older rat/colossus images are not imported into the current roster.
