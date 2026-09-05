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
