# Snapshot and replay format: runtime 5

This document describes source-level format contracts. No compilation, persistence test, crash simulation or cross-platform comparison was executed during the 0.5 authoring session.

## Envelopes and canonical payload

A full snapshot contains the complete authoritative Game, not a request to replay from the world seed. Raw payloads start with `LPWSTAT\0` (8 bytes), followed by little-endian u32 runtime version 5 and Game field order. Game's `Binary` implementation is the schema; reordering fields requires an explicit version decision.

Snapshot and recording envelopes use a 36-byte header: 8-byte magic, u32 runtime version, u64 generation, u64 payload length, u64 checksum. Snapshot magic is `LPWSAVE\0`, replay magic is `LPWRPLY\0`. Hashes detect accidental corruption; they are not signatures or authentication. Strings are length-prefixed UTF-8, map keys canonical, host indices encoded as u64. Unknown enum tags, duplicates, trailing and truncated bytes are rejected by the reader.

## Added in runtime 5

Game now includes WorkBoard, Waterworks and optional ScenarioState before the previous Game fields. Jobs persist stable identity, target, exact material terms and escrow, labor progress, worker identity, wage balances, lifecycle, completion result and blocked status. Bounded work receipts and actual delivery receipts are saved. Irrigation includes its originating completed job, enable flag, cumulative transfer and last transfer. Scenario state retains source TSV, briefing and resolved objective, but does not execute the initializer on load.

All new authoritative fields participate in `Game::checksum`. The accepted Action journal and its sequence bookkeeping remain excluded from the state hash so recording compaction does not change the world. Action tags append 41 through 48; old tags retain their numbers but Build and RepairRoad now start work, so old recordings must not be interpreted under new semantics.

Runtime 5 **does not load runtime 4 or 3 snapshots or recordings**. No migrator exists. The native `--new` option additionally rejects any existing save-slot path; use a new path. Version checks in filesystem save publication refuse to replace recognizable incompatible slots.

## Persistence and replay

A save base has `.slot0` and `.slot1` plus a create-new exclusive `.lock` during writing. Publish into the missing, invalid or older slot; keep the other generation. Files and (on Unix) parent directories are synced. The writer closes its owned lock handle before removing the lock. A failure to obtain the lease does not remove someone else's lock. Stale locks need deliberate recovery; there is no multi-writer distributed merge.

AsyncSaver captures validated bytes on the simulation thread, retains at most one unacknowledged request and performs filesystem work on its worker. The UI reports success only after the captured tick and committed generation are returned. Serialization is still synchronous; this is not incremental snapshots or asynchronous world streaming. Durability depends on filesystem semantics and remains untested here.

Replay stores a complete starting payload, accepted commands with tick and sequence, final tick and expected state hash. It runs ordinary Game commands/ticks. Both scene source and partially completed work may be present in that starting state. Wrong sequences, rejected commands, exhausted budgets and final mismatches are errors.

The save size cap remains 256 MiB; generic collections have a 1,048,576 entry bound plus domain-specific budgets. Work keeps 4096 records and 64 open orders; receipts are bounded; canceled unclaimed escrow is never silently dropped to satisfy a history budget. Memory/performance limits are defensive limits, not validated production capacity.

Historical format text is retained under `docs/archive/v0.4/SAVE_FORMAT.md`.
