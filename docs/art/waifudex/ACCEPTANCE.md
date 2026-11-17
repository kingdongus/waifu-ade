# Production acceptance

- Cards use real registry count, portraits and directional sprites; unknown statistics differ from known zero.
- Search combines correctly with All/Favorites/Deployed; favorites and random-spawn preference persist without dispatching.
- 100-character browsing remains responsive; only visible hovered/focused sprites and the active walking profile animate.
- Profile preserves character identity, atlas direction, anchor and aspect ratio. Next/Previous respect filtered order and boundaries.
- Long names, missing images/descriptions/history, zero sessions and many sessions remain readable.
- Same Memories symbol and correct memory-owner actorId on cards and profile; no session-ID substitution.
- Project change resets branch and duplicate-session consent. Empty projects/branches cannot submit.
- Exact-destination existing sessions expose Jump to; another session requires explicit choice and supported backend capability.
- Repeated click, retry, stale branch, concurrent session creation and uncertain backend response do not create unintended duplicates.
- Success updates actual current-session counts; failure keeps destination and exposes retry/cancel.
- Dispatch creates a session; it does not move, stop or reset another session. Random spawn is independent.
- Nested profile→dispatch modal focus, Escape/Cancel, keyboard activation and visible focus work.
- Reduced motion, hidden/offscreen windows, 1×/2× density, fractional UI scaling and narrow windows are checked in the real app.

Complete these after integration. This handover validates assets and a disposable reference UI, not the application's service or database behavior.
