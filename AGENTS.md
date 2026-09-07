# Contributor and agent rules

All owned game/client/authoring runtime remains Rust. Do not introduce a Python, JavaScript, Lua or GDScript gameplay runtime. Read docs/REQUIREMENTS.zh-CN.md, docs/SOURCE_STATUS.zh-CN.md, docs/INTERACTION_OUTCOMES.zh-CN.md and docs/REUSABLE_WORK.zh-CN.md.

The current runtime gate is BLOCKED, not passed. No rustc/cargo was present during authoring. Run actual build, tests, formatting, lint and native smoke before expanding large domain scope. Record commands, compiler/OS, stdout/stderr and exit codes. Test declarations and static JSON reports are not pass evidence.

Game is the only authority. UI/CLI preview uses interaction_preview; authoritative submission replans. Do not authorize with observed tick/sequence or reuse a stale preview's inventory/price. Preserve Action tags and deterministic scheduling.

Objectives observe typed domain outcomes. They do not spawn goods, water or payments, or change prices to complete stories. Consume newly committed arrival facts before display history can evict them. Preserve sequence deduplication, cumulative irrigation baselines and completed evidence in saves. Raw receipt ring scans cannot reconstruct long-lived progress.

Root workspace is std/local-only; native window/audio/font dependencies are isolated in apps/world_client. Do not invent native lockfile entries. Only use local-system fonts supplied by the host; do not commit or redistribute font binaries. English is the fallback; critical Chinese hints are not full localization.

Snapshot/replay runtime version 6 is incompatible with version 5. No migrator exists. Use new save paths. Canonical fields require codec/hash/validation updates and tests. Distinguish money/material escrow from rewards, and preserve failure/cancel semantics.

Do not refactor the whole project into empty crates, add a global event bus or a general scripting DSL for this slice. Keep mature-game requirements intact while testing reuse in multiple data configurations.

No GitHub write occurred for this version. Do not label a local commit/bundle as a remote push. Use only an explicitly authorized target, and never merge an incomplete import as a complete game.
