use std::{collections::BTreeMap, fmt};
use crate::{binary_enum, binary_struct, Error, Result};
use sim_core::{keyed_u64, StableId};

pub type EntityId = u64;
pub type ItemId = u16;
pub type SpeciesId = u16;
pub const UNITS_PER_METRE: i32 = 256;
pub const TICKS_PER_SECOND: u64 = 60;
pub const TICKS_PER_MINUTE: u64 = 120;
pub const MINUTES_PER_DAY: u64 = 1440;
pub const DAYS_PER_SEASON: u64 = 30;
pub const DAYS_PER_YEAR: u64 = 120;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Pos { pub x: i32, pub y: i32 }
impl Pos {
    pub const fn new(x: i32, y: i32) -> Self { Self { x, y } }
    pub fn distance2(self, other: Self) -> i64 {
        let dx = i64::from(self.x) - i64::from(other.x); let dy = i64::from(self.y) - i64::from(other.y);
        dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy))
    }
    pub fn manhattan(self, other: Self) -> u64 {
        u64::from(self.x.abs_diff(other.x)) + u64::from(self.y.abs_diff(other.y))
    }
    pub fn offset(self, dx: i32, dy: i32) -> Self { Self::new(self.x.saturating_add(dx), self.y.saturating_add(dy)) }
}
binary_struct!(Pos { x, y });

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Position { pub x: i32, pub y: i32 }
impl Position {
    pub fn at(tile: Pos) -> Self { Self { x: tile.x * 256 + 128, y: tile.y * 256 + 128 } }
    pub fn tile(self) -> Pos { Pos::new(self.x.div_euclid(256), self.y.div_euclid(256)) }
    pub fn near(self, other: Self, metres: i32) -> bool {
        Pos::new(self.x, self.y).distance2(Pos::new(other.x, other.y)) <= i64::from(metres * 256).pow(2)
    }
}
binary_struct!(Position { x, y });

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Season { Spring, Summer, Autumn, Winter }
impl Season {
    pub fn from_minute(minute: u64) -> Self {
        match minute / MINUTES_PER_DAY / DAYS_PER_SEASON % 4 { 0 => Self::Spring, 1 => Self::Summer, 2 => Self::Autumn, _ => Self::Winter }
    }
    pub fn temperature_offset(self) -> i16 { match self { Self::Spring => 0, Self::Summer => 90, Self::Autumn => -20, Self::Winter => -140 } }
}
impl fmt::Display for Season {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{:?}", self) }
}
binary_enum!(Season { Spring = 0, Summer = 1, Autumn = 2, Winter = 3 });

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Habitat { Ocean, Tundra, Taiga, Forest, Grassland, Wetland, Desert, Alpine }
binary_enum!(Habitat { Ocean = 0, Tundra = 1, Taiga = 2, Forest = 3, Grassland = 4, Wetland = 5, Desert = 6, Alpine = 7 });
impl Habitat {
    pub fn parse(s: &str) -> Result<Self> {
        match s { "ocean" => Ok(Self::Ocean), "tundra" => Ok(Self::Tundra), "taiga" => Ok(Self::Taiga), "forest" => Ok(Self::Forest), "grassland" => Ok(Self::Grassland), "wetland" => Ok(Self::Wetland), "desert" => Ok(Self::Desert), "alpine" => Ok(Self::Alpine), _ => Err(Error::invalid(format!("unknown habitat {s}"))) }
    }
    pub fn code(self) -> &'static str { match self { Self::Ocean => "ocean", Self::Tundra => "tundra", Self::Taiga => "taiga", Self::Forest => "forest", Self::Grassland => "grassland", Self::Wetland => "wetland", Self::Desert => "desert", Self::Alpine => "alpine" } }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Inventory { pub stacks: BTreeMap<ItemId, u32> }
impl Inventory {
    pub fn count(&self, item: ItemId) -> u32 { self.stacks.get(&item).copied().unwrap_or(0) }
    pub fn can_add(&self, item: ItemId, count: u32) -> bool { self.count(item).checked_add(count).is_some() }
    pub fn add(&mut self, item: ItemId, count: u32) -> Result<()> {
        if count == 0 { return Ok(()); }
        let n = self.count(item).checked_add(count).ok_or_else(|| Error::invalid("inventory stack overflow"))?;
        self.stacks.insert(item, n); Ok(())
    }
    pub fn remove(&mut self, item: ItemId, count: u32) -> Result<()> {
        let n = self.count(item).checked_sub(count).ok_or_else(|| Error::invalid("insufficient inventory"))?;
        if n == 0 { self.stacks.remove(&item); } else { self.stacks.insert(item, n); }
        Ok(())
    }
    pub fn contains_all(&self, ingredients: &[(ItemId, u32)], batches: u32) -> bool {
        let mut need = BTreeMap::<ItemId, u64>::new();
        for &(item, n) in ingredients { *need.entry(item).or_default() += u64::from(n) * u64::from(batches); }
        need.into_iter().all(|(item, n)| u64::from(self.count(item)) >= n)
    }
    pub fn transfer(&mut self, other: &mut Self, item: ItemId, count: u32) -> Result<()> {
        if self.count(item) < count || !other.can_add(item, count) { return Err(Error::invalid("transfer cannot be fulfilled")); }
        self.remove(item, count)?; other.add(item, count)
    }
    pub fn validate(&self, catalog: &crate::content::Catalog) -> Result<()> {
        for (&item, &quantity) in &self.stacks {
            if catalog.items.get(item as usize).is_none() || quantity == 0 { return Err(Error::invalid("invalid inventory stack")); }
        }
        Ok(())
    }
}
binary_struct!(Inventory { stacks });

pub fn roll(seed: u64, domain: u64, tick: u64, id: u64, sample: u64, max: u64) -> u64 {
    if max == 0 { return 0; } keyed_u64(seed, domain, tick, StableId(id), sample) % max
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MaterialLedger {
    pub harvested_g: u64, pub produced_g: u64, pub consumed_g: u64,
    pub process_waste_g: u64, pub spoiled_g: u64, pub burned_g: u64,
}
binary_struct!(MaterialLedger { harvested_g, produced_g, consumed_g, process_waste_g, spoiled_g, burned_g });

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WaterLedger {
    pub initial_l: u64, pub rain_l: u64, pub injected_l: u64,
    pub evaporated_l: u64, pub ocean_out_l: u64, pub harvested_l: u64, pub returned_l: u64,
}
impl WaterLedger {
    pub fn residual(&self, total: u64) -> i128 {
        i128::from(total) + i128::from(self.evaporated_l) + i128::from(self.ocean_out_l)
            + i128::from(self.harvested_l) - i128::from(self.initial_l) - i128::from(self.rain_l) - i128::from(self.injected_l) - i128::from(self.returned_l)
    }
}
binary_struct!(WaterLedger { initial_l, rain_l, injected_l, evaporated_l, ocean_out_l, harvested_l, returned_l });
