# Ecosystem art overhaul

The native satellite renderer integrates all fourteen `*_ecosystem_art_overhaul` packages from the v2 handoffs. The remaining-clutter collection indexes the thirteen non-forest packages; it does not supply another set to scatter. Existing terrain-identity profiles, fauna, work accounting, navigation, and spires remain authoritative.

## Imported art

`scripts/import-ecosystem.ts` imports 230 prepared individual props unchanged, including 42 landmark alternatives, 30 explicit growth families (89 stage images), and 28 aligned R8 emission masks. It verifies dimensions, source SHA-256, binary alpha, palette size, occupied bottom rows, and emission registration. Runtime sprites live in `mod/companion/ecosystem`; manifests, placement contracts, migration maps, masks and implementation notes live in `app/assets/ecosystem`.

Run `node --disable-warning=ExperimentalWarning scripts/import-ecosystem.ts [handoffs-directory]` to reproduce the import. Original generation canvases, review compositions, and source ZIPs are not runtime assets.

## Placement and migration

The existing generator still selects legacy candidate identities, habitat memberships, and ground anchors. A separate appearance migration resolves all 280 legacy mappings afterward. The new art uses its own authored anchor at one native art pixel per world unit, without random upscaling or mirroring. It does not change island seeds, contours, terrain support, or worktree homes.

Every proposed replacement checks its supplied support ellipse(s), terrain exclusions, the core, encounter clearings, and root-to-worktree routes. Readability uses actual character bounds and the widest current actor's route clearance. Growth can remain at an earlier safe form; an unsafe static replacement retains the old visual at the same anchor. This is deliberate migration deferral, not a missing asset. Null mappings retire only the decorative appearance, preserving terrain/host semantics.

The existing terrain moss system remains available. Ground props receive footprint-derived contact shadows. Source canvases are never padded, recentered, stretched, or projected as terrain.

## Growth and landmarks

Explicit growth forms mix once at a common world contact, retaining existing extent thresholds, dwell, hysteresis, subordinate ceilings, transition budgets, and reduced-motion behavior. The canvas used internally for mixing is a rendering cache, not a replacement asset or collision rectangle. Unsafe ceilings can contract immediately so unsupported larger forms do not linger.

Each island description persists a versioned independent landmark slot: eligibility, alternative index, and fixed rear/lateral anchor. Eligibility is approximately 35%; at most one landmark can appear. Promotion requires extent 0.85 and a five-second dwell, demotion starts below 0.78, and the fade lasts 600 ms. Support and actor clearance override decoration. Landmarks can overlap decorative crowns naturally, but never bypass worker/readability/route checks. Openings in an arch do not add walk-through navigation. The original seeded island geometry is retained when adding the new saved slot.

## Lighting

The existing primary and secondary source IDs bind to their matching migrated instances. Consolidated decorative copies do not become extra emitters. A growing emitter uses only its nominated mature mask, registered on that form's canvas and weighted by that form's contribution; the mask is not reused on younger silhouettes. Ground pools follow owner visibility and stage contribution. Spire illumination, source budgets, ambient controls, source/receiver clipping, and reduced-motion semantics are preserved.

## Verification

- Import checks: all 230 prepared props and 28 masks.
- Rust: 141 passing tests across the Hub and native app, including source registration, all growth-stage alignment, migration identities/anchors, habitat stability, landmark dwell, support, layout, and existing renderer invariants.
- Native: 42 small/medium/large biome fixtures, then all fourteen medium fixtures after measured-character clearance calibration; additional forest/swamp landmark scenes, six large Gilgamesh actors, night lighting, a grow/shrink cycle, and occupied swamp recession.
- Forty deterministic large-island seeds per biome demonstrate reachable landmarks in all fourteen biomes. Static plan generation in this run averaged approximately 1.7–5.4 ms per biome; this measures uncached planning, not frame time or a before/after performance claim.
- TypeScript typecheck and `git diff --check` pass.

`ecosystem-proof` generates stage-alignment sheets and placement metrics. Native captures and reports for this run are in `/tmp/ecosystem-final`, with the full size matrix in `/tmp/ecosystem-matrix`. Reproduce with `scripts/smoke-hearth.py` using the `ecology-*` and `ecosystem-*` cases. Safety-constrained scenes intentionally retain some old appearances until a replacement fits.
