# Kill tracking and historical migration

## Ownership and event contract
Record a kill once when authoritative combat resolves one enemy instance from alive to defeated. Rendering a hit, opening this menu, restarting a client, replaying an animation or delivering a duplicate notification must never create another kill.

KillEvent fields: eventId (unique stable defeat ID), enemyInstanceId (stable spawn/life identity), creatureId (application catalog FK), actorId (nullable persistent actor FK), occurredAt (UTC ISO instant), recordedAt (server UTC), schemaVersion=1. Include the profile/save ID in the scope of all uniqueness constraints. If IDs are only unique per run, include runId. A respawn gets a new enemyInstanceId. Derive eventId from combat, never generate a fresh ID on retry.

Credit rule proposed for v1: one credited actor, the actor credited by authoritative combat with the final defeat. No client inference based on nearest actor; assists do not receive kills. Environmental/unknown credit is null. If combat has no attribution yet, implement it at the defeat boundary, not in this menu. Product can change the credit rule, but never double-count one defeated creature in the lifetime total.

## Transaction
Within one database transaction: validate catalog and actor, insert event with unique (profileId,eventId) AND unique (profileId,enemyInstanceId); if duplicate with identical payload return existing result without changing totals. Conflicting reuse is an integrity error, not a successful retry. Increment creature lifetime aggregate and credited actor aggregate only for a newly inserted event. Store earliest event by (occurredAt,eventId), never by arrival order. Create discovery record only if previous lifetime total was zero. Commit event+counts+discovery atomically. Emit UI update after commit; use an outbox if updates cross processes. Use database locking/upsert semantics, not the preview's in-memory check.

Concurrent actors/processes must share the same ledger or authoritative sync conflict resolution. A second ID for the same defeated enemy instance is also a duplicate. Clock skew: authoritative event time wins; validate unreasonable timestamps upstream. Ordering ties use eventId for determinism. Local client clocks are insufficient for first-ever dates.

## Existing totals
At migration, snapshot each saved creature count as immutable legacyKillCount. Its first-ever date and actor are unknown unless historical evidence exists. Lifetime = legacyKillCount + count(new unique ledger events). Per-actor counts come only from attributable events (plus explicitly verifiable historical imports). Unattributed = legacyKillCount + count(events with actorId null). Thus sum(actor counts) + unattributed = lifetime.

Mark already discovered legacy entries seen to avoid flooding users with 420 New badges. New tracked events for a legacy entry NEVER populate first-ever fields. You may separately expose First recorded defeat later, but it must be named differently. The current design displays Not recorded. Do not erase existing counts or retrospectively assign them to the currently active actor.

Migration must run once with a durable version marker and transactional snapshot. Establish a cutover boundary so old counter writes stop before new ledger writes begin. Re-running migration must not import the new totals back into legacy. Coordinate multi-client upgrades before allowing writes. Back up saves. Imported old saves need their own migration/version policy; do not union counters by addition blindly.

## Persistence sketch (adapt to app database)
- bestiary_legacy(profile_id, creature_id, count >= 0), unique profile+creature.
- defeat_event(profile_id, event_id, enemy_instance_id, creature_id, actor_id nullable, occurred_at, recorded_at), two unique keys above.
- creature_progress(profile_id, creature_id, lifetime_total, first_event_id nullable, first_ever_known bool, discovery_at nullable, viewed_at nullable), unique profile+creature.
- actor_creature_kills(profile_id, actor_id, creature_id, count), unique all three.

The ledger and legacy snapshot are the rebuildable sources of truth; aggregates are caches. Enforce creature validity and nonnegative counts. Use actor tombstones or nullable references rather than cascading event deletion when an actor is removed. Corrections should be auditable; recompute aggregates if an event is invalidated. No administrative deletion UI is proposed here.

## Read response
GET equivalent returns revision, loading/error independently from data, all creature summaries (total, discovered, firstEver {at,actorId}|null, firstTracked optional, unattributed, slayers, new flag), and current actor display records. Send a consistent snapshot; never display counts from multiple revisions together. Persist viewed/read state per profile with monotonic timestamps. Viewing an undiscovered silhouette does not mark a future discovery read.

## Preview model limits
previews/model.js demonstrates legacy arithmetic, event-ID deduplication, deterministic earliest event, hidden-name filtering and null attribution. It omits profiles, enemy-instance uniqueness, durable storage, network retries and transactions. Those are mandatory production responsibilities described above. Demo timestamps and actors are fabricated. Do not import preview progress.

## Executable storage reference
reference_tracking/schema.sql and store.py provide a small SQLite implementation of the ledger, transactional one-time migration, concurrent deduplication, enemy-instance uniqueness and consistent read snapshots. tools/test_tracking.py exercises it against a temporary database, including simultaneous duplicate writers. This reference calculates summaries from the ledger instead of maintaining cached aggregates; production can add transactionally updated caches if measurements require them. It does not implement the app transport, save-sync protocol, UI read-state updates or authentication. Actor IDs/catalog IDs must be populated by the app. Keep actor tombstones.
