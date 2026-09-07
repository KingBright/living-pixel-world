# Active content data

The runtime uses `assets/catalog/*.tsv`, embedded by `include_str!` for the default catalog. `world_cli --catalog DIRECTORY` loads an alternative complete directory. Column order is documented by the first comment line of each file. Data ids are assigned in file order, and the whole catalog is saved with the world; a save does not silently reinterpret item ids using an unrelated newer catalog.

Items define key, label, grams, base copper value, nutrition, perishability, durability and group. Recipes define station, time, actual input stacks and actual output stacks. Plants define habitats, temperature/moisture range, growth, fire resistance, harvest item, capacity and visual form. Animals define habitat, diet, body mass, daily food need, reproduction, health, fear and product. Anchors define goal type, delivered item/count, prerequisite, funded reward and text.

Zero mass/value, unknown references, duplicate keys/ingredients, invalid traits, illegal goal types and recipe mass creation are checked. These checks do not prove all resources will remain available, that prices cannot be exploited or that every seed supports every production chain. Founding stock is intentionally finite. A bee-colony content definition supplies honey; it represents a colony, not a ten-kilogram individual insect.

Current counts are 80 items, 54 recipes, 24 plants, 13 animal/cohort definitions and 10 anchors. Required hardwired keys are checked in `Catalog::validate` because the initial game/story still relies on them. Completely arbitrary mods without those keys are not supported.

`docs/CONTENT_SCHEMA.md` and `assets/content/*.ron` from the original design are retained as historical authoring specifications/examples. The RON examples are **not loaded** by the new runtime, and no RON-to-TSV compiler or general graphical content editor is implemented. All active content validation is Rust code in `world_runtime::content`.


## Runtime 5 scene initializers

`assets/scenarios/*.tsv` is a separate, bounded, data-only schema. It initializes a new ordinary Game and selects an existing WorkSpec objective. Two names are embedded for convenience, while arbitrary validated files use the same factory without new compiled scene handlers. Supplies and stock transfers debit real inventory owners. It is not an executable script format. See `REUSABLE_WORK.zh-CN.md`. Existing catalog and authored RON design artifacts are unchanged.
