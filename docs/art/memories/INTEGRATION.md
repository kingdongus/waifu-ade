# Native integration

The revision-4 handover is implemented in the standalone Rust client. The world
sprite, masks, hit region and two-emitter sampler share one transform. The visible
brain spans 5.5% of the foundation; the roots attach below the left arcade. A
retained child view caches the artwork and masks without rebuilding terrain.
The crown sits behind the broad west slab, left of the stone tooth and the
adjacent lower ledge. The complete sprite clears that second ledge. A foundation-space foreground
mask reveals the existing stone pixels over both the brain and its light masks;
the same occlusion excludes hidden crown pixels from the pointer target. The
raised crown visibly overlaps the slab silhouette, with a cached contact shadow
and subdued light masks immediately beneath its lip. Following visual
review, drops and motes are larger and brighter than the supplied sampler so
they attract attention at normal map zoom; the two-emitter timing is unchanged.
Active visual time stops offscreen or when the Hub is hidden. Reduced motion uses
steady light, no droplets, and immediate hover/focus feedback.

Memories uses the existing stone window and panel materials, with the delivered
shared brain icon. General entry points retain the selected actor; card/chat
entry points pass a stable actor ID. Independent roster and global searches,
owner-labelled results, actor-local navigation snapshots, per-list scroll
handles, async generation guards, and explicit loading/error/empty states keep
reading context intact. Narrow windows use roster/list/detail navigation and a
compact owner header. The existing reviewed editing, approval and Key Item draft
actions remain available; reading and decorative effects never write memories.

Validation uses isolated synthetic data through `scripts/smoke-hearth.py`:
Rootmind click, Enter, Space, hover, fractional zoom, reduced motion and offscreen
culling; browser list/detail/Back/Next, cross-owner search, missing metadata,
empty and corrupt storage, edit/save, approval, rejection, promotion, and narrow
windows. Native screenshots were inspected at 2× display density. The roster
contains 93 actors. No claim of a separate 1× physical-display review is made.

Runtime artwork is byte-identical to the supplied revision-4 package. The
repository-relative `checksums.sha256` verifies imported files. The Node check
suite passes all 353 tests and its generated-asset checks. Rust memory metadata,
stale-edit protection, Rootmind geometry and deterministic motion tests pass.
The initial ecology coverage failure was reproduced from committed `72fbd587`
sources: its species comparison stripped the `ecosystem:` appearance namespace
but not `readability:`. The follow-up corrects that comparison while preserving
all coverage, stable-root, and supported-placement assertions. The previously
failing twenty-seed/all-biome test now passes. The full Rust library suite passes
225 tests, with three pre-existing ignored tests and no filtered tests. All 126 native application unit
tests and twenty-five distinct native smoke cases passed during feature
validation. Existing Clippy warnings outside the feature remain.
