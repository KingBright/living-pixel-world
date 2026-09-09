# 0.9 validation ledger

This is a complete-source candidate, not an executed game validation report. Baseline: 2812ae87e1c01fe4aed64dab936e0b09a784b43f. Local branch: main. No GitHub operations were performed.

Actual commands are recorded in verification/execution_attempts_v0_9.json. rustc/cargo could not be started because the executables are absent; root/native builds, debug/release tests, formatter and linter are BLOCKED. Official toolchain metadata access failed DNS. No native window, screenshot, actual natural trial, user playtest, performance or cross-platform result exists.

314 Rust test declarations (54 newly added), 0 executed. New cases cover fixed cumulative settlement, zero/over/duplicate delivery, stale preview, two-ended capacity/escrow failure, reduced commitment, partial cancellation, deadlines and extension gating, outside supply vs accepted obligations, absent contacts, dated knowledge, trusted cooperation, scene reuse, v6/v7 exact layouts, original-file preservation and UI routing. Synthetic old-layout fields are not old-executable fixtures.

verification/source_checks_v0_9.json records actual file-only checks: lexed delimiter balance, TOML/YAML, local module/assets/dependency references, 72 macro field inventories, 64 Action tags/dispatch including unchanged 0..58, legacy schema ordering, protected design/catalog bytes, demand/story row shapes, no font binaries and git diff --check. Rust macro tokens marked by Pygments as preprocessor comments are kept in delimiter checks; these are not actual source comments. Game intentionally retains the old explicit serialization order rather than struct declaration order. A highlighter is not a Rust parser/typechecker.

The existing tools/validate.rs, CI and native --smoke were extended instead of creating a second pipeline. New natural input scripts stop on real wait failures. The native addition only checks the F3 read-only board; contract_settlement_native_tested remains false. Physical keyboard/mouse, real story pacing and visual quality require human acceptance. Preserve observed failures; do not add inventory or skip weather to make a scenario pass.

Root Cargo.lock contains only local dependencies. The native workspace still lacks a resolved third-party lockfile. No new external dependency was introduced; no fake checksums or bundled fonts.

Packaging integrity is separate evidence: manifest SHA256, ZIP CRC and per-file checks, Git tree, local main commit, verified bundle and restored-file equality. External delivery JSON records those operations. A verified bundle is not verified gameplay.
