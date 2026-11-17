# Hearth Memories — revision 4

Integration of the supplied `hearth_memories/rootmind` handover (revision 4).
The world sprite is a small dusty-mauve brain and thin sage roots, with no stone
cap. The existing Hearth cliff supplies the stone. Runtime exports are in
`app/assets/hearth/rootmind`; shared navigation icons are in
`app/assets/ui/memories/assets/icons`.

Read [Rootmind integration](docs-DEVELOPER_HANDOVER.md),
[browser requirements](menu-IMPLEMENTATION.md), and
[shared icon rules](docs-MEMORY_ICON.md). The upstream documents retain their
original package-relative references; their implementation counterparts live in
the directories above. Interactive concept previews and handoff archives are
not runtime assets and are not included here.

`effects-reference.js` is the delivered deterministic sampler. The Rust port is
`app/crates/companion-hub/src/hearth/rootmind.rs`. Art, masks, hit testing and
particles share its revision-4 transform. Visible brain width is 5.5% of the
foundation width; the full transparent canvas is not the draw-size reference.

`provenance.json` and `revision4_prompt.txt` record the supplied AI-generated art.
`checksums.sha256` covers the imported runtime assets, relative to the repository
root. No personal memories or real session data are included.
