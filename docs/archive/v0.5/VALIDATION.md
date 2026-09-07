# 0.5 validation ledger

Date: 2026-09-07. Evidence categories are intentionally separate.

## Executed source/file checks

`verification/source_checks_v0_5.json` records lexical string/comment/delimiter scanning over 46 Rust files; field-name correspondence for 54 macro-serialized structs; encoding, decoding and dispatch correspondence for 49 Action tags; retention of tags 0 through 40; TOML parsing and local workspace/lock/include/module paths; initial-scene TSV grammar/item references; original design/catalog byte equality; and Git whitespace diff checks.

These are Python text/file checks, not a Rust parser, semantic checker, compiler or gameplay execution. No passing Rust result may be inferred from them. The source contains 143 test declarations, 38 more than 0.4, and 8062 Rust lines. Counts are inventory, not a maturity measure.

## Written regression coverage, not executed results

New declarations cover duplicate resource aggregation, transactional rollback on late overflow, valid two-owner transfer; read-only previews, stale inputs, reserved materials, duplicate sites; manual pause/resume, batching, mid-job snapshot and future equivalence; cancellation and refund idempotence, full-backpack escrow retention; completion idempotence, live hazard blocking and missing stable target; worker eligibility, wages, cancelled wages and avoiding duplicate workshop wage/productivity; road effect isolation, actual cargo dispatch/transit/arrival; installed irrigation without water creation, transfer capacity, dry source and disabled channels; scene suppliers, third data configuration, both scene replays; codec tags, invalid escrow/progress, old-version rejection; read-only project UI and disabled unavailable choices.

Some tests deliberately isolate `advance_work` or a logistics minute without advancing all systems. Others use full `Game::advance`, save and ReplayTape with controlled starting weather. Neither is a long-running natural world test. Scene scripts leave natural weather/needs enabled and can reveal blocking rather than forcing success.

## Not executed

- Rust parse/type check, compilation, all 143 Rust tests, rustfmt or clippy.
- Native dependency resolution and lockfile generation; native build or window launch.
- Real screenshots, visual/audio/input acceptance or benchmark/performance measurements.
- GitHub Actions, cross-platform byte comparison, save crash-recovery, soak or world balance.

`rustc`, `cargo`, `rustfmt` and `clippy-driver` were not found. Official toolchain retrieval attempts were unsuccessful. Tool absence is not evidence that code compiles; all possible compile/test failures remain open.

## Reproduction commands on a Rust host

```sh
cargo fmt --all
cargo test --workspace --locked --offline
cargo clippy --workspace --all-targets --locked --offline
cargo run --release --locked --offline -p world_cli -- run examples/bridge-work.lpw --scenario river-crossing --size 1024 --radius 0
cargo run --release --locked --offline -p world_cli -- run examples/irrigation-work.lpw --scenario dry-fields --size 1024 --radius 0
cargo run --release --locked --offline -p world_cli -- run examples/work-refund.lpw --scenario dry-fields --size 1024 --radius 0
cargo run --release --locked --offline -p world_cli -- replay out/bridge-work.lpwr
cargo run --release --locked --offline -p world_cli -- replay out/irrigation-work.lpwr
cargo run --release --locked --offline -p world_cli -- replay out/work-refund.lpwr
cargo build --manifest-path apps/world_client/Cargo.toml
```

Use unused save paths. Preserve natural-scene failure logs rather than editing outcomes into a pass. Diagnose whether weather, reachability, economy, worker needs or a code defect caused the result. Resolve the native lockfile on a real toolchain before claiming reproducible native builds.

## Package evidence

The final external delivery record describes ZIP integrity, source-manifest checks, local commit/tree and independent Git-bundle restoration. These checks are file delivery evidence only and never substitute for the unexecuted items above. Historical records are under `docs/archive/v0.4/` and prior versioned JSON reports.
