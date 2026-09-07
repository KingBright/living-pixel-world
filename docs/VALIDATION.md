# 0.7 consolidated validation record

Feature implementation was followed by consolidated inspection in this turn, as requested. This record separates file evidence from runtime acceptance.

## Executed

- Inspected/edited the complete source from the v0.6 Git bundle, not the incomplete remote import.
- Scanned 64 Rust files with Pygments RustLexer for balanced delimiters outside strings/comments; macro metavariable/preprocessor tokens were counted as code. This is not a Rust parser, type check or compiler.
- Parsed TOML and CI YAML, checked local dependencies/include paths, guide table structure, no-supplies journey configuration and package versions.
- Byte-compared the original design, requirements, catalog and authoritative Game/Action/codec/storage/related sources against the 0.6 commit.
- Checked whitespace diffs and deliverable manifests/bundle restoration. Packaging evidence is recorded separately in the external delivery JSON.
- Attempted actual rustc version, root build/tests and native build. Each failed to start because the executable is absent. Official rustup script download failed because sh.rustup.rs could not be resolved. This is not a Rust compilation/test failure or pass.

## Not executed

217 test declarations exist, 48 new. **Zero Rust tests were executed.** No Rust compilation, formatter, Clippy, native dependency resolution, window, physical keyboard/mouse, audio, screenshots, cross-platform comparison, scene completion, compatibility, timing or performance acceptance occurred.

No alternate compiler plugin was identified. No source was sent to a third-party execution service. Native Cargo.lock remains absent; the graph must be resolved and reviewed in a real execution environment. Pinned direct dependency versions alone are not a reproducible native build.

## Consolidated pipeline

The existing Rust tool tools/validate.rs now includes debug/release tests, read-only experience queries, bounded-wait natural trial, replay, native/audio builds and window smoke. It captures command identity/stdout/stderr/exit status and cannot pass a missing command. It also writes platform/commit metadata. Use a new out/validation directory; it does not erase old evidence.

CI now checks formatting without rewriting the tested checkout. Candidate code has not been rustfmt-formatted; that check may fail until a normal, reviewed formatting commit is made. Compilation, dependency/MSRV, borrow/type and behavior failures may also remain. Do not interpret a successful lexical scan as proof that they do not.

## Cases and interpretation

Runtime tests cover stable identity, read-only queries, activity, guide reuse, non-gifted materials, rational tick budgeting, independent pause causes, limited waits and snapshot roundtrip. UI tests cover exact target retention, pose sampling, same-tick redraws, context routing and pointer capture. Some tests edit fixture hazards to isolate a rule; production scenes do not do so.

Natural trials exercise real weather, resources, NPC schedules and cargo dispatch. An interrupted safety wait is a real outcome, not automatic objective success; record its stop reason and diagnose the state. Passing controlled tests does not establish natural balance or guarantee 20–30-minute player completion.

The native smoke opens an actual minifb window only when run, and synthesizes existing host key calls. Its passed report does not certify physical keyboard handling, art quality, focus changes, high-DPI or localization. This turn generated none of its screenshots or reports. Follow docs/ACCEPTANCE_V07.zh-CN.md for the unexecuted human matrix.

## Compatibility

Runtime version remains 6 and canonical state/codecs were not changed. UI targets, guide cues, animation and host waits are not serialized. Intended 0.6 snapshot compatibility still requires actual reading of bytes produced by the old version. No version-5 migration is supplied.
