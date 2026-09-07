# v0.4 validation ledger

Date: 2026-09-07. Source candidate only.

## Executed authoring checks

`verification/source_checks_v0_4.json` records text-level delimiter balance, macro-serialized field coverage, action tags and dispatch coverage, TOML parsing, local path dependencies, root lock versions and unchanged original requirement documents. The private text checker is not a Rust parser, compiler or type checker.

37 Rust source files contain 105 test declarations. 41 command tags (0 through 40) have encode, decode and authoritative dispatch arms. Owned executable source remains Rust. TSV content counts have not been inflated to represent more finished features.

## Not executed

- Rust compilation and 105 Rust tests.
- rustfmt, clippy, native compilation, dependency resolution or window launch.
- Native screenshots, visual acceptance, optional audio or performance measurement.
- Linux/macOS/Windows equivalence, soak runs, population/economic/ecological balance.

`cargo`, `rustc` and `rustfmt` are absent in this environment. Attempts to obtain the official pinned toolchain did not succeed. No passing runtime result is asserted. The existing candidate status is not evidence of a passing build.

## Run with an actual Rust 1.85.1 toolchain

```sh
cargo fmt --all
cargo test --workspace --locked --offline
cargo clippy --workspace --all-targets --locked --offline
cargo run --release --locked --offline -p world_cli -- content
cargo run --release --locked --offline -p world_cli -- run examples/living-systems.lpw --size 1024 --radius 0
cargo run --release --locked --offline -p world_cli -- replay out/living-systems.lpwr
cargo build --manifest-path apps/world_client/Cargo.toml
cargo run --release --manifest-path apps/world_client/Cargo.toml -- --new --seed 42 --size 8000 --save saves/valley-v4
```

The native workspace still needs a genuinely resolved lockfile; do not fabricate dependency checksums. Commit that lock only after actual resolution, then use `--locked` for the native host.

## New executable regression coverage, not executed results

The added tests cover typed stock depletion; NPC and player extraction; policy restrictions on both logging paths; stable election slates, vote counts and player eligibility; real relief stock; daily contact rewards and donation splitting; births, adulthood, inheritance idempotence and road-gated migration; sowing mass and water return; repairs and fuel; 13 additional action tags; replay of new actions; serialized state round trips; asynchronous snapshot capture, busy rejection and I/O failure; writer locks and incompatible version preservation; renderer read-only behavior and local light pixels.

Unit scenarios that directly edit authoritative state are explicitly controlled test fixtures, not public commands or proof of a long simulation. The birth test selects a deterministic eligible day and checks one population transition; it is not a 20-year soak test. The pixel test is an assertion about different framebuffers and read-only state, not approval of visual quality.

## Required subsequent validation

First fix any compile/type errors. Run all tests, preserving failures as failures. Then resolve the native lockfile and launch the client. Inspect real screenshots and interaction routes, exercise save failure and recovery, compare recorded outputs on three operating systems, and only then start incrementally longer population/economic/weather runs. Record actual commands, versions, OS, exit status and logs rather than relabeling source checks as runtime verification.
