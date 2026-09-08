//! Persistent rented facilities, exclusive work slots and physically located production cargo.
//! A reservation is a claim on input stock, never another inventory containing those goods.
use std::collections::BTreeMap;
use crate::{activity::ActorRef, binary_enum, binary_struct, content::Catalog, game::Equipment,
    locomotion::RoutePlan, types::*, Error, Result};

pub const MAX_WORKSHOPS: usize = 32;
pub const MAX_PRODUCTION_ORDERS: usize = 256;
pub const MAX_ACTIVE_PRODUCTION: usize = 16;
pub const STORE_CAPACITY_G: u64 = 500_000;
pub const NPC_CARGO_CAPACITY_G: u64 = 40_000;
pub const RENT_PER_DAY: u64 = 30;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Workshop {
    pub building: u64, pub last_known_door: Pos, pub paid_until_minute: u64,
    pub input: Inventory, pub output: Inventory, pub tool: Option<Equipment>,
}
binary_struct!(Workshop { building, last_known_door, paid_until_minute, input, output, tool });

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProductionStage { Collect, ToBench, Working, Deliver, Returning, Completed, Cancelled, Abandoned, ReturnProducts, ReturnTool }
binary_enum!(ProductionStage { Collect = 0, ToBench = 1, Working = 2, Deliver = 3, Returning = 4, Completed = 5, Cancelled = 6, Abandoned = 7, ReturnProducts = 8, ReturnTool = 9 });
impl ProductionStage {
    pub fn terminal(self) -> bool { matches!(self, Self::Completed | Self::Cancelled | Self::Abandoned) }
    pub fn key(self) -> &'static str { match self {
        Self::Collect => "collect", Self::ToBench => "to-bench", Self::Working => "working",
        Self::Deliver => "deliver", Self::Returning => "returning", Self::Completed => "completed",
        Self::Cancelled => "cancelled", Self::Abandoned => "abandoned",
        Self::ReturnProducts => "return-products", Self::ReturnTool => "return-tool",
    }}
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductionOrder {
    pub id: u64, pub building: u64, pub recipe: u16, pub batches: u32, pub worker: ActorRef,
    pub stage: ProductionStage, pub paused: bool,
    pub reserved: Inventory, pub cargo_in: Inventory, pub cargo_out: Inventory, pub tool: Option<Equipment>,
    pub completed_batches: u32, pub labor_ticks: u64,
    pub wage_escrow: u64, pub wages_paid: u64,
    pub cargo_at: Pos, pub route: Option<RoutePlan>, pub retry_at: u64, pub path_failures: u8,
    pub observed_hp: u16, pub blocked: String,
    pub started_tick: u64, pub ended_tick: Option<u64>, pub recovered: bool,
}
binary_struct!(ProductionOrder { id, building, recipe, batches, worker, stage, paused, reserved, cargo_in, cargo_out,
    tool, completed_batches, labor_ticks, wage_escrow, wages_paid, cargo_at, route, retry_at, path_failures,
    observed_hp, blocked, started_tick, ended_tick, recovered });
impl ProductionOrder {
    pub fn has_cargo(&self) -> bool { !self.cargo_in.stacks.is_empty() || !self.cargo_out.stacks.is_empty() || self.tool.is_some() }
    pub fn cargo_mass(&self, catalog: &Catalog) -> u64 {
        catalog.inventory_mass(&self.cargo_in) + catalog.inventory_mass(&self.cargo_out)
            + self.tool.as_ref().map_or(0, |t| u64::from(catalog.items[t.item as usize].mass_g))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AtelierBook {
    pub workshops: BTreeMap<u64, Workshop>, pub orders: BTreeMap<u64, ProductionOrder>,
}
binary_struct!(AtelierBook { workshops, orders });
impl AtelierBook {
    pub fn active_for(&self, worker: ActorRef) -> Option<&ProductionOrder> {
        self.orders.values().find(|j| j.worker == worker && !j.stage.terminal())
    }
    pub fn busy_building(&self, building: u64) -> bool {
        self.orders.values().any(|j| j.building == building && !j.stage.terminal())
    }
    pub fn reserved_at(&self, building: u64) -> Result<Inventory> {
        let mut total = Inventory::default();
        for order in self.orders.values().filter(|j| j.building == building) {
            for (&item, &n) in &order.reserved.stacks { total.add(item, n)?; }
        }
        Ok(total)
    }
    pub fn available_at(&self, building: u64) -> Result<Inventory> {
        let mut free = self.workshops.get(&building).ok_or_else(|| Error::invalid("workshop is not rented"))?.input.clone();
        for (item, n) in self.reserved_at(building)?.stacks { free.remove(item, n)?; }
        Ok(free)
    }
    pub fn escrow_coins(&self) -> u64 { self.orders.values().map(|j| j.wage_escrow).sum() }
    pub fn player_cargo_mass(&self, catalog: &Catalog) -> u64 {
        self.orders.values().filter(|j| j.worker == ActorRef::Player && !j.stage.terminal()).map(|j| j.cargo_mass(catalog)).sum()
    }
}

/// Small explicit tool rule, not a scripting language. Other recipes use installed fixtures.
pub fn required_tool(catalog: &Catalog, recipe: u16) -> Result<Option<ItemId>> {
    let r = catalog.recipes.get(recipe as usize).ok_or_else(|| Error::invalid("unknown production recipe"))?;
    if r.station == "sawmill" || r.key == "split_firewood" { Ok(Some(catalog.item_id("axe")?)) }
    else { Ok(None) }
}
pub fn recipe_inputs(catalog: &Catalog, recipe: u16, batches: u32) -> Result<Inventory> {
    if batches == 0 { return Ok(Inventory::default()); }
    let r = catalog.recipes.get(recipe as usize).ok_or_else(|| Error::invalid("unknown production recipe"))?;
    let rows = r.inputs.iter().map(|&(item, n)| n.checked_mul(batches).map(|v| (item, v))
        .ok_or_else(|| Error::invalid("production quantity overflow"))).collect::<Result<Vec<_>>>()?;
    crate::resources::quantities(&rows)
}
pub fn recipe_outputs(catalog: &Catalog, recipe: u16, batches: u32) -> Result<Inventory> {
    if batches == 0 { return Ok(Inventory::default()); }
    let r = catalog.recipes.get(recipe as usize).ok_or_else(|| Error::invalid("unknown production recipe"))?;
    let rows = r.outputs.iter().map(|&(item, n)| n.checked_mul(batches).map(|v| (item, v))
        .ok_or_else(|| Error::invalid("production quantity overflow"))).collect::<Result<Vec<_>>>()?;
    crate::resources::quantities(&rows)
}
