# 0.8 validation ledger

The authored feature implementation and its verification status are separate. This is not a passing game build.

Actual execution attempts are in verification/execution_attempts_v0_8.json. rustc and cargo were not found, so root/native build, debug/release tests, formatter and linter did not start. The official toolchain metadata request failed at DNS resolution. No native window, screenshots, release binary, cross-platform result or measured play session was produced.

File-only checks in verification/source_checks_v0_8.json cover lexical delimiter balance, TOML/YAML, local dependencies, module/include paths, serialization field sets, Action tags and old-schema decoder order. A highlighting lexer is not a Rust parser/typechecker. These checks do not execute macros, allocations, borrow checking, jobs, physics or migration. 260 test declarations, including 43 new declarations, are still zero executed tests.

New regression specifications cover read-only and stale offers, rent transfer, exclusive claims/tools, actual pickup, partial cancellation and two-location return, worn tools, worker wages, full stores, death caches, snapshot/replay, new action tags, UI routes and explicit version-6 conversion. Synthetic old-schema tests do not establish compatibility with files emitted by the old compiled runtime; add actual old-runtime fixtures during acceptance.

Reuse tools/validate.rs, native --smoke and docs/ACCEPTANCE_V08.zh-CN.md. Native smoke adds approach/atelier menu calls with an actual window when run, but reports physical_keyboard_tested:false, visual_quality_approved:false and production_lifecycle_native_tested:false. No synthetic host call is claimed to be human input.

No new registry dependencies were added. Root Cargo.lock is local-only and updated to 0.8.0. The independent native dependency lockfile is still missing; generate and review it on a real toolchain before reproducible --locked native builds. No fabricated lockfile checksums or font redistribution.

Artifact integrity is checked separately: complete source manifest, archive CRC, exact Git tree, bundle verification and restored-file equality. Successful artifact recovery is not successful game compilation. External delivery JSON records those operations without pretending that a local commit was pushed.
