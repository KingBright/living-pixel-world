# Living Pixel World — product and technical blueprint

## 1. Product definition

A top-down 2D pixel-art open-world RPG where geography, weather, water, ecology, settlement life,
production, trade and NPC stories form one causal system. The player is a traveller with no fixed
class: exploration, combat, gathering, crafting, trade, relationships and political choices are all
valid paths.

The world must feel alive without pretending that every organism and citizen is simulated at full
resolution at all times. The central technique is **simulation level of detail**.

## 2. Non-negotiable principles

1. **Simulation first.** Visuals are a projection of canonical state, never the source of truth.
2. **Deterministic fixed time.** Same version + seed + inputs must produce the same result.
3. **Causal procedural generation.** Terrain causes water; water and climate cause soil and biomes;
   resources and transport cause settlements; history causes ruins and borders.
4. **Multiple resolutions.** Far-away populations are aggregates; nearby cohorts become individuals.
5. **Conservation ledgers.** Important flows such as water, biomass, food stocks and money are
   auditable. Systems may simplify physics, but may not create resources silently.
6. **Data-driven content.** Species, cultures, items, recipes, buildings and dialogue facts are data
   compiled and validated by tools.
7. **Authored anchors inside procedural context.** Main-story locations are hand-authored patches
   embedded into generated geography rather than isolated theme-park levels.

## 3. Spatial model

- Simulation tile: 1 m × 1 m.
- Chunk: 64 × 64 tiles (64 m square).
- Region: 16 × 16 chunks (about 1 km square).
- Target world: 64 × 64 regions (about 65 km square), generated lazily from a seed.
- Active local radius: normally 5 chunks around the player; adjustable by hardware budget.
- Macro world cells: one per region for climate, demography, trade and political control.

Dense scalar fields belong in structure-of-arrays chunk storage. ECS contains active dynamic
objects: player, nearby NPCs and animals, moving projectiles, temporary effects and interactable
props.

## 4. Time model

| Domain | Typical rate | Purpose |
|---|---:|---|
| Rendering/input | 60–120 Hz | Presentation and control sampling |
| Local collision/combat | 60 Hz | Responsive movement and projectiles |
| Surface water | 10–20 Hz | Stable depth/flux updates |
| Active NPC decisions | 2–5 Hz | Utility scoring and task transitions |
| Local ecology | 1 Hz or per game minute | Growth, feeding, fire and decomposition |
| Weather | per game minute | Advection, condensation and precipitation |
| Markets/households | per game hour/day | Demand, production, wages and migration |
| Macro history | per game day/week | Wars, road change, settlement growth |

Game-time acceleration advances all due schedules deterministically. Slow domains must never depend
on render frame count.

## 5. World-generation causal chain

1. World seed and stable coordinate system.
2. Continental provinces, uplift and basin structure.
3. Base elevation plus ridges and local landforms.
4. Priority-flood depression handling and drainage directions.
5. Flow accumulation, rivers, lakes, deltas, wetlands and coastlines.
6. Prevailing wind, latitude, elevation, ocean distance and rain shadows.
7. Temperature, precipitation, snow cover and seasonal amplitude.
8. Erosion, sediment deposition, soil depth, texture, fertility and groundwater.
9. Biomes, plant communities, animal habitat suitability and mineral resources.
10. Historic cultures, migration corridors and resource competition.
11. Settlement-site scoring, territories, roads, ports and trade routes.
12. Local synthesis: parcels, streets, buildings, interiors, farms and decorative detail.
13. Ruins, abandoned fields, battle sites and changed river courses derived from simulated history.

Noise is used only to provide variation inside a causal stage. It must not directly paint a random
"biome soup".

## 6. Water system

### 6.1 World scale

Offline/lazy generation computes a connected drainage graph. Rivers are selected by accumulated
upstream discharge, not by drawing blue noise lines. Lakes spill at real outlet elevations. Deltas
form where flow velocity falls and sediment accumulates.

### 6.2 Active local scale

Each tile stores ground elevation, water depth, saturation, roughness and optional contaminant load.
A conservative neighbour-flux solver transfers no more water than a cell owns. Sources and sinks:

- rain and snowmelt;
- river inflow and lake boundaries;
- infiltration into soil and shallow groundwater;
- evaporation and plant transpiration;
- pumps, canals, wells and dams;
- freezing/thawing and blocked drainage;
- household, industrial and agricultural pollution.

Rendering derives shorelines, flow animation, foam, reflections, turbidity and wet ground from these
fields. Visual particles never change canonical water mass.

## 7. Weather system

A coarse atmospheric grid stores temperature, humidity, pressure, cloud water and horizontal wind.
Semi-Lagrangian advection moves these fields; pressure gradients and terrain alter wind; cooling and
saturation create clouds and precipitation.

Player-visible phenomena include clear skies, overcast, drizzle, rain, thunderstorms, hail, snow,
blizzards, fog, heat waves, cold snaps, dust storms and strong wind. Each must have gameplay effects:
visibility, sound propagation, travel speed, fire risk, crop growth, flooding, animal behaviour, NPC
schedules and market supply.

Climate is the long-term statistical envelope; weather is the evolving state inside it. Biomes use
climate, not today's rain.

## 8. Ecology

### 8.1 Plants

Species traits include temperature and moisture envelope, soil preference, shade tolerance, growth
curve, mature size, lifespan, seasonal behaviour, seed dispersal, fire/flood tolerance, edible yield
and competition strategy.

Vegetation is represented at three levels:

- Far: biomass and age-class distributions per habitat cell.
- Near: cohorts or patches with species composition.
- Active: individual trees, crops and harvestable plants.

Succession allows pioneer plants to prepare disturbed land for shrubs and forest. Disturbances
include fire, flood, drought, storms, grazing, logging, farming and pollution.

### 8.2 Animals

Species traits include body mass, diet, activity period, habitat, territory, herd size, reproduction,
migration, fear, predation and disease susceptibility.

- Far: population, age structure, energy reserve and migration state.
- Near: herds/packs/schools as cohorts.
- Active: individual agents with perception and movement.

Promotion from aggregate to individual must conserve population and biomass; demotion merges
survivors back into the cohort. Food webs use energy budgets so predator counts cannot exceed prey
productivity indefinitely.

### 8.3 Ecological validation

Headless tests run hundreds of simulated years across many seeds. They check mass balance, bounded
population, plausible extinction/recovery, no negative stocks, deterministic replay and response to
known disturbances.

## 9. Settlements and political geography

A **settlement** and a **city-state** are separate concepts. A city-state is a polity that can own a
capital, towns, villages, mines, farms and forts.

Settlement tiers:

- small/medium/large village;
- small/medium/large town;
- city/metropolis/capital.

Polity tiers:

- small city-state: one central town/city plus nearby villages;
- medium city-state: capital, multiple towns and a specialised resource hinterland;
- large city-state: metropolitan capital, satellite towns, ports/forts and contested frontiers.

Site selection scores fresh water, flood safety, fertile land, defensibility, ports, mineral access
and trade centrality. Street layout and architecture then follow origin and culture:

- organic river village;
- planned grid colony;
- hill fort with radial streets;
- port ribbons along docks;
- oasis ring;
- mining town in a constrained valley.

Growth subdivides parcels, upgrades roads, changes land value and pushes dirty industries downwind
or downstream. Decline creates empty houses, reused buildings and ruins instead of deleting history.

## 10. Production, goods and markets

Items are not a flat list. Each item has material composition, mass, volume, quality, durability,
perishability, legality, ownership and functional tags. Recipes form a production graph.

Initial production families:

1. grain → flour → bread/beer/feed;
2. livestock → meat/milk/leather/tallow/bone;
3. timber → boards/charcoal/furniture/tools/boats;
4. fibre → yarn/cloth/clothing/rope/sails;
5. clay/stone → brick/pottery/lime/buildings;
6. ore → metal → tools/weapons/hardware;
7. fish → food/oil/fertiliser;
8. herbs → medicine/dyes/spices;
9. fruit → preserves/wine/vinegar;
10. salt → preservation/chemicals/trade;
11. construction and maintenance services;
12. transport, storage, inns and finance.

Material and quality variants create thousands of useful objects from hundreds of validated base
definitions. Markets clear at a slow cadence using stock, expected demand, transport cost, danger,
season and local policy. Full individual transactions are only retained when they matter to the
player or a story.

## 11. NPC model

Every persistent NPC has:

- stable identity, body and appearance seed;
- household, kinship and relationships;
- culture, language, beliefs and faction ties;
- occupation, skills, wealth and legal status;
- needs, preferences, temperament and fears;
- schedule, current commitments and long-term goals;
- structured memories of events involving known entities;
- inventory/ownership at the appropriate simulation resolution.

Behaviour uses hierarchical tasks selected by utility scoring. A farmer does not receive a special
"look alive" script: weather, daylight, crop state, hunger, danger and obligations change the score
of work, shelter, trade, socialise, repair and flee.

Dialogue reads only structured world facts available to that NPC. A language model may help author
or paraphrase content offline, but it is not the authority for game state.

## 12. Quest and story architecture

Three layers coexist:

- authored main arcs and landmark scenes;
- systemic contracts produced by shortages, hazards, crimes, debts and political needs;
- emergent stories remembered from simulation events.

A systemic quest is a contract over real state, not a disconnected marker. Examples:

- wolves reduce sheep supply, raising wool and meat prices;
- flooding destroys a bridge and isolates a market town;
- a miller hoards grain during drought;
- pollution kills fish and creates conflict between tanners and fishermen;
- a succession dispute splits a city-state's guard and merchants.

Resolving the cause changes ecology, routes, inventories, relationships and prices.

## 13. Pixel-art presentation

Recommended baseline:

- 32×32 base terrain tile;
- 32×48 or 48×64 characters;
- 960×540 logical framebuffer with nearest-neighbour integer scaling;
- top-down three-quarter view with free placement for large props;
- layered ground, terrain transitions, decals, objects, canopy, shadows, weather and lighting;
- palette families per climate/culture instead of globally recolouring one tileset.

Terrain uses Wang/blob transitions, edge decals and object scatter so generated areas avoid visible
square repetition. Water combines tile-state animation, flow direction, depth bands, shoreline foam
and reflection masks. Snow, wetness, dust, ash and seasonal foliage are overlays, not duplicate maps.

## 14. Runtime architecture

```text
Bevy host (window/input/audio/render/UI)
        │
        ├── presentation bridge: spawn/despawn active visuals
        ├── interaction bridge: convert player actions to deterministic commands
        │
engine-independent simulation workspace
        ├── sim_core       clock, IDs, commands, keyed RNG, replay
        ├── world_model    chunk arrays, region graph, spatial indices
        ├── worldgen       terrain, climate, hydrology, history
        ├── weather        atmosphere and precipitation
        ├── hydrology      surface/ground water and pollution
        ├── ecology        plants, animals, disease, disturbance
        ├── society        households, settlements, polities, law
        ├── economy        goods, recipes, inventories, markets
        ├── agents         perception, utility AI, plans, memory
        ├── narrative      contracts, authored arcs, dialogue facts
        └── persistence    seed + snapshots + delta journals + migrations
```

Canonical commands are timestamped and replayable. Saves store generated-world seed plus deltas,
not a full copy of every untouched tile.

## 15. Tooling that must exist early

- world-layer inspector for elevation, flow, soil, biome, population and prices;
- seed browser and side-by-side world comparison;
- time warp with pause/step/replay;
- conservation and stock-flow dashboard;
- ecology population charts and extinction alerts;
- settlement household/production graph;
- NPC schedule, utility score and knowledge debugger;
- pathfinding/road-cost visualiser;
- content compiler with schema, reference and cycle validation;
- automatic screenshots and deterministic scenario tests.

Without these tools, a complex living world becomes impossible to debug.

## 16. First playable vertical slice

A coherent first target is more valuable than a huge empty map:

- 8 km × 8 km river basin;
- six biomes and four seasons;
- rain, snow, fog, storms, drought and flooding;
- one small city-state containing one town and four villages;
- 24 plant species, 12 animal species and a working food web;
- 80 base goods and 40 recipes across farming, forestry, fishing, textiles and smithing;
- 150 persistent named NPCs plus aggregate background population;
- day/night schedules, households, production, trade and price changes;
- exploration, gathering, trading, conversation and basic action combat;
- ten authored story anchors plus systemic contracts;
- save/load, deterministic replay and headless 20-year stability tests.

### Acceptance examples

- Two runs with the same seed and command log produce the same checksum.
- A blocked river raises upstream water and can flood low fields.
- Drought reduces crop yield, changes prices and alters NPC work/migration decisions.
- Removing predators first raises prey, then damages vegetation and carrying capacity.
- Destroying a bridge changes trade routes and shortages rather than merely changing scenery.
- Far-away settlements advance without thousands of full AI agents.
- No unloaded chunk consumes per-frame CPU time.

## 17. Delivery sequence

### M0 — foundation

Fixed clock, keyed RNG, chunks, content IDs, checksum, headless runner and debug conventions.

### M1 — terrain, water and renderer

World generator, drainage, local water flux, streaming, pixel camera, chunk batching and inspector.

### M2 — weather and ecology

Seasonal climate, active weather, plants, animal cohorts, promotion/demotion and stability tests.

### M3 — settlements and economy

Site placement, road graph, parcel/building synthesis, households, goods, production and markets.

### M4 — active NPCs and RPG loop

Movement, interaction, utility AI, schedules, combat, inventory, dialogue knowledge and contracts.

### M5 — content scaling and polish

Cultures, additional biomes/species/economies, main story, audio, accessibility, balancing and
performance budgets.

Each milestone ends in a playable build and a deterministic headless test suite. No milestone is
allowed to exist only as architecture.

## 18. Agent-assisted production pipeline

Use agents for breadth, but force all output through deterministic gates:

1. schema/spec agent proposes content records;
2. generator creates species/items/recipes/buildings/dialogue facts;
3. reference checker rejects missing IDs and impossible recipes;
4. graph checker rejects production cycles with no external input;
5. simulator runs ecological/economic stress tests;
6. critic compares outputs against culture, biome and art direction;
7. human approves silhouettes, story tone and exceptional landmarks;
8. compiler produces versioned binary content packs.

Prompt rules are advisory; schema validation, tests, budgets and replay checks are mandatory.
