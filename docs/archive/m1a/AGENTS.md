# Project rules

Read `docs/REQUIREMENTS.zh-CN.md`, `docs/IMPLEMENTATION_PLAN.zh-CN.md` and `docs/VALIDATION.md` before changing scope or reporting progress.

Rust is the only core language. Do not replace simulation, gameplay or native tools with Python, JavaScript, Lua or a C++ core behind Rust wrappers. Data/configuration files are allowed.

Canonical state belongs to engine-independent Rust crates. Rendering, sound, particles and frame timing must not mutate it directly. Route input through ordered, timestamped commands. Do not turn every distant tile or citizen into a continuously ticking entity.

Use explicit units, bounded integers and deterministic traversal. Audit resource sources and sinks. When world generation or canonical semantics change, review simulation-version and persistence compatibility. Hashes are not authentication.

Keep changes small and executable. Do not create empty systems to make the architecture diagram look complete. Do not remove the full product requirements to declare an engineering slice finished. Diagnostics are not final game art; command journals are not fast snapshots.

Run formatting, tests, clippy and relevant scenarios. Record exact commands and real outcomes. Never label tests passed when only authored, translated to a reference language or statically inspected. Preserve independent acceptance cases. Fix failing gates rather than silently removing them.

GitHub work requires an identified, readable target repository. Read its constraints and existing branch before editing. Use a dedicated branch and PR unless explicitly instructed otherwise. No force pushes, automatic main-branch writes, secrets or destructive repository changes.
