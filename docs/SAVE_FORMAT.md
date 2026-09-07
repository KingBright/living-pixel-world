# 0.7 compatibility note

Package 0.7.0 keeps authoritative runtime/snapshot version 6. No fields were added to Game/Player or the snapshot codec, and Action tags are unchanged relative to 0.6. SessionClock, UI targets, guidance and animation samples are transient. Loading clears these host states, resets speed and pauses. Old 0.6 bytes are intended to remain accepted, but actual cross-version loading has not been executed. Retain backups. Version 5 remains incompatible; this is not a migration tool.

---

# Runtime/save version 6

The existing little-endian bounded codec, 36-byte envelope, checksum, two slot generations and write-lock design are retained. Runtime version is now 6. Version 5 snapshots, envelopes and replays are rejected; no migration tool exists. Keep older files and use a new save base. Never edit a header version to force decoding.

New canonical state: Game.objectives; ObjectiveBook entries/delivery_cursor; Objective key/title/Condition/creation tick/baseline/progress/completed tick/Evidence; Economy.next_delivery and DeliveryReceipt.sequence. Four Condition and four Evidence tags are decoded explicitly and unknown tags are rejected. Game::checksum includes the goal book and Economy state; UI previews/fonts are excluded. Command Action tags are unchanged from 0.5.

Goal completion is not reconstructed from bounded receipt display rings. Work and channel evidence use retained domain identities; delivery observations persist accumulated progress and a last contributing sequence/caravan. Validation rejects inconsistent completion/progress, mismatched evidence kind, invalid references, out-of-bounds goals/cursors and unsupported snapshots. Checksums detect corruption and are not authentication against deliberate malicious edits.

This document describes the implemented format and pending tests, not proof of successful real save/load. No version 6 save was produced in the authoring environment.
