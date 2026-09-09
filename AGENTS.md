# Living Pixel World contributor instructions

## Canonical development checkout

Use Remote Hosts device **Mac-Studio**, project `/Users/jinliang/workspace/living_pixel_world`, local branch `main`. This checkout was restored from the verified complete 0.9 bundle and is the source of truth for subsequent iterations. Read current local changes before editing; do not overwrite them with an older attachment or the incomplete GitHub main. Reuse this conversation's bound workspace. Use native file_upload/file_download for artifacts, never Base64 terminal/GitHub relays. See `docs/MACSTUDIO_BASELINE.zh-CN.md` for local verification and rollback evidence.

The pre-sync `saves/valley.slot0` is save version 3 and must remain untouched. Runtime 0.9 uses save version 8; the existing v6/v7 converters do not migrate v3. The local launcher defaults to `saves/valley-v09`. Always use isolated output/save paths for tests.

Owned simulation, gameplay, client and executable development tools remain Rust. No Python/JS/Lua/GDScript core, no engine migration. Preserve original requirements and catalog records. Read docs/SOURCE_STATUS.zh-CN.md, V09_LOCAL_LIFE.zh-CN.md and ACCEPTANCE_V09.zh-CN.md. Demos are configurations of the real game, not separate executors.

The user has requested main-only commits. Do not create feature branches or PRs. This turn explicitly defers GitHub publication: do not send code to GitHub or attempt alternate encodings/routes for earlier blocked uploads. A local main commit/bundle is not a remote update. A future authorized publish must first reconcile current remote main, preserve history, and read back the resulting ref/tree without force.

Game remains sole authority. QuestBook owns the existing contracts plus LocalLife. Production, construction and objectives retain distinct roles. Contract preview and submission use the same plan. Check both inventories, money, escrow, receipt budget and lifecycle before committing. Partial payment is the difference of cumulative integer entitlements; splitting a delivery cannot mint rounding profit. Accepted obligations survive outside deliveries. Cancellation/expiry return only unpaid escrow, not accepted goods or earned pay. Contact identity is not the settlement buyer or owner of escrow.

Demand notices are bounded stock targets, owned inbound cargo and outstanding promises. Never treat a promise as delivered stock. Do not claim local buy-then-deliver increases net supply or that this untested model is economically balanced. Require an explicit design before adding provenance restrictions. Signed prices and deadlines cannot silently change. One extension is offered through the implemented partial-delivery/reliability rule. Unsigned expiration has no reputation penalty.

Narrative cards are read-only typed lifecycle projections, not scripts or reward sources. Knowledge notes record source/time and cannot secretly track remote markets. CLI diagnosis and the older field guide remain privileged views; do not mislabel them as complete fog-of-knowledge filtering. New world start_day initializes calendar state, not simulated historical events.

Software 0.9.0 uses runtime/save 8. Action tags 0..58 remain stable; 59..63 are appended. Decode exact v6/v7 QuestBook, Contract and ScenarioState layouts through explicit converters to an unused destination. Do not rewrite headers, invent historical dates, replay old awards, or claim old replay compatibility. Preserve active v7 approach/atelier state. Synthetic fixtures are not tests against real old executable output.

The agreed workflow is scoped implementation followed by concentrated checks/fixes. The historical artifact authoring environment lacked rustc/cargo; that BLOCKED status is not the current Mac-Studio environment. Rust 1.85.1 is available locally; native dependencies have been resolved into a real Cargo.lock, and default/audio native builds plus the isolated native window smoke passed. Read the local baseline report for exact test results and remaining gates. Reuse tools/validate.rs, native --smoke and CI. Record actual outcomes; keep source-only checks distinct from Rust type/behavior, visual and human acceptance. No font binaries or fabricated native lockfiles.

Do not add speculative crates, universal plugin ABIs, global event buses or custom executable DSLs. Keep object/history budgets explicit and do not delete unclaimed property to hide exhaustion. Add tests for failure atomicity, repeated requests, death/migration, interruption, save/reload and independent scene reuse.
