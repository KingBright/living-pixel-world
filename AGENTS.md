# Contributor and agent instructions

All owned runtime, game, client and executable development tools use Rust. No Python/JS/Lua/GDScript gameplay, no engine migration. Read docs/REQUIREMENTS.zh-CN.md, SOURCE_STATUS.zh-CN.md, V08_AUTONOMY_PRODUCTION.zh-CN.md and ACCEPTANCE_V08.zh-CN.md. Do not turn the full game into a disposable demo.

Game remains the sole authoritative state. Approach and atelier state are canonical, not UI caches. UI only queries and submits Action. Animation cannot grant work, goods, damage or money. Player and assigned production NPCs share locomotion and the same production stages. Legacy ordinary-town economics remains a coarse model; do not claim all society production has become physical.

A reservation is a claim, not a second copy of inventory. Pickup commits the inventory transfer only on arrival. Slot and tool reservations remain exclusive while paused. Complete recipe batches consume material and wear the actual installed tool. Cancellation returns remaining inputs to the source and products to the output, through separate physical trips. No resurrection of consumed batches, duplicate wages or tool durability reset. Carrier death preserves tenant cargo at its last physical location and unused pay remains escrow until explicit claim.

Authoring release 0.8.0 uses runtime/save version 7. Decode complete v6 fields through the explicit migrate-v6 path to an unused destination; never patch old headers. Do not overwrite source files. A migration begins a new recording segment, not v6 replay compatibility. Version-5 migration is not supplied.

The user prefers implementing a scoped feature set followed by concentrated testing/fixes. Current authoring environment has no rustc/cargo; missing execution is BLOCKED, not passed. Reuse tools/validate.rs and native --smoke. Run actual debug/release tests, preserve logs and commit identity, then desktop/keyboard/visual acceptance. Private lexical checks do not prove Rust syntax, types or behavior.

Root workspace is local/std-only with a local lockfile. Native host is separate with existing minifb/fontdue/optional rodio dependencies; no new external dependency for v0.8. Native lockfile has not been resolved. Never invent checksums. Format as a reviewed source change, then use non-mutating CI --check.

No font binaries may be copied to the source tree, bundles or deliverables. Preserve original requirements, design and catalog byte-for-byte. Follow bounded search, order, slot, cargo and history limits; unclaimed cargo cannot be removed to free history. Do not add empty crates, unrestricted scripts, a universal event bus or speculative plugin ABI.

This is a local-source iteration. Do not update remote repositories without explicit target/authorization. A local commit and Git bundle are not a push. The old partial GitHub import remains incomplete and must not be merged as the full current project.
