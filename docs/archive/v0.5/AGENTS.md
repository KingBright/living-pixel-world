# Contributor / agent instructions

- All owned executable game, simulation, client and authoring logic is Rust. Do not add Python/JS/Lua gameplay, a web client or a second authoritative simulation.
- Read `docs/REQUIREMENTS.zh-CN.md` and `docs/SOURCE_STATUS.zh-CN.md` and `docs/LIVING_SYSTEMS.zh-CN.md` before changing scope. Original design aspirations are not all implemented. Preserve this distinction.
- Playable authority is `world_runtime::Game`. Commands, replay, native input and CLI must share `Action`. Presentation takes read-only state.
- Root Cargo workspace is std/local-only; the native application is deliberately a separate Cargo workspace. Run both build paths. Do not invent third-party lockfile checksums; resolve and commit a real native lockfile.
- Root entry commands: `cargo fmt --all`; `cargo test --workspace --locked --offline`; `cargo clippy --workspace --all-targets --locked --offline`. Native: `cargo build --manifest-path apps/world_client/Cargo.toml`, then optional `--features audio`.
- Initial candidate was not compiled/tested. Record real results, toolchain/OS and exact command. Never carry forward candidate text as evidence of a passing test.
- Preserve stable ids, deterministic ordering and fixed tick phase order. Wall clock and renderer randomness cannot enter authority. Test batching and reload equivalence when adding a cache.
- Resource transfer must debit its source and credit its destination exactly once. Contract and caravan escrow are owned funds. Craft ingredients are owned by a pending job. Keep checked capacity and no-reward-repeat behavior.
- New authoritative fields require codec/schema/version review, checksum coverage, corruption constraints and a test. Avoid silent incompatible save interpretation.
- No `todo!`, `unimplemented!` or decorative empty modules presented as complete features. Prefer a small real integrated implementation and state remaining product scope honestly.
- Existing RON examples are design artifacts; TSV is the active content format. Do not assume a RON compiler exists.
- Do not push main or change remote repositories without an explicit target and authorization. This artifact has not been pushed anywhere.

- Runtime v4 has new snapshot and action schemas. Never reinterpret v3 bytes as v4 or overwrite older save slots by changing headers.
- New demographic ids include deceased records. Births mint no coins; estates settle once. Nominee slates persist for the term and ballots are one per player per term.
- Survey, item uses, dialogue and policy menus issue Actions. Keep their daily guards and material transfers in the runtime, not only in UI checks.
- AsyncSaver moves serialized bytes to a disk worker; it does not own a live Game. Consume acknowledgements before reporting save success, and flush before load/checkpoint/exit. Never break another writer's lock.

## 0.5 work and scenario rules

- Read `docs/REUSABLE_WORK.zh-CN.md`. Do not add scene-name branches to ongoing simulation. Scene TSV is fresh-world configuration, not executable gameplay.
- Build/RepairRoad already delegate to work. Do not restore an instant-build or free-repair bypass. Shared reservation is `resources::transfer_all`.
- Successful previews are stale immediately; submit revalidates. Resources belong to an inventory owner, job escrow, or an explicit sink. Cancellation leaves a claimable escrow and earned wages are never clawed back.
- NPC jobs use existing needs/navigation and must not also generate workshop productivity or workshop pay. Irrigation moves existing same-region reservoirs; bridge completion cannot set prices or synthesize delivery.
- Runtime version is 5. No version-4 migrator exists. Include new authority in schema, validation, hash and replay. Keep original DESIGN and REQUIREMENTS unchanged.
- This candidate has not been compiled, Rust-tested or launched. Static checks and bundle verification are different evidence. Never mark the GitHub partial upload complete based on this local bundle.
