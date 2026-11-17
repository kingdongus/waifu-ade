# Hall of Legends

The Rust Hall uses the existing completed-quest accounting. Its building and
bottom-toolbar entry open the same window.

- All-time rankings: completed quest count, then higher average payoff, lower
  average effort, then the existing stable character-name ordering.
- Project filtering recomputes the same ranking from the observer's source
  sums/counts. It never averages project averages together.
- Payoff and effort are estimates on a 1–5 scale, not measured time or a new
  score. Unknown estimates display `—` and do not enter the averages.
- Dismissed completed quests retain their credit. Details distinguish retained
  totals from the quest cards that are still available to open.
- Direct agent episodes/combat, elapsed time and current activity add no points.
  There is no date-range control because the aggregates have no time buckets.

Wide windows show the top three in a 2–1–3 podium and a scrolling detail pane.
The accessibility/tab order remains 1–2–3. Narrow windows use a single honour
roll with a full-width detail view; Escape returns to the list before closing
the Hall. Search preserves authoritative rank numbers. The list reveals 30
entries at a time, and contributions have their own progressive disclosure.

Selecting a character does not move the camera. Live sessions expose explicit
Locate and Chat actions; quest links reuse the journal's existing detail window.
Selection, search, project filter and scroll positions survive ordinary live
updates and closing/reopening the Hall. Details expose selectable names/values.

Artwork comes from `docs/art/hall-of-legends`. Only 38 new runtime PNGs were
imported; P0 assets are shared. Nine-slice masters and ornaments use the same
bounded, device-resolution cache as the journal, with nearest-neighbour art and
native text. The Hall is a retained view, independent of world animation.

Validation covers 0/1/2/3/10/101 records, unknown estimates, ties, weighted source
aggregates, live reranking, search/project filters, narrow layouts, scrolling,
keyboard activation/back/close, and contribution/session navigation. Native
fixtures live in `scripts/smoke-hearth.py`; they do not touch live agent tasks.
