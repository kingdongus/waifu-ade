# Validation record — 2026-11-15

Checked all 420 catalog entries, 840 PNG states, paired anchors, all 14×3 stage dimensions, JavaScript syntax, local HTML links and archive hashes. Computed placement bounds for every sprite in both states; none extend outside the stage. Ground anchors intentionally outside airborne sprites are preserved.

Inspected the 14-biome normal/hit registration sheet at card scale, including tier-five creatures, plus the generated empty stage atlas. Stages are subdued and the creature silhouette remains readable. Stage dimensions/crops are supplied in catalog.json. The 768px stage exports are upscaled source, not added image detail.

Pure model tests cover legacy arithmetic, duplicate/conflicting IDs, out-of-order first date, null attribution, discovery-safe search and seen state. SQLite reference tests cover concurrent duplicate retries, duplicate enemy instances, transactional migration, rollback on foreign-key failure, actor tombstones and historical unknown values.

The browser rejected opening the local file preview under its URL policy. No browser interaction pass or responsive screenshot is claimed. The delivered HTML is self-contained; developers should run the interaction/accessibility checklist before release. The static registration proof is a compositing check, not a browser screenshot. No live app integration, production database migration or performance measurement has been performed.
