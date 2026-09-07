# Snapshot and replay format, version 3

A snapshot stores the complete authoritative `Game` in field order, including content definitions and fingerprint, settings, all macro reservoirs, resident terrain, dormant water, persistent terrain edits, weather, cohorts and fine animals, inventory owners, people/relationships/memories, contracts, structures, player/equipment, events, budgets and the current action segment. Reopening does not simulate from seed to current time.

Binary numbers are little-endian. Indices serialize as u64, never host-sized bytes. Strings are length-prefixed UTF-8; enums use explicit numeric tags; maps use sorted key order. Duplicate keys, bad enum tags, trailing input and truncated input are rejected by the reader. The trait implementation alongside each type is the format schema. Derived chunk revision counters are intentionally not serialized because they are not authority.

Both snapshot and replay envelopes use a 36-byte header: 8-byte magic, u32 version, u64 generation, u64 payload length, u64 payload checksum. Magic is `LPWSAVE` plus a NUL byte for snapshots and `LPWRPLY` plus a NUL for recordings. The checksum detects accidental corruption, not malicious modification. This is neither encryption nor authentication.

A save base names two files, `.slot0` and `.slot1`. Writes choose a missing, invalid or older generation. A new temporary file is written and synced before replacing that slot. The other slot remains intact. Unix parent directories are synced. Readers validate candidates and choose the highest valid generation, reporting fallback when another existing candidate was invalid. Keep both files together. Concurrent writers are not supported; there is no file-lock protocol. Power-loss guarantees vary with the host filesystem and need testing.

A recording contains its complete starting snapshot, accepted actions with tick and sequence, ending tick and expected state checksum. Replay rejects reversed time, wrong action sequence, command rejection, exceeded budgets and a final mismatch. State checksums exclude only action journal bookkeeping so compaction alone is not a world mutation. Replay file byte equality is expected only for equal recording boundaries and commands.

File size limit is 256 MiB. Generic collections cap at 1,048,576 entries, with tighter subsystem limits. The embedded replay snapshot uses a dedicated byte-blob reader so it is not accidentally constrained to a one-MiB Vec limit. A workload estimate bounds replay requests, but should not be treated as a proven CPU or memory sandbox.

Version 3 does not load M1a version 2 logs. No migrator is implemented; changing binary field order or simulation semantics requires a format/version policy before stable release. This source candidate must first be compiled, corruption-tested and cross-platform compared. No format compatibility or crash-recovery test was executed in the authoring environment.

## Runtime 4 changes

Both saved-file envelopes and embedded raw snapshot payloads carry version 4. The payload starts with the 8-byte magic `LPWSTAT\0`, followed by the little-endian u32 runtime version and the canonical Game fields. The old version 3 payload started directly with Game fields and cannot be interpreted as version 4. There is no migration implementation.

New authoritative fields include typed geological reserves and extraction counters, NPC demographic and contact records, the council's stable nominee slate and policy state, surveyed regions, light expiry, returned carried water, and sowing mass. They are included in serialization and authoritative checksums. Command tags append 28 through 40; previous tags retain their numeric values within this new schema.

A save-base `.lock` file provides a create-new exclusive writer lease for double-slot generation selection and publication. The owning handle is closed before unlinking the lock. Failure to acquire a lock does not remove another writer's lock. Stale locks are not automatically removed. File-header evidence of a different runtime prevents a new write from erasing that save; use a different base path.

`AsyncSaver` captures a validated byte payload on the caller thread, queues at most one unacknowledged request, and performs old-generation validation and filesystem publication on its worker. Success is acknowledged with the captured simulation tick and committed generation. `flush` propagates failures before load/checkpoint/normal shutdown. Host time and filesystem timing do not enter authoritative game state or replay.

This does not make snapshot serialization incremental, region loading asynchronous, or saves distributed/concurrent-editable. Normal storage failure, host filesystem semantics, durability and recovery still require real cross-platform testing.
