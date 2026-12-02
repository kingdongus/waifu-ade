# Enemy rosters

The 14 biome rosters hold 420 enemies, five tiers of six per biome, with 840 normal/hit
PNGs. `app/assets/combat/roster_revision_2_map.json` maps them to tiers and encounter
slots; `app/assets/bestiary/entry_ids.json` numbers them for the Bestiary.

## Save migration

Progress schema 3 backs up the SQLite database before migrating all four identity
stores: enemy kills, legacy kills, defeat events and seen markers. Migration is
transactional, runs once and uses temporary identities to avoid reused-ID
collisions. It preserves event/instance receipts, counts, dates, actors and reset
watermarks. Integrity triggers are restored in the same transaction. The backup
is `metaprogression-roster-v1-backup.sqlite3` in the app home. Older schema-two
clients reject the upgraded schema rather than treating new IDs as old slots.

## Rendering

World art retains one shared scale of 0.5 across tiers and biomes, including
Cyberpunk humans. Both states use authored crop anchors and stable union bounds;
floating anchors are not clamped or offset a second time. Existing selection,
combat choreography, rewards, collision rules and reduced-motion behavior remain
unchanged. Normal/hit are presentation poses, not a new damage or death system.

Seven Volcano creatures receive a modest engine-owned magma contact surface;
Desert's Dune Devourer and The Below receive a sand opening. These are lit,
non-emissive ground decorations beneath the creature, not gameplay terrain or
colliders. No independent minions are spawned from composite illustrations.

The Bestiary uses the same catalogue and pose registrations. Its exhibition
framing fits both poses together; world creatures retain their relative scale.

## Verification

The migration regression covers all 420 slots, including reused IDs, attributed
and legacy kills, seen markers, repeated opens, backup and reset. The combat
asset contract checks all 840 dimensions, binary alpha, transparent RGB, tight
crops and union bounds. Native smoke cases cover the 14 biomes and deterministic
tier-five fixtures for Volcano, Desert, Abyssal Seafloor, Dreamscape and Cyberpunk.
