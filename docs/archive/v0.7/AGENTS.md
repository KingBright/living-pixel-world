# Contributor / agent instructions

All owned game, native client, simulation and executable project tools remain Rust. Do not add a Python/JS/Lua/GDScript gameplay runtime or migrate engines for this slice. Read REQUIREMENTS.zh-CN.md, SOURCE_STATUS.zh-CN.md and V07_PLAYABLE_LOOP.zh-CN.md under docs.

The user selected feature implementation first, then consolidated testing/fixes. The 0.7 features were implemented, but no compiler/test/native execution occurred in the authoring environment. Missing tools are BLOCKED, never passing. Run the existing tools/validate.rs pipeline, preserve actual logs and fix failures against a named commit. No substitute validator or test-count-as-evidence.

Game is sole authority. targets/activity/field_guide are read-only; SessionClock/BoundedWait are host controls which advance the existing Game, never a second simulation. UI selection and marker hints cannot grant permissions. Stable target loss must be explicit. Do not fall back to the nearest different actor/market/tile.

Interaction previews revalidate at commit. Resource transactions, work escrow, wages, cancellation/refund and objective observations retain their existing rules. Objective completion never generates extra material, rain or reward. Receipts may be bounded; saved objective progress cannot depend on their continued display retention.

The actor animator is disposable presentation state. Gait uses observed displacement, not work intent or render FPS. Animation must never decide labor, production, payment or hit resolution. UI overlays must consume pointer hits rather than firing a world action behind them.

0.7 package version retains runtime/save version 6. Canonical schema and Action encoding were intentionally not changed. Cross-version 0.6 save loading is still untested. Host selection/waits reset on load; menus pause by default, with explicit opt-out. No offline catch-up.

Root workspace is local/std-only. Native app is a separate workspace with external window/font/audio dependencies and still lacks a resolved lockfile. Resolve/review real dependencies; never invent checksums. Formatting should be a reviewed source change; CI only checks and must not rewrite the tested checkout.

No font binaries may be added, copied to deliverables or redistributed. Native fonts are read locally; critical Chinese hints are not full localization. Keep original design/requirements/catalog intact.

Do not expand this into empty crates, a universal event bus or scripting DSL. This is an integrated game iteration, not a replacement for original full-world scope. No GitHub writes occurred here; local commit/bundle does not imply push. Never merge the earlier partial import as a complete release.
