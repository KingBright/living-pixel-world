# Validation status · 0.3 source candidate

## Not executed

The authoring environment has no `rustc`, `cargo`, `rustfmt` or `rustup`. Consequently there is no Rust build, unit-test, integration-test, native-window, audio, performance, soak, platform-parity or crash-injection result for this candidate. A written test is not a passed test. No GitHub workflow has been triggered and no repository was changed.

There are 66 `#[test]` declarations across retained and new Rust sources. The new suite covers same-seed identities, tick-batch invariance, snapshot/future evolution, truncated payloads, real-command replay, log compaction, generation fallback, transaction stock/coins, rejected commands, craft cancellation/completion, escrow, equipment wear, water injection, cohort wounds, protocol parsing, command codec and read-only panels. Existing M1a hydraulic tests are preserved.

## Checks actually performed in this authoring session

`verification/source_checks_v0_3.json` is generated from the delivered files. It records the actual Cargo/TOML references, data counts, duplicate/reference checks, recipe input/output mass checks, approximate lexical delimiter checks and placeholder-macro search. It does **not** claim successful Rust parsing, type checking, borrowing, execution or correctness. Syntax checks performed without rustc are explicitly lexical only.

Content reachability in that report is a graph calculation based on named extraction/body/plant/product sources. It is not a simulation that established ecological supply or population stability. In particular a material being reachable in the graph does not establish a playable path, a suitable biome or sustainable prices.

Historical M1a file/reference checks live under `verification/archive/m1a/`; they must not be reinterpreted as tests of this new runtime. Original M1a README/validation notes live under `docs/archive/m1a/`.

## Suggested execution order

1. Run `cargo fmt --all`, root `cargo test --workspace --locked --offline`, and `cargo clippy --workspace --all-targets --locked --offline`. Keep errors and fix them rather than weakening tests to make a status label green.
2. Run `world_cli content`, then the supplied smoke, market and sandbox hydrology scenarios in a small world. Replay their output and compare the actual checksums. Validate snapshots immediately before and after reload.
3. Resolve and save the independent native lockfile. Build the native default and optional-audio configurations; check actual UI, input, saving, initial spawn and content accessibility. No generated illustration should be used as evidence of this renderer.
4. Run deterministic scenarios on Linux, macOS and Windows and byte-compare the canonical recording. Compare display images separately from authoritative state.
5. Profile the default 8 km seed, check biome counts, plant/animal availability, performance and memory. First-hour and multi-day economic/food scenarios precede multi-year runs.
6. Execute progressively longer soak runs and disturbance scenarios, measuring population, reserves, price curves, hydrology residuals, memory, frame times and persistence growth. `--days 2400` expresses 20 game years, but is not a prior achievement.

CI files define these first steps and publish format patches/evidence. Formatting is applied to the temporary checkout and its diff published because formatting has not been run on the candidate. The workflow is not proof it will pass; direct/transitive library compatibility, build errors and clippy findings remain unresolved until execution.
