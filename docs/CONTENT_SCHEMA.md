# Content schema roadmap

All external content should use stable namespaced IDs and be compiled before shipping.

Planned registries:

- `species.plant`, `species.animal`, `species.pathogen`;
- `material`, `item`, `recipe`, `workplace`, `service`;
- `building`, `room`, `district`, `settlement_archetype`;
- `culture`, `language`, `name_grammar`, `law`, `faction`;
- `profession`, `skill`, `need`, `trait`, `relationship`;
- `weather_event`, `ecology_disturbance`, `world_event`;
- `dialogue_fact`, `contract_template`, `story_anchor`.

Compiler checks should include:

- unique ID and version;
- all references resolved;
- units and ranges valid;
- recipe mass/yield bounds;
- no accidental free-resource production cycles;
- biome/species compatibility;
- item icon/sprite/animation coverage;
- localisation key coverage;
- save-migration aliases for renamed IDs.
