//! Adapt reusable production stages to the authoritative world, real workers and inventories.
use std::collections::{BTreeMap, BTreeSet};
use crate::{activity::ActorRef, atelier::*, game::Equipment, locomotion::{self, MotionStep},
    resources::transfer_all, society::Intent, types::*, Error, Game, Result};

impl Game {
    /// Source, working position and destination are different walkable indoor cells.
    pub fn workshop_positions(&self, building: u64) -> Result<(Pos, Pos, Pos)> {
        let b = self.economy.buildings.iter().find(|b| b.id == building)
            .ok_or_else(|| Error::invalid("workshop building no longer exists"))?;
        if b.kind != "workshop" || b.station.is_empty() || b.width < 7 || b.height < 6 {
            return Err(Error::invalid("building has no supported workshop layout"));
        }
        Ok((b.origin.offset(1, 4), b.origin.offset(3, 2), b.origin.offset(5, 4)))
    }
    fn workshop_door(&self, building: u64) -> Result<Pos> {
        self.economy.buildings.iter().find(|b| b.id == building).map(|b| b.door)
            .ok_or_else(|| Error::invalid("workshop building no longer exists"))
    }
    fn require_workshop_access(&self, building: u64, active_lease: bool) -> Result<()> {
        let shop = self.ateliers.workshops.get(&building).ok_or_else(|| Error::invalid("rent this workshop first"))?;
        if active_lease && self.minute() >= shop.paid_until_minute { return Err(Error::invalid("workshop lease expired; renew or recover your property")); }
        if active_lease { self.workshop_positions(building)?; }
        let recovery_door=self.workshop_door(building).unwrap_or(shop.last_known_door);
        self.require_near(recovery_door, 8)
    }
    pub(crate) fn rent_workshop(&mut self, building: u64, days: u8) -> Result<String> {
        if !(1..=7).contains(&days) { return Err(Error::invalid("rent must cover 1..=7 days")); }
        self.workshop_positions(building)?;
        let b = self.economy.buildings.iter().find(|b| b.id == building).expect("validated building");
        if b.condition == 0 { return Err(Error::invalid("the building is ruined")); }
        self.require_near(b.door, 4)?;
        if !self.ateliers.workshops.contains_key(&building) && self.ateliers.workshops.len() >= MAX_WORKSHOPS {
            return Err(Error::invalid("rented workshop budget exhausted"));
        }
        let fee = RENT_PER_DAY * u64::from(days);
        if self.player.coins < fee { return Err(Error::invalid("insufficient coins for prepaid rent")); }
        let treasury = self.economy.settlements[b.settlement].treasury.checked_add(fee)
            .ok_or_else(|| Error::invalid("landlord treasury overflow"))?;
        let until = self.ateliers.workshops.get(&building).map_or(self.minute(), |s| s.paid_until_minute.max(self.minute()))
            .checked_add(u64::from(days) * MINUTES_PER_DAY).ok_or_else(|| Error::invalid("lease date overflow"))?;
        let town = b.settlement; let last_known_door=b.door;
        self.player.coins -= fee; self.economy.settlements[town].treasury = treasury;
        self.ateliers.workshops.entry(building).or_insert_with(|| Workshop { building, last_known_door, paid_until_minute: until,
            input: Inventory::default(), output: Inventory::default(), tool: None }).paid_until_minute = until;
        Ok(format!("Workshop #{building} rented until game minute {until}. Paid {fee}; prepaid service rent is not refundable."))
    }
    pub(crate) fn leave_workshop(&mut self, building: u64) -> Result<String> {
        self.require_workshop_access(building, false)?;
        let shop = &self.ateliers.workshops[&building];
        if self.ateliers.busy_building(building) || !shop.input.stacks.is_empty() || !shop.output.stacks.is_empty() || shop.tool.is_some()
            || self.ateliers.orders.values().any(|j| j.building == building && (!j.recovered || j.has_cargo() || j.wage_escrow > 0)) {
            return Err(Error::invalid("finish or cancel orders, claim funds, and empty both stores and the tool rack first"));
        }
        self.ateliers.workshops.remove(&building);
        Ok("Workshop released. Previously paid rent is not refunded.".into())
    }
    pub(crate) fn workshop_transfer(&mut self, building: u64, item: ItemId, quantity: u32, mode: u8) -> Result<String> {
        self.require_workshop_access(building, mode == 0)?;
        if quantity == 0 || quantity > 10000 || mode > 2 || item as usize >= self.catalog.items.len() {
            return Err(Error::invalid("invalid workshop inventory transfer"));
        }
        let cost = crate::resources::quantities(&[(item, quantity)])?;
        let mut shop = self.ateliers.workshops[&building].clone();
        let mut bag = self.player.inventory.clone();
        if mode == 0 {
            transfer_all(&mut bag, &mut shop.input, &cost)?;
            if self.catalog.inventory_mass(&shop.input) > STORE_CAPACITY_G { return Err(Error::invalid("input store exceeds 500 kg")); }
        } else {
            if mode == 1 && self.ateliers.available_at(building)?.count(item) < quantity {
                return Err(Error::invalid("those input materials are reserved by an order"));
            }
            self.can_receive(item, quantity)?;
            let source = if mode == 1 { &mut shop.input } else { &mut shop.output };
            transfer_all(source, &mut bag, &cost)?;
        }
        self.player.inventory = bag;
        self.ateliers.workshops.insert(building, shop);
        Ok("Workshop inventory transferred atomically; reservations are not duplicate goods.".into())
    }
    pub(crate) fn workshop_tool(&mut self, building: u64, install: bool) -> Result<String> {
        self.require_workshop_access(building, install)?;
        let shop = self.ateliers.workshops.get(&building).expect("validated lease");
        if install {
            if shop.tool.is_some() { return Err(Error::invalid("tool rack is occupied")); }
            let tool = self.player.equipment.clone().ok_or_else(|| Error::invalid("equip the tool before installing it"))?;
            if self.catalog.items[tool.item as usize].group != "tool" { return Err(Error::invalid("equipped item is not a tool")); }
            if self.ateliers.busy_building(building) { return Err(Error::invalid("finish the active order before changing its tool rack")); }
            self.player.equipment = None;
            self.ateliers.workshops.get_mut(&building).expect("lease exists").tool = Some(tool);
        } else {
            if self.ateliers.busy_building(building) { return Err(Error::invalid("tool belongs to an active work reservation")); }
            let tool = shop.tool.clone().ok_or_else(|| Error::invalid("tool rack is empty"))?;
            if self.player.spare_equipment.len() >= 32 || self.carried_mass() + u64::from(self.catalog.items[tool.item as usize].mass_g) > self.carry_limit() {
                return Err(Error::invalid("no capacity for the worn tool"));
            }
            self.player.spare_equipment.push(tool);
            self.ateliers.workshops.get_mut(&building).expect("lease exists").tool = None;
        }
        Ok("Tool ownership transferred with its existing durability.".into())
    }
    pub fn production_preview(&self, building: u64, recipe: u16, batches: u32, worker: ActorRef) -> Result<String> {
        self.check_production(building, recipe, batches, worker)?;
        let r = &self.catalog.recipes[recipe as usize];
        Ok(format!("{} x{batches}: {} labour minutes; {} copper reserved for wages. Materials remain in input storage until collected.",
            r.name, u64::from(r.minutes) * u64::from(batches), if worker == ActorRef::Player { 0 } else { u64::from(r.minutes) * u64::from(batches) }))
    }
    fn check_production(&self, building: u64, recipe: u16, batches: u32, worker: ActorRef) -> Result<()> {
        self.require_workshop_access(building, true)?;
        if batches == 0 || batches > 20 { return Err(Error::invalid("physical production supports 1..=20 batches per order")); }
        if self.ateliers.orders.len() >= MAX_PRODUCTION_ORDERS
            || self.ateliers.orders.values().filter(|j| !j.stage.terminal()).count() >= MAX_ACTIVE_PRODUCTION {
            return Err(Error::invalid("production history or active-order budget exhausted"));
        }
        if self.ateliers.busy_building(building) || self.ateliers.active_for(worker).is_some() {
            return Err(Error::invalid("work position or worker is already reserved"));
        }
        let b = self.economy.buildings.iter().find(|b| b.id == building).expect("validated workshop");
        let r = self.catalog.recipes.get(recipe as usize).ok_or_else(|| Error::invalid("unknown production recipe"))?;
        if b.condition == 0 || (r.station != "hand" && r.station != b.station) {
            return Err(Error::invalid("recipe does not match this usable workstation"));
        }
        let input = recipe_inputs(&self.catalog, recipe, batches)?;
        let output = recipe_outputs(&self.catalog, recipe, batches)?;
        let free = self.ateliers.available_at(building)?;
        if input.stacks.iter().any(|(&i, &n)| free.count(i) < n) { return Err(Error::invalid("workshop input stock is missing ingredients")); }
        let shop = &self.ateliers.workshops[&building];
        let tool_mass = if let Some(item) = required_tool(&self.catalog, recipe)? {
            let tool = shop.tool.as_ref().filter(|t| t.item == item && u32::from(t.durability) >= batches)
                .ok_or_else(|| Error::invalid("install the required tool with enough remaining durability"))?;
            u64::from(self.catalog.items[tool.item as usize].mass_g)
        } else { 0 };
        if self.catalog.inventory_mass(&shop.output) + self.catalog.inventory_mass(&output) > STORE_CAPACITY_G {
            return Err(Error::invalid("output store has insufficient capacity"));
        }
        let cargo_mass = self.catalog.inventory_mass(&input).max(self.catalog.inventory_mass(&output)) + tool_mass;
        match worker {
            ActorRef::Player => {
                if self.player.sleeping || self.player.hp < 20 || self.player.hunger >= 850 || !self.player.crafting.is_empty() {
                    return Err(Error::invalid("player needs to be available, healthy, fed, and not already crafting"));
                }
                if self.carried_mass() + cargo_mass > self.carry_limit() { return Err(Error::invalid("player cannot carry this material batch")); }
            }
            ActorRef::Person(id) => {
                let p = self.society.person(id).ok_or_else(|| Error::invalid("worker does not exist"))?;
                if !p.adult(self.minute()/1440) || p.hp < 20 || p.hunger >= 850 || p.fatigue >= 950 || p.player_trust < -20
                    || p.settlement != b.settlement || p.position.tile().manhattan(b.door) > 256 {
                    return Err(Error::invalid("worker is not a willing, available local adult"));
                }
                if self.work.orders.values().any(|j| j.hired_npc == Some(id) && !j.status.terminal()) {
                    return Err(Error::invalid("worker is already assigned to construction"));
                }
                if cargo_mass + self.catalog.inventory_mass(&p.inventory) > NPC_CARGO_CAPACITY_G {
                    return Err(Error::invalid("worker cannot carry this material batch"));
                }
                let wages = u64::from(r.minutes) * u64::from(batches);
                if self.player.coins < wages || p.coins.checked_add(wages).is_none() {
                    return Err(Error::invalid("cannot reserve the worker's full labour wage"));
                }
            }
        }
        Ok(())
    }
    pub(crate) fn start_production(&mut self, building: u64, recipe: u16, batches: u32, worker: ActorRef) -> Result<String> {
        self.check_production(building, recipe, batches, worker)?;
        let reserved = recipe_inputs(&self.catalog, recipe, batches)?;
        let wages = if worker == ActorRef::Player { 0 } else { u64::from(self.catalog.recipes[recipe as usize].minutes) * u64::from(batches) };
        let (position, hp) = self.production_actor(worker).ok_or_else(|| Error::invalid("worker disappeared"))?;
        let id = self.next_id;
        let order = ProductionOrder { id, building, recipe, batches, worker, stage: ProductionStage::Collect,
            paused: false, reserved, cargo_in: Inventory::default(), cargo_out: Inventory::default(), tool: None,
            completed_batches: 0, labor_ticks: 0, wage_escrow: wages, wages_paid: 0, cargo_at: position.tile(),
            route: None, retry_at: self.tick, path_failures: 0, observed_hp: hp, blocked: String::new(), started_tick: self.tick,
            ended_tick: None, recovered: false };
        self.player.coins -= wages; self.next_id += 1;
        self.ateliers.orders.insert(id, order);
        if worker == ActorRef::Player {
            self.pause_player_work(); self.interrupt_approach("Production took over player movement.");
            self.player.dx = 0; self.player.dy = 0;
        }
        Ok(format!("Production #{id} reserved a work slot and ingredients. No goods have moved yet."))
    }
    pub(crate) fn pause_player_production(&mut self) {
        for j in self.ateliers.orders.values_mut().filter(|j| j.worker == ActorRef::Player && !j.stage.terminal()) {
            j.paused = true; j.route = None; j.blocked = "Paused by direct player control.".into();
        }
    }
    pub(crate) fn pause_production(&mut self, id: u64, paused: bool) -> Result<String> {
        let j = self.ateliers.orders.get(&id).ok_or_else(|| Error::invalid("unknown production order"))?;
        if j.stage.terminal() { return Err(Error::invalid("terminal production cannot be resumed")); }
        if !paused && j.worker == ActorRef::Player && !self.player.crafting.is_empty() {
            return Err(Error::invalid("finish or cancel personal crafting first"));
        }
        let worker = j.worker;
        let hp = self.production_actor(worker).map_or(0, |(_, hp)| hp);
        if !paused && hp == 0 { return Err(Error::invalid("worker is no longer able to continue")); }
        if !paused && worker == ActorRef::Player {
            self.pause_player_work(); self.interrupt_approach("Production resumed.");
            self.player.dx = 0; self.player.dy = 0; self.player.sleeping = false;
        }
        let j = self.ateliers.orders.get_mut(&id).expect("validated order");
        j.paused = paused; j.route = None; j.path_failures = 0; j.retry_at = self.tick; j.observed_hp = hp;
        j.blocked = if paused { "Paused by owner.".into() } else { String::new() };
        Ok(if paused { "Production paused; property stays where it is." } else { "Production resumed under current conditions." }.into())
    }
    pub(crate) fn cancel_production(&mut self, id: u64) -> Result<String> {
        let j = self.ateliers.orders.get_mut(&id).ok_or_else(|| Error::invalid("unknown production order"))?;
        if j.stage.terminal() { return Err(Error::invalid("production already ended; claim remaining property instead")); }
        if matches!(j.stage, ProductionStage::Returning | ProductionStage::ReturnProducts) {
            return Err(Error::invalid("cancellation is already returning property; resume it instead of cancelling again"));
        }
        j.reserved = Inventory::default(); j.route = None; j.path_failures = 0; j.retry_at = self.tick;
        if j.has_cargo() {
            j.stage = ProductionStage::Returning; j.paused = false;
            j.blocked = "Cancellation requested; remaining inputs and produced goods must be carried back.".into();
        } else {
            j.stage = ProductionStage::Cancelled; j.ended_tick = Some(self.tick); j.paused = false;
            j.blocked = "Cancelled before pickup. Claim unused wages.".into();
        }
        Ok("Cancellation does not recreate consumed batches. Existing products remain products.".into())
    }
    pub(crate) fn claim_production(&mut self, id: u64) -> Result<String> {
        let j = self.ateliers.orders.get(&id).ok_or_else(|| Error::invalid("unknown production order"))?;
        if !j.stage.terminal() || j.recovered { return Err(Error::invalid("order is not ready to claim or was already claimed")); }
        let at = if j.stage == ProductionStage::Abandoned { j.cargo_at } else { self.workshop_door(j.building).or_else(|_|self.ateliers.workshops.get(&j.building).map(|s|s.last_known_door).ok_or_else(||Error::invalid("recovery location missing")))? };
        self.require_near(at, if j.stage == ProductionStage::Abandoned { 3 } else { 8 })?;
        let mut bag = self.player.inventory.clone();
        for cargo in [&j.cargo_in, &j.cargo_out] {
            for (&item, &n) in &cargo.stacks { bag.add(item, n)?; }
        }
        let extra_tool = j.tool.as_ref().map_or(0, |t| u64::from(self.catalog.items[t.item as usize].mass_g));
        if self.catalog.inventory_mass(&bag) + self.equipment_mass() + self.ateliers.player_cargo_mass(&self.catalog) + extra_tool > self.carry_limit()
            || (j.tool.is_some() && self.player.spare_equipment.len() >= 32) {
            return Err(Error::invalid("no carrying capacity; unclaimed cargo and funds remain intact"));
        }
        let coins = self.player.coins.checked_add(j.wage_escrow).ok_or_else(|| Error::invalid("wallet overflow"))?;
        self.player.inventory = bag; self.player.coins = coins;
        if let Some(tool) = &j.tool { self.player.spare_equipment.push(tool.clone()); }
        let j = self.ateliers.orders.get_mut(&id).expect("validated claim");
        j.cargo_in = Inventory::default(); j.cargo_out = Inventory::default(); j.tool = None;
        j.wage_escrow = 0; j.recovered = true;
        Ok("Remaining property and unused wages claimed exactly once. Earned wages are not refunded.".into())
    }

    fn production_actor(&self, worker: ActorRef) -> Option<(Position, u16)> {
        match worker { ActorRef::Player => Some((self.player.position, self.player.hp)),
            ActorRef::Person(id) => self.society.person(id).map(|p| (p.position, p.hp)) }
    }
    fn set_production_position(&mut self, worker: ActorRef, position: Position) {
        match worker {
            ActorRef::Player => {
                let old = self.player.position;
                if old != position { self.player.facing = Pos::new((position.x-old.x).signum(), (position.y-old.y).signum()); }
                self.player.position = position;
            }
            ActorRef::Person(id) => if let Some(p) = self.society.person_mut(id) { p.position = position; p.path.clear(); },
        }
    }
    pub(crate) fn production_assignments(&self) -> BTreeMap<u64, Pos> {
        let mut assignments = BTreeMap::new();
        for j in self.ateliers.orders.values().filter(|j| !j.stage.terminal() && !j.paused) {
            let ActorRef::Person(id) = j.worker else { continue; };
            if let Ok((source, bench, output)) = self.workshop_positions(j.building) {
                assignments.insert(id, match j.stage {
                    ProductionStage::Collect | ProductionStage::Returning | ProductionStage::ReturnTool => source,
                    ProductionStage::Deliver | ProductionStage::ReturnProducts => output, _ => bench,
                });
            }
        }
        assignments
    }
    pub(crate) fn production_motion_exclusions(&self) -> BTreeSet<u64> {
        self.production_assignments().keys().copied().filter(|id|
            self.society.person(*id).is_some_and(|p| p.intent == Intent::Work)).collect()
    }
    pub(crate) fn advance_production(&mut self) -> Result<()> {
        let ids: Vec<_> = self.ateliers.orders.iter().filter(|(_, j)| !j.stage.terminal()).map(|(&id, _)| id).collect();
        // At most two new searches per tick; movement of already-planned routes is cheap.
        let mut path_budget = 2_u8;
        for id in ids {
            let mut order = self.ateliers.orders.remove(&id).expect("stable order set");
            if let Err(error) = self.step_production(&mut order, &mut path_budget) {
                order.blocked = error.to_string(); order.route = None; order.retry_at = self.tick + 120;
            }
            self.ateliers.orders.insert(id, order);
        }
        Ok(())
    }
    fn step_production(&mut self, j: &mut ProductionOrder, path_budget: &mut u8) -> Result<()> {
        let Some((mut position, hp)) = self.production_actor(j.worker) else {
            self.abandon_production(j, "Worker disappeared; property remains at the last known cargo location."); return Ok(());
        };
        // Death is processed even when paused, so an old carrier cannot retain remote property.
        j.cargo_at = position.tile();
        if hp == 0 { self.abandon_production(j, "Worker died; recover cargo at its actual last location."); return Ok(()); }
        if j.paused { return Ok(()); }
        if hp < j.observed_hp {
            j.paused = true; j.observed_hp = hp; j.blocked = "Worker was injured; explicit resume is required.".into(); return Ok(());
        }
        if self.tick < j.retry_at { return Ok(()); }
        let (source, bench, output) = match self.workshop_positions(j.building) {
            Ok(p) => p,
            Err(_) => { self.abandon_production(j, "Building disappeared; uncollected stock stays with its owner, carried property stays here."); return Ok(()); }
        };
        let shop = self.ateliers.workshops.get(&j.building).ok_or_else(|| Error::invalid("workshop lease record missing"))?;
        let b = self.economy.buildings.iter().find(|b| b.id == j.building).expect("validated layout");
        if !matches!(j.stage, ProductionStage::Returning | ProductionStage::ReturnProducts | ProductionStage::ReturnTool | ProductionStage::Deliver) && (self.minute() >= shop.paid_until_minute || b.condition == 0) {
            return Err(Error::invalid("lease expired or building ruined; renew or cancel and return property"));
        }
        let at = position.tile();
        if self.atlas.index(at).is_some_and(|i| self.atlas.cells[i].fire > 100)
            || self.weather.at(&self.atlas, at).kind.hazardous() {
            return Err(Error::invalid("environmental danger prevents production or transport"));
        }
        match j.worker {
            ActorRef::Player => {
                if self.player.sleeping || self.player.hunger >= 850 || self.player.attack_ready > self.tick || self.player.dodge_until > self.tick {
                    return Err(Error::invalid("player is resting, hungry or in combat"));
                }
            }
            ActorRef::Person(id) => {
                let p = self.society.person(id).expect("worker exists");
                if p.intent != Intent::Work || p.hunger >= 850 || p.fatigue >= 950 || !p.adult(self.minute()/1440) {
                    return Err(Error::invalid("worker is following personal needs or a non-work schedule"));
                }
            }
        }
        j.cargo_at = at;
        let destination = match j.stage {
            ProductionStage::Collect | ProductionStage::Returning | ProductionStage::ReturnTool => source,
            ProductionStage::ToBench | ProductionStage::Working => bench,
            ProductionStage::Deliver | ProductionStage::ReturnProducts => output,
            _ => return Ok(()),
        };
        if let ActorRef::Person(id) = j.worker {
            if let Some(p)=self.society.person_mut(id) {p.destination=destination;}
        }
        if position != Position::at(destination) {
            if j.route.as_ref().is_none_or(|r| r.destination != destination) {
                if *path_budget == 0 { j.blocked = "Waiting for this tick's path-search budget.".into(); return Ok(()); }
                *path_budget -= 1;
                match locomotion::approach_path(&self.atlas, &self.stream, position, destination, 0) {
                    Ok(route) => j.route = Some(route),
                    Err(error) => {
                        j.path_failures = j.path_failures.saturating_add(1);
                        if j.path_failures >= 6 { j.paused = true; }
                        return Err(error);
                    }
                }
            }
            let speed = if j.worker == ActorRef::Player { 14u32 } else { 10u32 };
            let speed = (speed * u32::from(self.weather.at(&self.atlas, at).kind.travel_permille()) / 1000).max(1) as u16;
            let moved = locomotion::advance_route(&self.atlas, &self.stream, j.route.as_mut().expect("planned route"), &mut position, speed);
            self.set_production_position(j.worker, position); j.cargo_at = position.tile();
            if moved == MotionStep::Obstructed { j.route = None; return Err(Error::invalid("route obstructed; replanning after a bounded delay")); }
            j.blocked.clear();
            if moved != MotionStep::Arrived { return Ok(()); }
        }
        j.route = None; j.path_failures = 0; j.blocked.clear();
        match j.stage {
            ProductionStage::Collect => {
                let mut shop = self.ateliers.workshops[&j.building].clone();
                let mut cargo = j.cargo_in.clone();
                let tool = if let Some(item) = required_tool(&self.catalog, j.recipe)? {
                    Some(shop.tool.take().filter(|t| t.item == item && u32::from(t.durability) >= j.batches)
                        .ok_or_else(|| Error::invalid("reserved tool is missing or too worn"))?)
                } else { None };
                transfer_all(&mut shop.input, &mut cargo, &j.reserved)?;
                let mass = self.catalog.inventory_mass(&cargo) + tool.as_ref().map_or(0, |t| u64::from(self.catalog.items[t.item as usize].mass_g));
                let (other, limit) = match j.worker {
                    ActorRef::Player => (self.carried_mass(), self.carry_limit()),
                    ActorRef::Person(id) => (self.catalog.inventory_mass(&self.society.person(id).expect("worker exists").inventory), NPC_CARGO_CAPACITY_G),
                };
                if other + mass > limit { return Err(Error::invalid("carrier capacity changed before pickup")); }
                self.ateliers.workshops.insert(j.building, shop);
                j.cargo_in = cargo; j.tool = tool; j.reserved = Inventory::default(); j.stage = ProductionStage::ToBench;
            }
            ProductionStage::ToBench => j.stage = ProductionStage::Working,
            ProductionStage::Working => self.production_labor(j)?,
            ProductionStage::Returning | ProductionStage::ReturnTool => {
                let mut shop = self.ateliers.workshops[&j.building].clone();
                let mut incoming = j.cargo_in.clone();
                let input_cost = incoming.clone();
                transfer_all(&mut incoming, &mut shop.input, &input_cost)?;
                if self.catalog.inventory_mass(&shop.input) > STORE_CAPACITY_G {
                    return Err(Error::invalid("input store full; carrier retains all return materials"));
                }
                if j.tool.is_some() && shop.tool.is_some() { return Err(Error::invalid("tool return rack is occupied")); }
                if j.tool.is_some() { shop.tool = j.tool.clone(); }
                self.ateliers.workshops.insert(j.building, shop);
                j.cargo_in = incoming; j.tool = None;
                if j.stage == ProductionStage::ReturnTool { j.stage = ProductionStage::Deliver; }
                else if !j.cargo_out.stacks.is_empty() { j.stage = ProductionStage::ReturnProducts; }
                else { j.stage = ProductionStage::Cancelled; j.ended_tick = Some(self.tick); }
            }
            ProductionStage::Deliver | ProductionStage::ReturnProducts => {
                if !j.cargo_in.stacks.is_empty() || j.tool.is_some() { return Err(Error::invalid("return inputs and tools before product delivery")); }
                let mut shop = self.ateliers.workshops[&j.building].clone();
                let mut outgoing = j.cargo_out.clone(); let cost = outgoing.clone();
                transfer_all(&mut outgoing, &mut shop.output, &cost)?;
                if self.catalog.inventory_mass(&shop.output) > STORE_CAPACITY_G {
                    return Err(Error::invalid("output store full; carrier keeps products until room is available"));
                }
                self.ateliers.workshops.insert(j.building, shop);
                j.cargo_out = outgoing;
                j.stage = if j.stage == ProductionStage::Deliver { ProductionStage::Completed } else { ProductionStage::Cancelled };
                j.ended_tick = Some(self.tick); j.blocked = "Delivered actual goods. Claim any remaining funds.".into();
            }
            _ => {}
        }
        Ok(())
    }
    fn production_labor(&mut self, j: &mut ProductionOrder) -> Result<()> {
        let r = &self.catalog.recipes[j.recipe as usize];
        let batch_ticks = u64::from(r.minutes) * TICKS_PER_MINUTE;
        if batch_ticks == 0 { return Err(Error::invalid("zero-duration physical recipe")); }
        let next_labor = j.labor_ticks + 1;
        let finish_batch = next_labor % batch_ticks == 0;
        let wage_due = if j.worker == ActorRef::Player { 0 } else { next_labor.div_ceil(TICKS_PER_MINUTE) };
        let pay = wage_due.checked_sub(j.wages_paid).ok_or_else(|| Error::invalid("wage progress regressed"))?;
        if pay > j.wage_escrow { return Err(Error::invalid("reserved wages exhausted")); }
        let new_wallet = if let ActorRef::Person(id) = j.worker {
            Some(self.society.person(id).expect("worker exists").coins.checked_add(pay).ok_or_else(|| Error::invalid("worker wallet overflow"))?)
        } else { None };
        if finish_batch {
            let inputs = recipe_inputs(&self.catalog, j.recipe, 1)?;
            let outputs = recipe_outputs(&self.catalog, j.recipe, 1)?;
            let mut remaining = j.cargo_in.clone(); let mut products = j.cargo_out.clone();
            for (&item, &n) in &inputs.stacks { remaining.remove(item, n)?; }
            for (&item, &n) in &outputs.stacks { products.add(item, n)?; }
            let input_g = self.catalog.inventory_mass(&inputs); let output_g = self.catalog.inventory_mass(&outputs);
            if output_g > input_g { return Err(Error::invalid("recipe produces more material than its tracked inputs")); }
            if required_tool(&self.catalog, j.recipe)?.is_some() && j.tool.as_ref().is_none_or(|t| t.durability == 0) {
                return Err(Error::invalid("carried production tool is missing or broken"));
            }
            let produced = self.economy.ledger.produced_g.checked_add(output_g).ok_or_else(|| Error::invalid("production ledger overflow"))?;
            let waste = self.economy.ledger.process_waste_g.checked_add(input_g-output_g).ok_or_else(|| Error::invalid("waste ledger overflow"))?;
            let consumed = self.economy.ledger.consumed_g.checked_add(
                j.tool.as_ref().filter(|t| t.durability == 1).map_or(0, |t| u64::from(self.catalog.items[t.item as usize].mass_g)))
                .ok_or_else(|| Error::invalid("tool-consumption ledger overflow"))?;
            j.cargo_in = remaining; j.cargo_out = products;
            self.economy.ledger.consumed_g = consumed;
            self.economy.ledger.produced_g = produced; self.economy.ledger.process_waste_g = waste;
            if let Some(tool) = &mut j.tool {
                tool.durability -= 1;
                if tool.durability == 0 {
                    j.tool = None;
                }
            }
            j.completed_batches += 1;
        }
        if let (ActorRef::Person(id), Some(wallet)) = (j.worker, new_wallet) { self.society.person_mut(id).expect("worker exists").coins = wallet; }
        j.labor_ticks = next_labor; j.wages_paid = wage_due; j.wage_escrow -= pay;
        if j.completed_batches == j.batches { j.stage = if j.tool.is_some() { ProductionStage::ReturnTool } else { ProductionStage::Deliver }; }
        Ok(())
    }
    fn abandon_production(&self, j: &mut ProductionOrder, reason: &str) {
        j.reserved = Inventory::default(); j.route = None; j.paused = false;
        j.stage = ProductionStage::Abandoned; j.ended_tick = Some(self.tick); j.blocked = reason.into();
    }
    pub(crate) fn validate_ateliers(&self) -> Result<()> {
        if self.ateliers.workshops.len() > MAX_WORKSHOPS || self.ateliers.orders.len() > MAX_PRODUCTION_ORDERS
            || self.ateliers.orders.values().filter(|j| !j.stage.terminal()).count() > MAX_ACTIVE_PRODUCTION {
            return Err(Error::invalid("workshop or production budget exceeded"));
        }
        let mut workers = BTreeSet::new(); let mut slots = BTreeSet::new();
        let validate_tool = |t: &Equipment| -> Result<()> {
            let d = self.catalog.items.get(t.item as usize).ok_or_else(|| Error::invalid("unknown workshop tool"))?;
            if d.group != "tool" || t.durability == 0 || t.durability > d.durability { return Err(Error::invalid("invalid workshop tool durability")); }
            Ok(())
        };
        for (&id, shop) in &self.ateliers.workshops {
            if id != shop.building || self.atlas.index(shop.last_known_door).is_none() { return Err(Error::invalid("workshop identity mismatch")); }
            shop.input.validate(&self.catalog)?; shop.output.validate(&self.catalog)?;
            if let Some(t) = &shop.tool { validate_tool(t)?; }
            if self.catalog.inventory_mass(&shop.input) > STORE_CAPACITY_G || self.catalog.inventory_mass(&shop.output) > STORE_CAPACITY_G {
                return Err(Error::invalid("workshop storage capacity exceeded"));
            }
            self.ateliers.available_at(id)?;
        }
        for (&id, j) in &self.ateliers.orders {
            let r = self.catalog.recipes.get(j.recipe as usize).ok_or_else(|| Error::invalid("unknown physical production recipe"))?;
            if id != j.id || id >= self.next_id || (!self.ateliers.workshops.contains_key(&j.building) && (!j.stage.terminal() || !j.recovered))
                || j.batches == 0 || j.batches > 20 || j.completed_batches > j.batches || r.minutes == 0
                || j.labor_ticks > u64::from(r.minutes) * TICKS_PER_MINUTE * u64::from(j.batches)
                || j.completed_batches != (j.labor_ticks / (u64::from(r.minutes) * TICKS_PER_MINUTE)) as u32
                || self.atlas.index(j.cargo_at).is_none() || j.started_tick > self.tick || j.ended_tick.is_some_and(|t| t > self.tick)
                || j.stage.terminal() != j.ended_tick.is_some() || j.blocked.len() > 4096 || j.observed_hp > 100 || j.path_failures > 6 {
                return Err(Error::invalid("invalid production lifecycle state"));
            }
            if !j.stage.terminal() && (!workers.insert(j.worker) || !slots.insert(j.building)) {
                return Err(Error::invalid("worker or work position reserved twice"));
            }
            if !j.stage.terminal() {
                if let ActorRef::Person(worker) = j.worker {
                    if self.work.orders.values().any(|order|order.hired_npc==Some(worker)&&!order.status.terminal()) {
                        return Err(Error::invalid("worker has both a construction and a production reservation"));
                    }
                }
            }
            if j.stage == ProductionStage::Completed && j.completed_batches != j.batches {
                return Err(Error::invalid("completed order has unfinished batches"));
            }
            for bag in [&j.reserved, &j.cargo_in, &j.cargo_out] { bag.validate(&self.catalog)?; }
            if let Some(t) = &j.tool { validate_tool(t)?; }
            if let Some(t) = &j.tool {
                if required_tool(&self.catalog, j.recipe)? != Some(t.item) {
                    return Err(Error::invalid("carried tool does not belong to the recipe"));
                }
            }
            if !j.stage.terminal() && j.stage != ProductionStage::Collect
                && !matches!(j.stage, ProductionStage::Deliver | ProductionStage::ReturnProducts)
                && j.completed_batches < j.batches && required_tool(&self.catalog, j.recipe)?.is_some() && j.tool.is_none() {
                return Err(Error::invalid("active physical production lost its reserved tool"));
            }
            if matches!(j.stage, ProductionStage::ReturnTool | ProductionStage::Deliver) && j.completed_batches != j.batches {
                return Err(Error::invalid("unfinished order entered final delivery"));
            }
            if let Some(route) = &j.route { route.validate(&self.atlas)?; }
            let total_wage = if j.worker == ActorRef::Player { 0 } else { u64::from(r.minutes) * u64::from(j.batches) };
            if j.wages_paid != if j.worker == ActorRef::Player { 0 } else { j.labor_ticks.div_ceil(TICKS_PER_MINUTE) }
                || j.wage_escrow > total_wage.saturating_sub(j.wages_paid)
                || (!j.recovered && j.wage_escrow + j.wages_paid != total_wage)
                || (j.recovered && (!j.stage.terminal() || j.wage_escrow > 0 || j.has_cargo())) {
                return Err(Error::invalid("production wage or recovery ledger is inconsistent"));
            }
            if j.stage == ProductionStage::Collect {
                if j.reserved != recipe_inputs(&self.catalog, j.recipe, j.batches)? || j.has_cargo() || j.completed_batches != 0 || j.labor_ticks != 0 {
                    return Err(Error::invalid("uncollected reservation differs from its recipe"));
                }
            } else if !j.reserved.stacks.is_empty() { return Err(Error::invalid("collected or cancelled order still reserves input stock")); }
            if !j.stage.terminal() && j.stage != ProductionStage::Collect {
                if j.cargo_in != recipe_inputs(&self.catalog, j.recipe, if j.stage==ProductionStage::ReturnProducts {0} else {j.batches-j.completed_batches})?
                    || j.cargo_out != recipe_outputs(&self.catalog, j.recipe, j.completed_batches)? {
                    return Err(Error::invalid("physical cargo differs from completed and remaining batches"));
                }
            }
            if matches!(j.stage, ProductionStage::Completed | ProductionStage::Cancelled) && j.has_cargo() {
                return Err(Error::invalid("delivered production still owns physical cargo"));
            }
        }
        Ok(())
    }
}

impl Game {
    pub(crate) fn settle_production_carriers(&mut self) {
        let changes:Vec<_>=self.ateliers.orders.values().filter(|j|!j.stage.terminal()).map(|j|
            (j.id,self.production_actor(j.worker))).collect();
        for (id,actor) in changes {
            let j=self.ateliers.orders.get_mut(&id).expect("known production order");
            if let Some((position,_))=actor {j.cargo_at=position.tile();}
            if actor.is_none_or(|(_,hp)|hp==0) {
                j.reserved=Inventory::default();j.route=None;j.paused=false;j.stage=ProductionStage::Abandoned;
                j.ended_tick=Some(self.tick);j.blocked="Carrier lost. Recover tenant-owned goods at the recorded physical location.".into();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Action, Settings};
    // Unit fixture: move a real reserved input/tool into an isolated labour-stage order.
    // Full navigation and simulation are separately exercised in autonomy_production.rs.
    fn labour_fixture() -> (Game, ProductionOrder, u64) {
        let mut g=Game::new(Settings{seed:42,size_m:1024,active_radius:0,sandbox:false}).unwrap();
        let building=10008;let door=g.workshop_door(building).unwrap();g.player.position=Position::at(door);
        let log=g.catalog.item_id("log").unwrap();let axe=g.catalog.item_id("axe").unwrap();
        g.command(Action::RentWorkshop{building,days:1}).unwrap();g.command(Action::Buy{town:0,item:log,quantity:2}).unwrap();
        g.command(Action::WorkshopTransfer{building,item:log,quantity:2,mode:0}).unwrap();
        g.command(Action::Equip{item:axe}).unwrap();g.command(Action::WorkshopTool{building,install:true}).unwrap();
        let npc=g.society.people.iter().find(|p|p.settlement==0&&p.adult(g.minute()/1440)&&p.player_trust>=-20).unwrap().id;
        g.society.person_mut(npc).unwrap().position=Position::at(door);
        let recipe=g.catalog.recipe_id("saw_planks").unwrap();g.command(Action::StartProduction{building,recipe,batches:2,worker:ActorRef::Person(npc)}).unwrap();
        let id=*g.ateliers.orders.keys().next_back().unwrap();let mut j=g.ateliers.orders.remove(&id).unwrap();
        let shop=g.ateliers.workshops.get_mut(&building).unwrap();
        transfer_all(&mut shop.input,&mut j.cargo_in,&j.reserved).unwrap();j.reserved=Inventory::default();j.tool=shop.tool.take();j.stage=ProductionStage::Working;
        (g,j,npc)
    }
    #[test] fn wages_charge_only_started_labour_minutes_and_conserve_money() {
        let (mut g,mut j,npc)=labour_fixture();let coins=g.society.person(npc).unwrap().coins;let escrow=j.wage_escrow;
        for _ in 0..121 {g.production_labor(&mut j).unwrap();}
        assert_eq!(j.wages_paid,2);assert_eq!(j.wage_escrow,escrow-2);assert_eq!(g.society.person(npc).unwrap().coins,coins+2);
        assert_eq!(j.completed_batches,0);assert!(!j.cargo_in.stacks.is_empty());
    }
    #[test] fn unpaid_budget_failure_leaves_inputs_output_progress_and_wallet_unchanged() {
        let (mut g,mut j,npc)=labour_fixture();j.wage_escrow=0;
        let before=j.clone();let coins=g.society.person(npc).unwrap().coins;
        assert!(g.production_labor(&mut j).is_err());assert_eq!(j,before);assert_eq!(g.society.person(npc).unwrap().coins,coins);
    }
    #[test] fn batch_consumption_and_tool_wear_happen_only_after_real_labour() {
        let (mut g,mut j,_)=labour_fixture();let log=g.catalog.item_id("log").unwrap();let plank=g.catalog.item_id("plank").unwrap();
        let durability=j.tool.as_ref().unwrap().durability;let ticks=u64::from(g.catalog.recipes[j.recipe as usize].minutes)*120;
        for _ in 0..ticks-1 {g.production_labor(&mut j).unwrap();}
        assert_eq!(j.cargo_in.count(log),2);assert_eq!(j.cargo_out.count(plank),0);assert_eq!(j.tool.as_ref().unwrap().durability,durability);
        g.production_labor(&mut j).unwrap();assert_eq!(j.cargo_in.count(log),1);assert_eq!(j.cargo_out.count(plank),3);assert_eq!(j.tool.as_ref().unwrap().durability,durability-1);
    }
    #[test] fn return_capacity_failure_keeps_cargo_with_carrier() {
        let (mut g,mut j,npc)=labour_fixture();let source=g.workshop_positions(j.building).unwrap().0;
        g.society.person_mut(npc).unwrap().position=Position::at(source);g.society.person_mut(npc).unwrap().intent=Intent::Work;
        for w in &mut g.weather.cells {w.kind=crate::weather::WeatherKind::Clear;}
        for c in &mut g.atlas.cells{c.fire=0;}
        // Artificially full storage is a unit-test precondition, not a production transfer.
        let stone=g.catalog.item_id("stone").unwrap();let capacity=(STORE_CAPACITY_G/u64::from(g.catalog.items[stone as usize].mass_g)) as u32;
        g.ateliers.workshops.get_mut(&j.building).unwrap().input.add(stone,capacity).unwrap();
        j.stage=ProductionStage::Returning;let before=j.cargo_in.clone();let mut budget=2;
        assert!(g.step_production(&mut j,&mut budget).is_err());assert_eq!(j.cargo_in,before);assert!(j.tool.is_some());
    }
}
