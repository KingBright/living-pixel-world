# Current format: software 0.9.0 / runtime-save 8

The original bounded little-endian codec, checksummed envelopes, paired generations, writer lock and explicit replay budgets remain. No header-only migration is valid.

Version 8 changes:
- Contract appends `ContractTerms` after `authored`. It records cumulative delivered/paid, known lifecycle dates, extension/contact/demand/duration and an explicit legacy marker.
- QuestBook appends LocalLife after `discovered`, including persisted demand rules/observations, local standing, bounded receipts and dated market notes.
- ScenarioState's former required WorkSpec is now Option<WorkSpec>. A life scene need not invent a construction objective.
- Action 0..58 are unchanged; 59..63 append deliver/quantity-accept/extend/ask/observe. Topic 5 appends Promises; earlier Topic tags are unchanged.
- All new authority enters snapshot and checksum through existing Game fields. UI selection, confirmation and text projection do not.

`migrate-v7 OLD_BASE NEW_BASE` converts 0.8. `migrate-v6 OLD_BASE NEW_BASE` converts 0.6/0.7 directly to 8. The complete old field layouts are explicitly decoded in legacy_quests and Game decode_v6/decode_v7. Existing v7 approach/atelier state is retained. Original completed contracts are marked already paid; unknown historical dates remain None, no synthetic social awards are generated, and existing remaining escrow retains ownership. The action segment is cleared after validation, preserving sequence continuity for a new recording segment. Old replays are not migrated.

Converters select the newest valid old generation and create an unused destination while leaving both source slots untouched. Existing destination slots are rejected. Unknown command/status tags and corrupt or mismatched schemas are rejected. This design cannot guarantee old replay simulation equality: new needs and relationship rules deliberately change future simulation behavior.

Migration code and synthetic field-order fixtures were written but not executed in the authoring environment. Compatibility with snapshots emitted by actual old executable versions remains to be tested. Keep backups. Version 5 and older have no converter.

Checksums detect accidental corruption, not malicious tampering. Historical codec notes remain under docs/archive; they are not current format instructions.
