# 0.7 projection and host boundary

Game authority -> targets/activity/field_guide read-only projections -> world_view context/guide/actors -> native input emits existing Action or host WaitFor -> same Game command/tick APIs.

SessionClock and BoundedWait live in the renderer-independent crate for CLI/native reuse, but are host-owned, non-serialized and non-authoritative. They do not add an offline simulation. Pose caches are presentation-only, bounded and discarded on world replacement. Full responsibilities and limits: V07_PLAYABLE_LOOP.zh-CN.md.

---

# Architecture and invariants

## One authority

`world_runtime::Game` owns the full playable state. Window input, line protocol and replays submit the same `Action`. `world_view` borrows `&Game` only. Wall clock, sound samples, framebuffer, window focus and file temporary names are not simulation inputs. Pausing and speed change when the host requests ticks, not how a tick is calculated. The legacy `simulation` package is a separate hydrology regression fixture, not a concurrent authority.

The core workspace uses only local Rust crates and std. The native host has an independent Cargo root with pinned direct Rust dependencies. It does not embed a Python, JavaScript, Lua or C++ game runtime. OS libraries and drivers remain external platform dependencies.

## Units and clock

Positions use 1/256 m fixed-point integers; a tile is 1 m. Elevation is decimetres, fine water depth millimetres. At one square metre, one millimetre of depth is one litre. Macro cells are 64×64 m and store litre reservoirs. Item and ecological mass is measured in grams. Temperature is tenths of a Celsius degree. Money is integer copper. The game runs nominally 60 ticks per host second and 120 ticks per game minute. A season has 30 days; a game year has 120 days.

Authoritative RNG is keyed by seed, domain, tick, stable entity id and sample index. Iteration that affects authority uses deterministic vector order or BTree structures. Procedural rendering and audio may use their own non-authoritative arithmetic.

## Fixed update order

Each tick advances the clock, player movement, near NPC movement, reusable work progression/completion, animal movement, projectiles and due melee impacts. Every six ticks the fine water solver executes and immediately synchronizes regional water mirrors; synchronizing at a fixed tick rather than only a caller's batch boundary is important for deterministic batching. Stamina, environmental damage, slow minute systems and active-region changes follow their fixed schedules.

The minute phase synchronizes fine water, updates weather, local irrigation and ecology, excludes assigned project workers from workshop counts, processes real economic inventories and worker-related production, advances society, exchanges regional water, applies structural damage/wells, completes player crafting, updates contracts/needs and reconciles active terrain reservoirs. See `game.rs` for the authoritative order, not a separate second implementation in this document.

## Spatial resolutions

The macro atlas is resident for the selected whole world. Fine chunks are resident only near the observer (radius 0..2, maximum 25 chunks). Terrain edits are persistent. Departing chunks preserve sparse water distributions. If a dormant chunk's total changes under regional simulation, re-entry projects its new total onto terrain with deterministic hydrostatic filling. Exact shape preservation is not promised after coarse evolution.

Fine-to-coarse totals are mirrors and are not counted twice. Regional and fine solvers do not both integrate the same active-active edge. Regional coastal export is an explicit water sink. Closed sluices also block their coarse cell: this is an intentional 64 m approximation, not exact offscreen gate geometry. Surface-water momentum, waves, sediment and groundwater pressure are not represented.

Animal cohorts retain stable ids and injuries when fine entities leave the active window. Promotion does not mint a new population. Far agents preserve identity, needs and state but follow coarser navigation; they are not proven behaviorally equivalent to all-near simulation.

## Ledgers and ownership

The water invariant is `current + evaporation + ocean export + harvested - initial - rain - injected == 0`. Item water leaves hydrological storage through a recorded harvest. Plants use real soil water; well pumping transfers between storage fields without adding water. Artificial sandbox rain is recorded as `injected_l`, whereas modeled weather rain uses `rain_l`.

Currency ownership is player + NPC purses + treasuries + in-transit escrow + contract escrow. Trade transfers actual items and coins. A craft job owns reserved ingredients until completion or cancellation. Transport owns its cargo; arrival does not create a duplicate inventory. Contracts reserve rewards from the issuer, and completion can pay once.

Recipe output mass is checked against input mass. Process losses and resource extraction are recorded. These are selected conservation controls, **not** proof of a closed elemental/energy model for every part of the biosphere. Founding inventories, initial animals and initial vegetation are explicit starting assets.

Equipment carries durability on instances when swapped; moving it between worn and spare slots does not reset wear. Capacity includes equipped and spare items. Pending production, container capacity and third-party save tampering still require adversarial tests.

## Budgets and errors

Command segments: 100,000 accepted actions. Entities and collection lengths have explicit bounds. Reader limit: 256 MiB per binary file. CLI commands: 64 KiB per line; scenario source: 2 MiB. Default replay limits include 1,000,000 ticks and a cell-work estimate. This estimate is a guard, not a proven wall-time bound.

Errors are returned rather than reported as successful operations. Public fields currently support diagnostics/tests and are not a security boundary; external controllers must submit Actions instead of mutating arbitrary fields. File integrity uses a non-cryptographic checksum. The artifact has not been compiled or run, so all runtime invariants remain claims to be checked by the supplied tests.

## v0.4 integrated living systems

The complete v0.3 attachment remains the base. `geology` replaces the anonymous regional mineral pool with typed bounded deposits consumed by both the player and settlement extraction. `demography` runs at the daily boundary, retaining deceased ids, transferring estates once and creating children without money. `civic` owns citizenship, fixed per-term NPC nominations, a single player ballot, elections and actual tax/stock policies. `interactions` performs material-backed uses, sowing, repairs and surveys.

The fixed minute phase still owns all simulation changes. Daily demography and civic transitions execute within that phase, returning failures through `advance`. Native menus and CLI parse to the same Action enum. The renderer reads lighting timers, discovery and family/civic fields without advancing them. Asynchronous persistence operates only on owned serialized bytes and never mutates a second Game.

These are bounded prototypes of the systems described in the original design, not completion of hierarchical world streaming, civilization-scale governance or a full chemical simulation. See `LIVING_SYSTEMS.zh-CN.md` and the current validation ledger.


## 0.5 reusable slice boundaries

`resources::transfer_all` owns atomic multi-stack transfers and is used by both work and existing crafting reservations. `work` contains typed lifecycle state and read-only previews; `work_runtime` composes it with Game and narrow domain effects; `waterworks` is a persistent regional transfer component. These remain modules in the existing crate, not speculative runtime plugins.

The new-world `scenarios::ScenarioDefinition` initializes real stocks, initial water and objectives from bounded TSV. No ongoing game system knows `river-crossing`, `dry-fields` or the custom garden's name. Runtime endpoints and views accept the same WorkSpec/Action; there is no scene-only completion mutation. Delivery receipts are emitted only at actual cargo settlement.

NPC assignments only override an ordinary Work destination. Needs and navigation remain authoritative; assigned productive NPCs cannot also earn ordinary workshop wages. Job escrow contributes to the world currency total. Completion routes to actual geometry or a water component, and failure/refund behavior is explicit.

See `REUSABLE_WORK.zh-CN.md` for lifecycle, limitations and validation targets. This is not a general event bus, universal task interpreter, full causal history or validated multi-agent scheduling engine.
