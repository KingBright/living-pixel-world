# Living Pixel World contributor instructions

## Browser delivery

The browser adapter is `apps/world_web` (0.9.1-web, same runtime/save version 8). Reuse the existing Rust Game, renderer, menus, validation and audio; JavaScript is limited to browser platform glue, never a second simulation. Build with `bash tools/build-web.sh` using Rust 1.99.1 and matching wasm-bindgen 0.2.130. Native and browser builds use the same pinned Rust version. Python browser tests and NAS publishing scripts are deployment/test infrastructure, not shipped game logic.

Authorized NAS destination: `https://games.hackerlife.fun:8443/living-pixel-world/`, filesystem `/volume1/web/games/living-pixel-world`. Preserve every other game/domain and the existing games backend. Use the scoped publisher only after source-matched desktop/landscape/portrait browser acceptance; verify the public release afterward. Do not change NAS networking or disable SSH/TLS verification. Immutable release resources, owner checks and Caddy backup/validation are mandatory. Read `docs/WEB_DEPLOYMENT.zh-CN.md` and `verification/web_nas_validation.json` before the next web iteration.

Browser data stays in the dedicated IndexedDB database `living-pixel-world-browser-v1`. Preserve two-generation recovery and stale-tab compare-and-swap. Always decode/validate imported files before replacing the live world. Do not promise server-side persistence, multiplayer, offline simulation or universally available fullscreen/orientation locking. Phone automation is touch/viewport emulation, not physical-device acceptance.

## Canonical development checkout

Use Remote Hosts device **Mac-Studio**, project `/Users/jinliang/workspace/living_pixel_world`, local branch `main`. This checkout was restored from the verified complete 0.9 bundle and is the source of truth for subsequent iterations. Read current local changes before editing; do not overwrite them with an older attachment or the incomplete GitHub main. Reuse this conversation's bound workspace. Use native file_upload/file_download for artifacts, never Base64 terminal/GitHub relays. See `docs/MACSTUDIO_BASELINE.zh-CN.md` for local verification and rollback evidence.

The pre-sync `saves/valley.slot0` is save version 3 and must remain untouched. Runtime 0.9 uses save version 8; the existing v6/v7 converters do not migrate v3. The local launcher defaults to `saves/valley-v09`. Always use isolated output/save paths for tests.

Owned simulation, gameplay, client and executable development tools remain Rust. No Python/JS/Lua/GDScript core, no engine migration. Preserve original requirements and catalog records. Read docs/SOURCE_STATUS.zh-CN.md, V09_LOCAL_LIFE.zh-CN.md and ACCEPTANCE_V09.zh-CN.md. Demos are configurations of the real game, not separate executors.

The user requires main-only commits. Do not create feature branches or PRs. After every completed iteration and relevant checks, commit the scoped source changes and push origin/main by default, then read back the resulting remote ref/tree. Reconcile current remote main without force and preserve its history, repository visibility and unrelated local work. Never publish credentials, saves or build caches. If checks, authentication, network or reconciliation blocks the push, report the precise blocker; a local commit/bundle is not a remote update. This standing user instruction supersedes the earlier temporary deferral of GitHub publication.

Game remains sole authority. QuestBook owns the existing contracts plus LocalLife. Production, construction and objectives retain distinct roles. Contract preview and submission use the same plan. Check both inventories, money, escrow, receipt budget and lifecycle before committing. Partial payment is the difference of cumulative integer entitlements; splitting a delivery cannot mint rounding profit. Accepted obligations survive outside deliveries. Cancellation/expiry return only unpaid escrow, not accepted goods or earned pay. Contact identity is not the settlement buyer or owner of escrow.

Demand notices are bounded stock targets, owned inbound cargo and outstanding promises. Never treat a promise as delivered stock. Do not claim local buy-then-deliver increases net supply or that this untested model is economically balanced. Require an explicit design before adding provenance restrictions. Signed prices and deadlines cannot silently change. One extension is offered through the implemented partial-delivery/reliability rule. Unsigned expiration has no reputation penalty.

Narrative cards are read-only typed lifecycle projections, not scripts or reward sources. Knowledge notes record source/time and cannot secretly track remote markets. CLI diagnosis and the older field guide remain privileged views; do not mislabel them as complete fog-of-knowledge filtering. New world start_day initializes calendar state, not simulated historical events.

Software 0.9.0 uses runtime/save 8. Action tags 0..58 remain stable; 59..63 are appended. Decode exact v6/v7 QuestBook, Contract and ScenarioState layouts through explicit converters to an unused destination. Do not rewrite headers, invent historical dates, replay old awards, or claim old replay compatibility. Preserve active v7 approach/atelier state. Synthetic fixtures are not tests against real old executable output.

The agreed workflow is scoped implementation followed by concentrated checks/fixes. The historical artifact authoring environment lacked rustc/cargo; that BLOCKED status is not the current Mac-Studio environment. The earlier Rust 1.85.1 baseline resolved a real Cargo.lock and passed default/audio native builds plus the isolated native window smoke. Current builds use pinned Rust 1.99.1; those earlier results are historical evidence, not validation of the new compiler. Read the local baseline report for exact test results and remaining gates. Reuse tools/validate.rs, native --smoke and CI. Record actual outcomes; keep source-only checks distinct from Rust type/behavior, visual and human acceptance. No font binaries or fabricated native lockfiles.

Do not add speculative crates, universal plugin ABIs, global event buses or custom executable DSLs. Keep object/history budgets explicit and do not delete unclaimed property to hide exhaustion. Add tests for failure atomicity, repeated requests, death/migration, interruption, save/reload and independent scene reuse.

Existing remote branches and older PRs may contain unrelated work. Do not delete or merge them merely to clean up branch names.
