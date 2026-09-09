# 0.9 current additions (runtime/save 8)

F3 and terminal use the existing Game::command contract planner. Mutations:

```text
accept CONTRACT_ID
accept CONTRACT_ID QUANTITY
deliver CONTRACT_ID QUANTITY
extend CONTRACT_ID
abandon CONTRACT_ID
claim CONTRACT_ID
observe-market TOWN ITEM_KEY
ask-supply NPC_ID ITEM_KEY
talk NPC_ID promises
```

For procurement, `supply:TOWN:ITEM_KEY` may replace CONTRACT_ID. It resolves to an accepted order first, then the latest available notice, then latest history. The accepted Action records the resolved stable ID, not the alias. Retain numeric IDs for external automation that must refer to an older agreement.

Read-only structured queries: `agreements`, `agreement ID`, `agreement-offer ACTION`, `needs`, `promise-history`, `knowledge`, `local-stories`. `offer ACTION` also accepts the migrated contract families. Preview has no authority; state, remaining amount, money and capacity are checked again on submission. Integer payments use a cumulative entitlement difference. Claim on delivery submits remaining units; non-delivery Claim still checks the actual existing domain result.

The returned action/ContractStatus debug labels remain diagnostics rather than a separately versioned public wire schema. `needs` is a diagnostic snapshot with observed_minute and can lag until the next normal update. `knowledge` is a collection of dated notes, not current stock. Existing global diagnostic queries and older guide do not enforce a full exploration information boundary.

`--scenario assets/scenarios/autumn-orders.tsv` and `repair-orders.tsv` initialize real inventory transfers and optional procurement goals. `start_day` selects an initial calendar date, not offline simulation. Conversion: `world_cli migrate-v7 OLD_BASE NEW_BASE` or `migrate-v6`, output version 8. See SAVE_FORMAT.md; historical sections below are not current version claims.

---

# 0.7 protocol additions

Read-only: `targets [radius]` (max 64 m and 64 results), `target KIND:ID`, `target tile:X:Y`, `activity [player|NPC_ID]`, `guide`.

Synchronous bounded control: `wait-safe MINUTES`, `wait-work-safe latest|ID MAX_MINUTES`, `wait-goal-safe KEY MAX_MINUTES`. Bounds 1..=1440 game minutes. These share BoundedWait with the native host and stop on relevant hazards/state/outcome. Failure retains elapsed world time. They never run asynchronously. Old `wait`, `ticks` and `until-goal` keep their existing developer-oriented behavior.

Target keys are explicit typed IDs. Descriptive debug strings/groups are diagnostic, not a promised stable binary or JSON enum schema. A missing target does not resolve to another. Read-only guidance can query current world markets; it is not filtered NPC knowledge. None of these queries authorizes a subsequent action.

---

# v0.6 additions

`offer ACTION` is a read-only JSON preview for buy/sell/gather/work/build/repair. The existing executable command syntax follows offer. Nested offer or arbitrary queries are rejected. Input lines are bounded to 16 KiB. `observed_tick`/`observed_sequence` do not authorize a later mutation.

`goals` returns JSON with type, progress/target, completion tick, evidence and English/Chinese hints. J in the native client displays the same observations. `until-goal KEY MAX_GAME_MINUTES` advances normal authority with a maximum of 1,000,000 ticks per request. Timeout is an error, not fabricated success; the already-advanced world is retained in an interactive session. `assert goals`, `assert goal:KEY` and `assert pending:KEY` test durable objective state.

Save/replay version is 6. Older commands remain as documented below; historical version comments do not override the current format. See docs/INTERACTION_OUTCOMES.zh-CN.md for scope.

---

# Runtime 5 additions

World creation accepts `--scenario river-crossing`, `--scenario dry-fields`, or a UTF-8 TSV path. It is mutually exclusive with `--load`. Configuring a scene never bypasses normal play permissions; instrumentation still requires a sandbox world.

Read-only structured queries: `scenario`, `preview objective`, `preview repair ROAD_INDEX`, `preview irrigation [X Y]`, `preview build KIND X Y`, `projects`, `project ID|latest`, `work-receipts`, `waterworks`, `logistics`. For these queries the CLI emits `{"ok":true,"tick":N,"data":...}` with a real JSON value, not a JSON string nested in `message`. Existing query reply shapes are unchanged.

Commands: `work objective`, `work repair ROAD_INDEX`, `work irrigation [X Y]`, `work build KIND X Y`; `work pause|resume|cancel|refund|release ID|latest`; `work hire ID|latest NPC`; `irrigation toggle ID`. Existing `build ...` and `repair ROAD_INDEX` also start jobs rather than completing instantly. Numeric IDs in the recorded Actions are stable even when CLI input used `latest`.

Material reservations and work quotes are checked again at submission. `allowed` in a preview is not a token authorizing later changes. `projects` displays at most the latest 64 jobs, `work-receipts` at most 64 recent facts, and `logistics` at most 32 recent deliveries plus current cargo. Data is bounded, not an entire-world dump.

`assert work` requires at least one job and all retained jobs completed. `assert irrigation` requires a channel with nonzero cumulative transfer. These are script assertions; no script execution is claimed in the source candidate. Full behavior and limits: [reusable work](REUSABLE_WORK.zh-CN.md).

---

# Agent / CLI protocol

Run `cargo run --release --locked -p world_cli -- shell --save saves/agent`. It consumes UTF-8 commands from stdin. `quit` ends the session; EOF also ends it. `--save` writes the final state on normal termination. `save PATH` writes immediately, and `load PATH` replaces the current session and recording base. No server, socket, subprocess evaluator or implicit shell execution is included.

A successful status is `{"ok":true,"state":{...}}`. Other success responses are `{"ok":true,"tick":N,"message":"..."}`. Interactive errors are `{"ok":false,"error":"..."}`. These show shapes, not observed runtime output. Scenario errors stop execution with a nonzero exit and line context. `world_cli new`, `content` and `replay` are standalone modes with their own JSON envelope.

Queries: `status`, `inventory`, `recipes`, `quests`, `people`, `buildings`, `roads`, `events`, `market TOWN`, `talk NPC_ID`, `inspect X Y`, `help`.

Actions:

```text
move DX DY
gather
gather ITEM_KEY QUANTITY
gather ITEM_KEY QUANTITY X Y
craft RECIPE_KEY BATCHES
cancel QUEUE_SLOT
buy TOWN ITEM_KEY QUANTITY
sell TOWN ITEM_KEY QUANTITY
eat ITEM_KEY
equip ITEM_KEY
attack
dodge
shoot X Y
build TYPE X Y
gate STRUCTURE_ID
repair ROAD_INDEX
clean X Y
accept CONTRACT_ID
claim CONTRACT_ID
abandon CONTRACT_ID
deposit CHEST_ID ITEM_KEY QUANTITY
withdraw CHEST_ID ITEM_KEY QUANTITY
loot DROP_ID
rest
wake
respawn
ignite X Y
```

Build TYPE is campfire, gate, bridge, wall, farm, well or chest. TOWN and ROAD_INDEX are zero-based. NPC/structure/contract ids are stable ids queried from the world. Directions are -1, 0 or 1. Coordinates are world metres. All target range, material, readiness, budget and sandbox checks are enforced in the action layer. A parser accepting a command does not mean the action is valid.

Time/storage/diagnostics:

```text
ticks COUNT
wait GAME_MINUTES
verify
assert water
assert coins
assert alive
save "path with spaces/world"
load saves/agent
checkpoint saves/agent
record captures/session.lpwr
render captures/frame.bmp
```

`wait` executes actual fixed ticks. Per-command time is capped at 1,000,000 ticks, not a promise of low latency. `verify` validates the current state; it does not run all tests. `checkpoint` writes before clearing the in-memory action segment. Store a `record` before checkpoint when retaining that historical segment matters. Snapshots load directly and do not need the full history.

Sandbox-only commands:

```text
rain MILLIMETRES
pour X Y LITRES
height X Y ELEVATION_DECIMETRES
teleport X Y
teleport town TOWN
teleport quest CONTRACT_ID
```

`--sandbox` is a world-creation permission, not a way to override a loaded world's setting. Paths are local filesystem paths controlled by the caller; this CLI is a trusted local development tool, not a multitenant hosted service. Inside double quotes, backslash escapes the next character; prefer forward slashes for portable scripted paths. `#` outside quotes begins a comment. There are no variables, loops or embedded general-purpose scripting language.

Three complete source scenarios are provided under `examples/`. They are not recorded passing runs. `smoke.lpw` exercises a funded contract, trade, time-based crafting, ledgers, snapshot, recording and rendering. `market.lpw` exercises reservation/cancellation and reward escrow. `hydrology.lpw` requires `--sandbox` and adds a declared water source before advancing.

## Runtime 4 additions

The command enum now has stable tags 0..40. Tags 28..40 implement Talk, Give, Register, JoinFaction, StandForElection, Vote, SetTax, SetPolicy, Donate, UseItem, Plant, RepairEquipment and Survey. These commands are authoritative and replayed.

```
population
family NPC_ID
council
survey [X Y]
geology [X Y]
talk NPC_ID [greeting|news|work|family|politics]
give NPC_ID ITEM COUNT
citizen TOWN
faction 0|1|2
stand
vote CANDIDATE_ID
donate TOWN COPPER
tax PERMILLE
policy relief|forest on|off
use ITEM [X Y]
plant SPECIES_KEY [X Y]
repair-equipment
```

`talk` is now a mutating Action with a daily contact reward guard, not only a read-only query. `family`, `population`, `council` and `geology` are bounded-purpose views; they do not themselves execute a gameplay action. Ordinary geology queries require prior survey. Candidate id 0 is the player, not an NPC index. NPC ids remain persistent ids starting at 1000000. Registering citizenship transfers 10 copper to a real treasury. Voting does not create coins. Policy commands require actual office and proximity to Rivermeet. Direct item uses consume one item, not an arbitrary stack.

Historical version 4 snapshots were incompatible with version 3. The current runtime is 5 and rejects both; prefer new paths such as `saves/agent-v5`. Do not change binary version headers to bypass schema checks. See `LIVING_SYSTEMS.zh-CN.md` for constraints and what remains incomplete.

## 0.8 autonomy and atelier extension

These commands submit the same authoritative Action as native controls. Numeric building/order/NPC IDs are stable identities, not vector offsets.

```text
approach building:10008
approach gather log 1 X Y
approach resume WORK_ID
approach cancel
route
workshops
workshop 10008
workshop rent 10008 1
workshop deposit 10008 log 2
workshop take 10008 log 1
workshop collect 10008 plank 1
workshop tool 10008 install
workshop tool 10008 take
workshop leave 10008
production-offer 10008 saw_planks 2 player
production start 10008 saw_planks 2 player
production start 10008 saw_planks 1 NPC_ID
production latest
production pause latest
production resume latest
production cancel latest
production claim latest
wait-approach-safe 15
wait-production-safe latest 120
```

Queries return actual claims, free stock, cargo, location, wage escrow and failure explanation. Claims are not additional inventory. Safety waits advance the existing world synchronously, with finite budgets. Failure leaves elapsed time and current state intact. Direct inspection on arrival does not accept a trade. Version-6 save conversion is a separate executable command `world_cli migrate-v6 OLD_BASE NEW_BASE`; old replays are not converted.
