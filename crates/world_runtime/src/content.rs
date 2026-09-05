//! Validated, text-editable content. IDs are assigned in file order and content is hashed in saves.
use std::{collections::BTreeSet, path::Path};
use crate::{binary_enum, binary_struct, types::*, Error, Result};
use sim_core::Checksum64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub key: String, pub name: String, pub mass_g: u32, pub base_price: u32,
    pub nutrition: u16, pub perish_days: u16, pub durability: u16, pub group: String,
}
binary_struct!(Item { key, name, mass_g, base_price, nutrition, perish_days, durability, group });
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recipe {
    pub key: String, pub name: String, pub station: String, pub minutes: u32,
    pub inputs: Vec<(ItemId, u32)>, pub outputs: Vec<(ItemId, u32)>,
}
binary_struct!(Recipe { key, name, station, minutes, inputs, outputs });
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlantDef {
    pub key: String, pub name: String, pub habitats: Vec<Habitat>, pub min_temp: i16,
    pub max_temp: i16, pub moisture: u16, pub growth_g_day: u32, pub fire_resistance: u16,
    pub harvest: ItemId, pub mature_g: u32, pub form: String,
}
binary_struct!(PlantDef { key, name, habitats, min_temp, max_temp, moisture, growth_g_day, fire_resistance, harvest, mature_g, form });
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Diet { Herbivore, Carnivore, Omnivore, Aquatic }
binary_enum!(Diet { Herbivore = 0, Carnivore = 1, Omnivore = 2, Aquatic = 3 });
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnimalDef {
    pub key: String, pub name: String, pub habitats: Vec<Habitat>, pub diet: Diet,
    pub mass_g: u32, pub food_g_day: u32, pub birth_permille: u16, pub hp: u16,
    pub fear: u16, pub product: ItemId,
}
binary_struct!(AnimalDef { key, name, habitats, diet, mass_g, food_g_day, birth_permille, hp, fear, product });
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnchorDef {
    pub key: String, pub title: String, pub objective: String, pub item: ItemId,
    pub quantity: u32, pub prerequisite: u16, pub reward: u32, pub description: String,
}
binary_struct!(AnchorDef { key, title, objective, item, quantity, prerequisite, reward, description });
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Catalog {
    pub items: Vec<Item>, pub recipes: Vec<Recipe>, pub plants: Vec<PlantDef>,
    pub animals: Vec<AnimalDef>, pub anchors: Vec<AnchorDef>, pub fingerprint: u64,
}
binary_struct!(Catalog { items, recipes, plants, animals, anchors, fingerprint });

fn records(text: &str, columns: usize) -> Result<Vec<Vec<&str>>> {
    let mut result = Vec::new();
    for (line, value) in text.lines().enumerate() {
        let value = value.trim(); if value.is_empty() || value.starts_with('#') { continue; }
        let fields: Vec<_> = value.split('\t').collect();
        if fields.len() != columns { return Err(Error::invalid(format!("content line {}: expected {columns} columns, got {}", line + 1, fields.len()))); }
        result.push(fields);
        if result.len() > 4096 { return Err(Error::invalid("too many content records")); }
    }
    Ok(result)
}
fn n<T: std::str::FromStr>(s: &str) -> Result<T> { s.parse().map_err(|_| Error::invalid(format!("invalid content number: {s}"))) }
fn habitats(s: &str) -> Result<Vec<Habitat>> { s.split(',').map(Habitat::parse).collect() }
impl Catalog {
    pub fn builtin() -> Result<Self> {
        Self::parse([
            include_str!("../../../assets/catalog/items.tsv"),
            include_str!("../../../assets/catalog/recipes.tsv"),
            include_str!("../../../assets/catalog/plants.tsv"),
            include_str!("../../../assets/catalog/animals.tsv"),
            include_str!("../../../assets/catalog/anchors.tsv"),
        ])
    }
    pub fn from_directory(path: &Path) -> Result<Self> {
        let names = ["items.tsv", "recipes.tsv", "plants.tsv", "animals.tsv", "anchors.tsv"];
        let mut texts = Vec::new();
        for name in names {
            let p = path.join(name);
            if std::fs::metadata(&p)?.len() > 2 * 1024 * 1024 { return Err(Error::invalid("content file exceeds 2 MiB")); }
            texts.push(std::fs::read_to_string(p)?);
        }
        Self::parse([&texts[0], &texts[1], &texts[2], &texts[3], &texts[4]])
    }
    pub fn parse(texts: [&str; 5]) -> Result<Self> {
        let mut hash = Checksum64::new();
        for text in texts { hash.write(&(text.len() as u64).to_le_bytes()); hash.write(text.as_bytes()); }
        let mut c = Self { items: Vec::new(), recipes: Vec::new(), plants: Vec::new(), animals: Vec::new(), anchors: Vec::new(), fingerprint: hash.finish() };
        for r in records(texts[0], 8)? {
            c.items.push(Item { key: r[0].into(), name: r[1].into(), mass_g: n(r[2])?, base_price: n(r[3])?, nutrition: n(r[4])?, perish_days: n(r[5])?, durability: n(r[6])?, group: r[7].into() });
        }
        for r in records(texts[1], 6)? {
            c.recipes.push(Recipe { key: r[0].into(), name: r[1].into(), station: r[2].into(), minutes: n(r[3])?, inputs: c.ingredients(r[4])?, outputs: c.ingredients(r[5])? });
        }
        for r in records(texts[2], 11)? {
            c.plants.push(PlantDef { key: r[0].into(), name: r[1].into(), habitats: habitats(r[2])?, min_temp: n(r[3])?, max_temp: n(r[4])?, moisture: n(r[5])?, growth_g_day: n(r[6])?, fire_resistance: n(r[7])?, harvest: c.item_id(r[8])?, mature_g: n(r[9])?, form: r[10].into() });
        }
        for r in records(texts[3], 10)? {
            let diet = match r[3] { "herbivore" => Diet::Herbivore, "carnivore" => Diet::Carnivore, "omnivore" => Diet::Omnivore, "aquatic" => Diet::Aquatic, _ => return Err(Error::invalid("unknown animal diet")) };
            c.animals.push(AnimalDef { key: r[0].into(), name: r[1].into(), habitats: habitats(r[2])?, diet, mass_g: n(r[4])?, food_g_day: n(r[5])?, birth_permille: n(r[6])?, hp: n(r[7])?, fear: n(r[8])?, product: c.item_id(r[9])? });
        }
        for r in records(texts[4], 8)? {
            c.anchors.push(AnchorDef { key: r[0].into(), title: r[1].into(), objective: r[2].into(), item: c.item_id(r[3])?, quantity: n(r[4])?, prerequisite: n(r[5])?, reward: n(r[6])?, description: r[7].into() });
        }
        c.validate()?; Ok(c)
    }
    fn ingredients(&self, s: &str) -> Result<Vec<(ItemId, u32)>> {
        s.split(',').map(|token| {
            let (key, quantity) = token.split_once(':').ok_or_else(|| Error::invalid("ingredient needs item:quantity"))?;
            Ok((self.item_id(key)?, n(quantity)?))
        }).collect()
    }
    pub fn item_id(&self, key: &str) -> Result<ItemId> {
        self.items.iter().position(|v| v.key == key).map(|i| i as u16).ok_or_else(|| Error::invalid(format!("unknown item {key}")))
    }
    pub fn recipe_id(&self, key: &str) -> Result<u16> {
        self.recipes.iter().position(|v| v.key == key).map(|i| i as u16).ok_or_else(|| Error::invalid(format!("unknown recipe {key}")))
    }
    pub fn mass(&self, entries: &[(ItemId, u32)]) -> u64 {
        entries.iter().map(|&(i, n)| u64::from(self.items[i as usize].mass_g) * u64::from(n)).sum()
    }
    pub fn inventory_mass(&self, bag: &Inventory) -> u64 {
        bag.stacks.iter().map(|(&i, &n)| u64::from(self.items[i as usize].mass_g) * u64::from(n)).sum()
    }
    pub fn validate(&self) -> Result<()> {
        fn unique<'a>(keys: impl Iterator<Item = &'a str>) -> Result<()> {
            let mut seen = BTreeSet::new();
            for key in keys { if key.is_empty() || !seen.insert(key) { return Err(Error::invalid("duplicate or empty content key")); } }
            Ok(())
        }
        if self.items.is_empty() || self.items.len() > 4096 || self.plants.is_empty() || self.animals.is_empty() { return Err(Error::invalid("empty or oversized catalog")); }
        unique(self.items.iter().map(|x| x.key.as_str()))?;
        unique(self.recipes.iter().map(|x| x.key.as_str()))?;
        unique(self.plants.iter().map(|x| x.key.as_str()))?;
        unique(self.animals.iter().map(|x| x.key.as_str()))?;
        unique(self.anchors.iter().map(|x| x.key.as_str()))?;
        for item in &self.items { if item.mass_g == 0 || item.mass_g > 100_000_000 || item.base_price == 0 || item.base_price > 1_000_000 || item.nutrition > 1000 { return Err(Error::invalid("items need nonzero mass and value")); } }
        for recipe in &self.recipes {
            if recipe.minutes == 0 || recipe.inputs.is_empty() || recipe.outputs.is_empty() { return Err(Error::invalid("empty or instantaneous recipe")); }
            for &(id, amount) in recipe.inputs.iter().chain(&recipe.outputs) {
                if id as usize >= self.items.len() || amount == 0 || amount > 1_000_000 { return Err(Error::invalid("invalid recipe reference or quantity")); }
            }
            for side in [&recipe.inputs, &recipe.outputs] {
                let distinct: BTreeSet<_> = side.iter().map(|(id, _)| id).collect();
                if distinct.len() != side.len() { return Err(Error::invalid("duplicate ingredient; combine quantities")); }
            }
            if self.mass(&recipe.outputs) > self.mass(&recipe.inputs) { return Err(Error::invalid(format!("recipe {} creates mass", recipe.key))); }
        }
        for plant in &self.plants {
            if plant.harvest as usize >= self.items.len() || plant.habitats.is_empty() || plant.min_temp >= plant.max_temp || plant.mature_g == 0 || plant.moisture > 1000 { return Err(Error::invalid("invalid plant traits")); }
        }
        for animal in &self.animals {
            if animal.mass_g == 0 || animal.food_g_day == 0 || animal.hp == 0 || animal.product as usize >= self.items.len() || animal.habitats.is_empty() { return Err(Error::invalid("invalid animal traits")); }
        }
        for (i, anchor) in self.anchors.iter().enumerate() {
            if anchor.prerequisite as usize > i || anchor.item as usize >= self.items.len() || anchor.quantity == 0 { return Err(Error::invalid("invalid anchor prerequisite or item")); }
            if !["deliver", "repair", "visit", "clean", "hunt", "relationship", "network"].contains(&anchor.objective.as_str()) { return Err(Error::invalid("unknown story objective")); }
        }
        // Gameplay integration names are an explicit contract, including custom catalogs.
        for key in ["water","bread","wheat","barley","oats","flour","firewood","plank","log","herb","iron_ore","clay","salt","fiber","wool","leather","tallow","sand","ash","tin_ore","copper_ore","charcoal","iron","yarn","cloth","rope","medicine","clothes","torch","knife","axe","seed","cart","boat","bow","arrow","pickaxe","stone","nail","raw_meat","cooked_meat","bone","fur","fish","milk","egg","honey","net","shield"] {self.item_id(key)?;}
        for key in ["wheat","barley","flax","oats","apple_tree"] {
            if !self.plants.iter().any(|p|p.key==key) {return Err(Error::invalid(format!("missing required crop {key}")));}
        }
        for key in ["wolf","cow","chicken","sheep","honey_bee"] {
            if !self.animals.iter().any(|a|a.key==key) {return Err(Error::invalid(format!("missing required animal {key}")));}
        }
        // Every strictly material recipe conserves or dissipates mass, even in cyclic production graphs.
        Ok(())
    }
}

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn content_baseline_has_behavioral_definitions() {
        let c = Catalog::builtin().unwrap(); assert_eq!((c.items.len(), c.recipes.len(), c.plants.len(), c.animals.len(), c.anchors.len()), (80,54,24,13,10));
    }
    #[test] fn all_recipes_have_real_inputs_and_no_mass_gain() {
        let c = Catalog::builtin().unwrap(); for r in &c.recipes { assert!(c.mass(&r.inputs) >= c.mass(&r.outputs)); }
    }
    #[test] fn malformed_catalog_is_rejected() {
        let mut c = Catalog::builtin().unwrap(); c.recipes[0].outputs[0].1 = 1000; assert!(c.validate().is_err());
    }
}
