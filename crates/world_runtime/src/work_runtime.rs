//! Thin integration of reusable work with gameplay. Domain effects are applied only on completion.
use std::collections::{BTreeMap, BTreeSet};
use crate::{
    actions::BuildKind, game::Structure, navigation::walkable, resources,
    society::Intent, terrain::*, types::*,
    waterworks::{IrrigationChannel, MAX_CHANNELS}, work::*, Game, Error, Result,
};

impl Game {
    fn work_terms(&self, spec: WorkSpec) -> Result<(String, Pos, Inventory, u32)> {
        let (title, at, rows, minutes): (String, Pos, &[(&str, u32)], u32) = match spec {
            WorkSpec::RepairRoad { road } => {
                let r = self.economy.roads.iter().find(|r| r.id == road)
                    .ok_or_else(|| Error::invalid("the road no longer exists"))?;
                let at = r.bridge_cell.map(|i| self.atlas.centre(i))
                    .unwrap_or(self.economy.settlements[r.from].center);
                (format!("Repair crossing #{road}"), at, &[("plank", 4), ("rope", 1)], 6)
            }
            WorkSpec::Construct { kind, at } => {
                let (cost, minutes): (&[(&str, u32)], u32) = match kind {
                    BuildKind::Campfire => (&[("firewood", 2), ("stone", 2)], 2),
                    BuildKind::Gate | BuildKind::Bridge => (&[("plank", 4), ("rope", 1)], 8),
                    BuildKind::Wall => (&[("stone", 3)], 3),
                    BuildKind::Farm => (&[("seed", 1)], 3),
                    BuildKind::Well => (&[("stone", 5), ("rope", 1)], 8),
                    BuildKind::Chest => (&[("plank", 2), ("nail", 2)], 4),
                };
                (format!("Build {kind:?}"), at, cost, minutes)
            }
            WorkSpec::Irrigation { at } =>
                ("Install local irrigation channel".into(), at, &[("plank", 2), ("rope", 1)], 6),
        };
        Ok((title, at, resources::named_cost(&self.catalog, rows)?, minutes * WAGE_TICKS))
    }

    fn work_radius(spec: WorkSpec) -> i32 {
        if matches!(spec, WorkSpec::RepairRoad { .. }) { 12 } else { 4 }
    }

    fn planned_tiles(spec: WorkSpec) -> Vec<Pos> {
        match spec {
            WorkSpec::Construct { kind, at } => {
                let width = if matches!(kind, BuildKind::Bridge | BuildKind::Gate) { 5 } else { 1 };
                (0..width).map(|x| at.offset(x - width / 2, 0)).collect()
            }
            WorkSpec::Irrigation { at } => vec![at],
            WorkSpec::RepairRoad { .. } => Vec::new(),
        }
    }

    fn work_site_issue(&self, spec: WorkSpec, except: Option<u64>) -> Option<WorkIssue> {
        let issue = |code, message: &str| Some(WorkIssue::new(code, message));
        let Ok((_, at, _, _)) = self.work_terms(spec) else {
            return issue(BlockCode::InvalidTarget, "Target no longer exists.");
        };
        if self.atlas.index(at).is_none() {
            return issue(BlockCode::InvalidTarget, "Target is outside the world.");
        }
        let tiles = Self::planned_tiles(spec);
        for j in self.work.orders.values().filter(|j| !j.status.terminal() && Some(j.id) != except) {
            let same_region = match (spec, j.spec) {
                (WorkSpec::Irrigation { at: a }, WorkSpec::Irrigation { at: b }) => self.atlas.index(a) == self.atlas.index(b),
                _ => false,
            };
            if spec == j.spec || same_region || Self::planned_tiles(j.spec).iter().any(|p| tiles.contains(p)) {
                return issue(BlockCode::BusyTarget, "Another unfinished order reserves this target or footprint.");
            }
        }
        match spec {
            WorkSpec::RepairRoad { road } => {
                if self.economy.roads.iter().find(|r| r.id == road).is_some_and(|r| r.condition == 1000) {
                    return issue(BlockCode::AlreadyDone, "The crossing is already fully repaired.");
                }
            }
            WorkSpec::Construct { kind, at } => {
                if let Err(e) = self.construction_footprint(kind, at) {
                    return Some(WorkIssue::new(BlockCode::SiteOccupied, e.to_string()));
                }
            }
            WorkSpec::Irrigation { at } => {
                if self.waterworks.channels.len() >= MAX_CHANNELS {
                    return issue(BlockCode::Budget, "The irrigation component budget is exhausted.");
                }
                if self.waterworks.at_cell(&self.atlas, at).is_some() {
                    return issue(BlockCode::AlreadyDone, "This region already has a local irrigation channel.");
                }
                let cell = self.atlas.index(at).expect("validated worksite");
                if self.atlas.cells[cell].habitat == Habitat::Ocean || self.atlas.cells[cell].plants.is_empty() {
                    return issue(BlockCode::InvalidTarget, "Irrigation needs a land region with vegetation or crops.");
                }
                if self.stream.tile(&self.atlas, at).flags & FLAG_WALL != 0
                    || self.structures.values().any(|s| s.footprint.iter().any(|(p, _)| *p == at)) {
                    return issue(BlockCode::SiteOccupied, "The irrigation worksite is obstructed.");
                }
            }
        }
        None
    }

    pub fn work_preview(&self, spec: WorkSpec) -> WorkPreview {
        let mut view = match self.work_terms(spec) {
            Ok((title, at, cost, labor_ticks)) => WorkPreview {
                observed_tick: self.tick, spec, at, title, cost, labor_ticks, issues: Vec::new(),
            },
            Err(e) => return WorkPreview {
                observed_tick: self.tick, spec, at: self.player.position.tile(), title: "Unavailable work".into(),
                cost: Inventory::default(), labor_ticks: 0,
                issues: vec![WorkIssue::new(BlockCode::InvalidTarget, e.to_string())],
            },
        };
        if let Some(problem) = self.work_site_issue(spec, None) { view.issues.push(problem); }
        let radius = i64::from(Self::work_radius(spec));
        if self.player.position.tile().distance2(view.at) > radius * radius {
            view.issues.push(WorkIssue::new(BlockCode::OutOfReach, format!("Approach within {radius} metres.")));
        }
        if self.player.hp == 0 {
            view.issues.push(WorkIssue::new(BlockCode::WorkerUnavailable, "Recover before starting work."));
        }
        if self.work.orders.len() >= MAX_ORDERS || self.work.open_count() >= MAX_OPEN_ORDERS
            || self.work.next_receipt > u64::MAX - 1024 || self.next_id > u64::MAX - 1_000_000 {
            view.issues.push(WorkIssue::new(BlockCode::Budget, "Work history, active-order or identity budget exhausted."));
        }
        for (&item, &count) in &view.cost.stacks {
            let missing = count.saturating_sub(self.player.inventory.count(item));
            if missing > 0 {
                view.issues.push(WorkIssue { code: BlockCode::MissingMaterial,
                    message: format!("Need {missing} more {}.", self.catalog.items[item as usize].name),
                    item: Some(item), missing });
            }
        }
        view
    }

    pub(crate) fn start_work(&mut self, spec: WorkSpec) -> Result<String> {
        let preview = self.work_preview(spec);
        if !preview.allowed() {
            return Err(Error::invalid(preview.issues.iter().map(|i| i.message.as_str()).collect::<Vec<_>>().join(" ")));
        }
        let mut reserved = Inventory::default();
        // Transfer is completed before changing focus or allocating an id.
        resources::transfer_all(&mut self.player.inventory, &mut reserved, &preview.cost)?;
        self.pause_player_work();
        let id = self.next_id;
        self.next_id += 1;
        self.work.orders.insert(id, WorkOrder {
            id, spec, at: preview.at, title: preview.title, cost: preview.cost, reserved,
            labor_ticks: preview.labor_ticks, progress_ticks: 0, status: WorkStatus::Ready,
            created_tick: self.tick, ended_tick: None, hired_npc: None, hire_ticks: 0,
            wage_escrow: 0, wage_paid: 0, last_block: None, result_id: None,
        });
        self.work.player_active = Some(id);
        self.player.dx = 0;
        self.player.dy = 0;
        self.player.sleeping = false;
        self.work.receipt(self.tick, id, ReceiptKind::Started, 0);
        self.emit("work", &format!("Work #{id} started; materials are reserved, not yet consumed."), preview.at, None);
        Ok(format!("Started work #{id}. Stay nearby to work; V opens projects. Moving pauses manual labor."))
    }

    pub(crate) fn pause_player_work(&mut self) {
        if let Some(id) = self.work.player_active.take() {
            if let Some(job) = self.work.orders.get_mut(&id) {
                if !job.status.terminal() && job.hired_npc.is_none() {
                    job.status = WorkStatus::Paused;
                    self.work.receipt(self.tick, id, ReceiptKind::Paused, 0);
                }
            }
        }
    }

    pub(crate) fn pause_work(&mut self, id: u64) -> Result<String> {
        let job = self.work.orders.get_mut(&id).ok_or_else(|| Error::invalid("unknown work order"))?;
        if job.status != WorkStatus::Ready { return Err(Error::invalid("only running work can be paused")); }
        job.status = WorkStatus::Paused;
        if self.work.player_active == Some(id) { self.work.player_active = None; }
        self.work.receipt(self.tick, id, ReceiptKind::Paused, 0);
        Ok("Work paused. Progress and reserved materials are retained.".into())
    }

    pub(crate) fn resume_work(&mut self, id: u64) -> Result<String> {
        let job = self.work.orders.get(&id).ok_or_else(|| Error::invalid("unknown work order"))?;
        if job.status.terminal() { return Err(Error::invalid("finished work cannot resume")); }
        if job.hired_npc.is_none() {
            self.require_near(job.at, i64::from(Self::work_radius(job.spec)))?;
            self.pause_player_work();
            self.work.player_active = Some(id);
            self.player.dx = 0;
            self.player.dy = 0;
            self.player.sleeping = false;
        }
        self.work.orders.get_mut(&id).expect("validated order").status = WorkStatus::Ready;
        self.work.receipt(self.tick, id, ReceiptKind::Resumed, 0);
        Ok("Work resumed. Live safety and worker conditions are still checked every tick.".into())
    }

    pub(crate) fn hire_worker(&mut self, id: u64, npc: u64) -> Result<String> {
        if self.ateliers.active_for(crate::activity::ActorRef::Person(npc)).is_some() {
            return Err(Error::invalid("worker is already reserved by physical production"));
        }
        let job = self.work.orders.get(&id).ok_or_else(|| Error::invalid("unknown work order"))?;
        if job.status.terminal() || job.hired_npc.is_some() || job.remaining_ticks() == 0 {
            return Err(Error::invalid("this order cannot hire another worker"));
        }
        let person = self.society.person(npc).ok_or_else(|| Error::invalid("unknown worker"))?;
        if !person.position.near(self.player.position, 4) || person.hp < 25 || person.hunger >= 700
            || person.fatigue >= 800 || person.player_trust < 0 || !person.adult(self.minute() / 1440)
            || job.at.distance2(self.economy.settlements[person.settlement].center) > 256 * 256
            || self.work.has_worker(npc) {
            return Err(Error::invalid("speak to an available, healthy, adult local worker with nonnegative trust"));
        }
        let fee = u64::from(job.remaining_ticks().div_ceil(WAGE_TICKS));
        if self.player.coins < fee || job.wage_escrow != 0 {
            return Err(Error::invalid("insufficient wage funding or an old escrow remains"));
        }
        self.player.coins -= fee;
        let job = self.work.orders.get_mut(&id).expect("validated order");
        job.hired_npc = Some(npc);
        job.hire_ticks = 0;
        job.wage_escrow = fee;
        job.status = WorkStatus::Ready;
        if self.work.player_active == Some(id) { self.work.player_active = None; }
        // Navigation and needs retain authority. Assignment does not teleport or compel labor.
        self.work.receipt(self.tick, id, ReceiptKind::Hired, fee);
        Ok(format!("Worker #{npc} hired. {fee} copper escrowed; one per started work-minute, unused wages refundable."))
    }

    pub(crate) fn release_worker(&mut self, id: u64) -> Result<String> {
        let job = self.work.orders.get(&id).ok_or_else(|| Error::invalid("unknown work order"))?;
        if job.status.terminal() || job.hired_npc.is_none() { return Err(Error::invalid("no active worker contract")); }
        let coins = self.player.coins.checked_add(job.wage_escrow).ok_or_else(|| Error::invalid("refund purse overflow"))?;
        let refund = job.wage_escrow;
        let npc = job.hired_npc;
        self.player.coins = coins;
        let job = self.work.orders.get_mut(&id).expect("validated order");
        job.hired_npc = None;
        job.hire_ticks = 0;
        job.wage_escrow = 0;
        job.status = WorkStatus::Paused;
        self.release_work_path(npc);
        self.work.receipt(self.tick, id, ReceiptKind::Released, refund);
        Ok(format!("Worker released. Returned {refund} unearned copper; earned wages remain with the worker."))
    }

    fn release_work_path(&mut self, npc: Option<u64>) {
        if let Some(person) = npc.and_then(|npc| self.society.person_mut(npc)) {
            person.path.clear();
            person.destination = person.home;
            if person.intent == Intent::Work { person.intent = Intent::Socialize; }
        }
    }

    pub(crate) fn cancel_work(&mut self, id: u64) -> Result<String> {
        let job = self.work.orders.get_mut(&id).ok_or_else(|| Error::invalid("unknown work order"))?;
        if job.status.terminal() { return Err(Error::invalid("work already ended")); }
        job.status = WorkStatus::Cancelled;
        job.ended_tick = Some(self.tick);
        let npc = job.hired_npc.take();
        job.last_block = None;
        if self.work.player_active == Some(id) { self.work.player_active = None; }
        self.release_work_path(npc);
        self.work.receipt(self.tick, id, ReceiptKind::Cancelled, 0);
        Ok("Cancelled. Materials and unused wages remain in job escrow. Claim the refund near the site when capacity permits.".into())
    }

    pub(crate) fn claim_work_refund(&mut self, id: u64) -> Result<String> {
        let job = self.work.orders.get(&id).ok_or_else(|| Error::invalid("unknown work order"))?;
        if !job.status.terminal() || !job.refundable() { return Err(Error::invalid("no refundable terminal escrow")); }
        self.require_near(job.at, i64::from(Self::work_radius(job.spec)))?;
        let mut bag = self.player.inventory.clone();
        let mut escrow = job.reserved.clone();
        let cost = escrow.clone();
        resources::transfer_all(&mut escrow, &mut bag, &cost)?;
        if self.catalog.inventory_mass(&bag) + self.equipment_mass() > self.carry_limit() {
            return Err(Error::invalid("not enough carrying capacity; refund remains safely escrowed"));
        }
        let coins = self.player.coins.checked_add(job.wage_escrow).ok_or_else(|| Error::invalid("refund purse overflow"))?;
        let amount = job.wage_escrow;
        self.player.inventory = bag;
        self.player.coins = coins;
        let job = self.work.orders.get_mut(&id).expect("validated refund");
        job.reserved = escrow;
        job.wage_escrow = 0;
        self.work.receipt(self.tick, id, ReceiptKind::Refunded, amount);
        Ok("Returned reserved materials and unearned wages exactly once.".into())
    }

    /// Assigned workers use the ordinary needs scheduler and path finder; only the destination differs.
    pub(crate) fn work_assignments(&self) -> BTreeMap<u64, Pos> {
        let mut assignments = BTreeMap::new();
        for job in self.work.orders.values().filter(|j| j.status == WorkStatus::Ready) {
            let Some(npc) = job.hired_npc.and_then(|id| self.society.person(id)) else { continue; };
            let radius = Self::work_radius(job.spec).min(8);
            let mut positions = Vec::new();
            for y in -radius..=radius { for x in -radius..=radius {
                if x*x+y*y > radius*radius { continue; }
                let p = job.at.offset(x,y);
                if walkable(&self.atlas, &self.stream, p) { positions.push(p); }
            }}
            if let Some(at) = positions.into_iter().min_by_key(|p| (p.distance2(npc.position.tile()), *p)) {
                assignments.insert(npc.id, at);
            }
        }
        assignments
    }

    pub fn work_block(&self, id: u64) -> Option<WorkIssue> {
        let Some(job) = self.work.orders.get(&id) else { return Some(WorkIssue::new(BlockCode::InvalidTarget, "Unknown work order.")); };
        if job.status.terminal() { return None; }
        if let Some(issue) = self.work_site_issue(job.spec, Some(id)) { return Some(issue); }
        if job.status == WorkStatus::Paused { return Some(WorkIssue::new(BlockCode::NoWorker, "Paused. Resume when ready.")); }
        let cell = self.atlas.index(job.at).expect("validated site");
        if self.atlas.cells[cell].fire > 100 || self.weather.at(&self.atlas, job.at).kind.hazardous() {
            return Some(WorkIssue::new(BlockCode::UnsafeSite, "Fire or hazardous weather has stopped work."));
        }
        let radius = i64::from(Self::work_radius(job.spec));
        if let Some(npc) = job.hired_npc {
            let Some(p) = self.society.person(npc) else { return Some(WorkIssue::new(BlockCode::WorkerUnavailable, "Worker is missing; release the contract.")); };
            if p.hp < 25 || p.hunger >= 700 || p.fatigue >= 800 || !p.adult(self.minute()/1440)
                || p.intent != Intent::Work || !(7..18).contains(&(self.minute()%1440/60)) {
                return Some(WorkIssue::new(BlockCode::WorkerUnavailable, "Worker needs food, rest, safety or daylight."));
            }
            if p.position.tile().distance2(job.at) > radius*radius {
                return Some(WorkIssue::new(BlockCode::OutOfReach, "Worker is travelling or cannot reach the site."));
            }
            if job.progress_ticks < job.labor_ticks && job.hire_ticks % WAGE_TICKS == 0
                && (job.wage_escrow == 0 || p.coins == u64::MAX) {
                return Some(WorkIssue::new(BlockCode::WageCapacity, "The next unit of labor cannot settle its wage."));
            }
        } else {
            if self.work.player_active != Some(id) {
                return Some(WorkIssue::new(BlockCode::NoWorker, "No worker is assigned. Resume manually or hire a local adult."));
            }
            if self.player.hp == 0 || self.player.sleeping || self.player.dx != 0 || self.player.dy != 0
                || self.player.swing_tick.is_some() || self.tick < self.player.dodge_until {
                return Some(WorkIssue::new(BlockCode::PlayerBusy, "Manual work stops while moving, resting or fighting."));
            }
            if self.player.position.tile().distance2(job.at) > radius*radius {
                return Some(WorkIssue::new(BlockCode::OutOfReach, "Return to the worksite."));
            }
        }
        None
    }

    pub(crate) fn advance_work(&mut self) -> Result<()> {
        let ids: Vec<_> = self.work.orders.values().filter(|j| j.status == WorkStatus::Ready).map(|j| j.id).collect();
        for id in ids {
            let block = self.work_block(id);
            self.work.orders.get_mut(&id).expect("enumerated work").last_block = block.as_ref().map(|b| b.code);
            if block.is_some() { continue; }
            let job = self.work.orders.get(&id).expect("enumerated work");
            let npc = job.hired_npc;
            let pay = npc.is_some() && job.progress_ticks < job.labor_ticks && job.hire_ticks % WAGE_TICKS == 0;
            if pay {
                self.society.person_mut(npc.expect("waged worker")).expect("validated worker").coins += 1;
            }
            let job = self.work.orders.get_mut(&id).expect("enumerated work");
            if job.progress_ticks < job.labor_ticks {
                job.progress_ticks += 1;
                if npc.is_some() { job.hire_ticks += 1; }
                if pay { job.wage_escrow -= 1; job.wage_paid += 1; }
            }
            if job.progress_ticks == job.labor_ticks { self.finish_work(id)?; }
        }
        Ok(())
    }

    fn finish_work(&mut self, id: u64) -> Result<()> {
        let job = self.work.orders.get(&id).expect("completed work exists");
        let spec = job.spec;
        let at = job.at;
        let mass = self.catalog.inventory_mass(&job.reserved);
        let consumed = self.economy.ledger.consumed_g.checked_add(mass).ok_or_else(|| Error::invalid("material ledger overflow"))?;
        let result = match spec {
            WorkSpec::RepairRoad { road } => {
                let index = self.economy.roads.iter().position(|r| r.id == road).ok_or_else(|| Error::invalid("road disappeared during completion"))?;
                self.economy.restore_road(index, &self.atlas, &mut self.stream)?;
                road
            }
            WorkSpec::Construct { kind, at } => self.place_structure(kind, at)?,
            WorkSpec::Irrigation { at } => {
                let component = self.next_id;
                self.next_id += 1;
                self.waterworks.channels.insert(component, IrrigationChannel {
                    id: component, origin_job: id, at, enabled: true, transferred_l: 0, last_transfer_l: 0,
                });
                component
            }
        };
        self.economy.ledger.consumed_g = consumed;
        let job = self.work.orders.get_mut(&id).expect("completed work exists");
        job.reserved = Inventory::default();
        job.status = WorkStatus::Completed;
        job.ended_tick = Some(self.tick);
        job.result_id = Some(result);
        job.last_block = None;
        let npc = job.hired_npc.take();
        self.release_work_path(npc);
        if self.work.player_active == Some(id) { self.work.player_active = None; }
        self.work.receipt(self.tick, id, ReceiptKind::Completed, result);
        self.objectives.work_completed(spec,id,result,self.tick);
        let text = match spec {
            WorkSpec::RepairRoad { .. } => format!("Work #{id} restored crossing #{result}. Cargo must still travel before markets receive it."),
            WorkSpec::Irrigation { .. } => format!("Work #{id} installed irrigation #{result}. It can move existing surface water, not create rain."),
            _ => format!("Work #{id} completed structure #{result}."),
        };
        self.emit("work_complete", &text, at, None);
        Ok(())
    }

    pub(crate) fn toggle_irrigation(&mut self, id: u64) -> Result<String> {
        let channel = self.waterworks.channels.get(&id).ok_or_else(|| Error::invalid("unknown irrigation component"))?;
        self.require_near(channel.at, 4)?;
        let channel = self.waterworks.channels.get_mut(&id).expect("validated channel");
        channel.enabled = !channel.enabled;
        Ok(format!("Irrigation {}.", if channel.enabled { "enabled" } else { "disabled" }))
    }

    pub(crate) fn construction_footprint(&self, kind: BuildKind, at: Pos) -> Result<Vec<(Pos, i16)>> {
        if self.structures.len() >= 10000 { return Err(Error::invalid("structure budget exhausted")); }
        let mut footprint = Vec::new();
        for p in Self::planned_tiles(WorkSpec::Construct { kind, at }) {
            if self.atlas.index(p).is_none() || self.stream.tile(&self.atlas, p).flags & FLAG_WALL != 0
                || self.structures.values().any(|s| s.footprint.iter().any(|(existing, _)| *existing == p))
                || self.waterworks.channels.values().any(|c| c.at == p) {
                return Err(Error::invalid("construction footprint is obstructed"));
            }
            footprint.push((p, self.stream.tile(&self.atlas, p).elevation_dm));
        }
        let added = footprint.iter().filter(|(p,_)| !self.stream.edits.contains_key(p)).count();
        if self.stream.edits.len() + added > 1_000_000 { return Err(Error::invalid("terrain edit budget exhausted")); }
        if kind == BuildKind::Farm {
            let i = self.atlas.index(at).ok_or_else(|| Error::invalid("farm outside world"))?;
            if self.atlas.cells[i].plants.len() >= 16 { return Err(Error::invalid("farm patch budget exhausted")); }
        }
        Ok(footprint)
    }

    fn place_structure(&mut self, kind: BuildKind, at: Pos) -> Result<u64> {
        // All fallible geometry/budget validation happens before writing the first tile.
        let footprint = self.construction_footprint(kind, at)?;
        for &(p, elevation) in &footprint {
            let mut edit = self.stream.edits.get(&p).cloned().unwrap_or_default();
            match kind {
                BuildKind::Gate => { edit.elevation_dm=Some(elevation.saturating_add(25)); edit.flags|=FLAG_GATE|FLAG_WALL; }
                BuildKind::Wall => { edit.elevation_dm=Some(elevation.saturating_add(25)); edit.flags|=FLAG_WALL; }
                BuildKind::Bridge => edit.flags|=FLAG_BRIDGE,
                BuildKind::Farm => edit.flags|=FLAG_FARM,
                _ => {},
            }
            self.stream.edit(&self.atlas, p, edit)?;
        }
        if kind == BuildKind::Farm {
            let i = self.atlas.index(at).expect("validated farm");
            let species = self.catalog.plants.iter().position(|p| p.key == "wheat").expect("required crop");
            self.atlas.cells[i].plants.push(PlantPatch { species: species as u16, biomass_g: 100,
                capacity_g: 100_000, age_days: 0, growth_remainder: 0, seed_bank: 32 });
        }
        let id = self.next_id;
        self.next_id += 1;
        self.structures.insert(id, Structure { id, kind, at, health: 1000, open: false,
            footprint, inventory: Inventory::default() });
        Ok(id)
    }

    pub(crate) fn validate_work(&self) -> Result<()> {
        if self.work.orders.len() > MAX_ORDERS || self.work.open_count() > MAX_OPEN_ORDERS
            || self.work.receipts.len() > MAX_RECEIPTS || self.work.next_receipt > u64::MAX - 1024 {
            return Err(Error::invalid("work collection or sequence budget exceeded"));
        }
        let mut workers = BTreeSet::new();
        for (&id, job) in &self.work.orders {
            if id != job.id || id >= self.next_id || job.labor_ticks == 0 || job.labor_ticks > 100*WAGE_TICKS
                || job.progress_ticks > job.labor_ticks || job.hire_ticks > job.progress_ticks
                || job.created_tick > self.tick || job.ended_tick.is_some_and(|t| t > self.tick || t < job.created_tick)
                || self.atlas.index(job.at).is_none() || job.status.terminal() != job.ended_tick.is_some() {
                return Err(Error::invalid("invalid work-order identity, progress or clock"));
            }
            job.cost.validate(&self.catalog)?;
            job.reserved.validate(&self.catalog)?;
            // A disappeared domain target may block open work; it must not make saves unloadable.
            if let Ok((title, at, cost, labor)) = self.work_terms(job.spec) {
                if title != job.title || at != job.at || cost != job.cost || labor != job.labor_ticks {
                    return Err(Error::invalid("work-order terms do not match the versioned blueprint"));
                }
            } else if !matches!(job.spec, WorkSpec::RepairRoad { .. }) {
                return Err(Error::invalid("unresolvable work blueprint"));
            }
            if (!job.status.terminal() && job.reserved != job.cost)
                || (job.status == WorkStatus::Completed && (!job.reserved.stacks.is_empty() || job.progress_ticks != job.labor_ticks || job.result_id.is_none()))
                || (job.status == WorkStatus::Cancelled && ((!job.reserved.stacks.is_empty() && job.reserved != job.cost) || job.result_id.is_some()))
                || (!job.status.terminal() && job.result_id.is_some()) {
                return Err(Error::invalid("work escrow or completion invariant failed"));
            }
            if job.wage_escrow > u64::from(job.labor_ticks.div_ceil(WAGE_TICKS))
                || (job.hired_npc.is_none() && !job.status.terminal() && job.wage_escrow != 0) {
                return Err(Error::invalid("invalid work wage escrow"));
            }
            if let Some(npc) = job.hired_npc {
                if job.status.terminal() || !workers.insert(npc) || self.society.person(npc).is_none() {
                    return Err(Error::invalid("duplicate, missing or terminal assigned worker"));
                }
            }
        }
        if self.work.player_active.is_some_and(|id| self.work.orders.get(&id).is_none_or(|j| j.status != WorkStatus::Ready || j.hired_npc.is_some())) {
            return Err(Error::invalid("invalid manual-work focus"));
        }
        for pair in self.work.receipts.windows(2) {
            if pair[0].sequence >= pair[1].sequence || pair[0].tick > pair[1].tick {
                return Err(Error::invalid("work receipts out of order"));
            }
        }
        for r in &self.work.receipts {
            if r.sequence >= self.work.next_receipt || r.tick > self.tick || !self.work.orders.contains_key(&r.job) {
                return Err(Error::invalid("invalid work receipt reference"));
            }
        }
        self.waterworks.validate(&self.atlas)?;
        for channel in self.waterworks.channels.values() {
            if channel.id >= self.next_id || self.work.orders.get(&channel.origin_job).is_none_or(|j|
                j.status != WorkStatus::Completed || j.result_id != Some(channel.id) || j.spec != (WorkSpec::Irrigation { at: channel.at })) {
                return Err(Error::invalid("irrigation lacks a completed construction origin"));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod domain_tests {
    use super::*;
    fn game(key: &str) -> Game {
        let mut g=Game::new_scenario(crate::Settings{seed:42,size_m:1024,active_radius:0,sandbox:false},key).unwrap();
        for w in &mut g.weather.cells {w.kind=crate::weather::WeatherKind::Clear;}
        g
    }
    fn complete_only_work_phase(g:&mut Game)->u64 {
        g.command(g.scenario_action().unwrap()).unwrap();
        let id=*g.work.orders.keys().next_back().unwrap();
        let n=g.work.orders[&id].labor_ticks;
        for _ in 0..n {g.tick+=1;g.advance_work().unwrap();}
        assert_eq!(g.work.orders[&id].status,WorkStatus::Completed);
        id
    }
    #[test]
    fn road_adapter_does_not_modify_market_prices_or_inventories() {
        let mut g=game("river-crossing");
        let stock:Vec<_>=g.economy.settlements.iter().map(|s|(s.inventory.clone(),s.prices.clone())).collect();
        let id=complete_only_work_phase(&mut g);
        assert_eq!(g.economy.roads[0].condition,1000);
        assert_eq!(stock,g.economy.settlements.iter().map(|s|(s.inventory.clone(),s.prices.clone())).collect::<Vec<_>>());
        assert_eq!(g.work.orders[&id].result_id,Some(g.economy.roads[0].id));g.validate().unwrap();
    }
    #[test]
    fn irrigation_completion_creates_a_component_but_no_water() {
        let mut g=game("dry-fields");let water=g.atlas.total_water();
        let id=complete_only_work_phase(&mut g);
        assert_eq!(g.atlas.total_water(),water);
        let component=g.work.orders[&id].result_id.unwrap();
        assert_eq!(g.waterworks.channels[&component].origin_job,id);g.validate().unwrap();
    }
    #[test]
    fn irrigation_moves_owned_water_and_respects_soil_capacity() {
        let mut g=game("dry-fields");complete_only_work_phase(&mut g);
        let cell=g.atlas.index(g.scenario.as_ref().unwrap().focus).unwrap();
        let initial=g.atlas.total_water();let soil=g.atlas.cells[cell].soil_l;let surface=g.atlas.cells[cell].surface_l;
        g.waterworks.minute(&mut g.atlas);
        let moved=g.waterworks.channels.values().next().unwrap().last_transfer_l;
        assert!(moved>0);assert_eq!(g.atlas.cells[cell].soil_l,soil+moved);assert_eq!(g.atlas.cells[cell].surface_l,surface-moved);
        assert_eq!(initial,g.atlas.total_water());g.stream.reconcile(&g.atlas);g.validate().unwrap();
        g.atlas.cells[cell].soil_l=crate::waterworks::SOIL_CAPACITY_L;
        let surface=g.atlas.cells[cell].surface_l;g.waterworks.minute(&mut g.atlas);
        assert_eq!(surface,g.atlas.cells[cell].surface_l);
    }
    #[test]
    fn dry_or_disabled_channels_cannot_produce_water() {
        let mut g=game("dry-fields");let id=complete_only_work_phase(&mut g);let component=g.work.orders[&id].result_id.unwrap();
        let cell=g.atlas.index(g.scenario.as_ref().unwrap().focus).unwrap();
        g.command(crate::Action::ToggleIrrigation{id:component}).unwrap();let total=g.atlas.total_water();
        g.waterworks.minute(&mut g.atlas);assert_eq!(g.waterworks.channels[&component].last_transfer_l,0);assert_eq!(total,g.atlas.total_water());
        g.atlas.cells[cell].surface_l=0;g.waterworks.channels.get_mut(&component).unwrap().enabled=true;
        let total=g.atlas.total_water();g.waterworks.minute(&mut g.atlas);
        assert_eq!(g.waterworks.channels[&component].last_transfer_l,0);assert_eq!(total,g.atlas.total_water());
    }
    #[test]
    fn wages_are_paid_only_for_labor_and_survive_cancellation() {
        let mut g=game("dry-fields");g.command(g.scenario_action().unwrap()).unwrap();let id=*g.work.orders.keys().next_back().unwrap();
        let npc=g.society.people.iter().find(|p|p.adult(0)).unwrap().id;let position=g.player.position;
        {let p=g.society.person_mut(npc).unwrap();p.position=position;p.intent=Intent::Work;p.fatigue=100;p.hunger=100;}
        let purse=g.player.coins;let total=g.coin_total();let npc_purse=g.society.person(npc).unwrap().coins;
        g.command(crate::Action::HireWork{id,npc}).unwrap();
        g.tick+=1;g.advance_work().unwrap();
        assert_eq!(g.work.orders[&id].progress_ticks,1);assert_eq!(g.work.orders[&id].wage_paid,1);
        g.command(crate::Action::CancelWork{id}).unwrap();g.command(crate::Action::RefundWork{id}).unwrap();
        assert_eq!(g.player.coins,purse-1);assert_eq!(g.society.person(npc).unwrap().coins,npc_purse+1);assert_eq!(g.coin_total(),total);g.validate().unwrap();
    }
    #[test]
    fn travel_and_exhaustion_do_not_earn_escrow_wages() {
        let mut g=game("dry-fields");g.command(g.scenario_action().unwrap()).unwrap();let id=*g.work.orders.keys().next_back().unwrap();
        let npc=g.society.people.iter().find(|p|p.adult(0)).unwrap().id;let position=g.player.position;
        g.society.person_mut(npc).unwrap().position=position;
        g.command(crate::Action::HireWork{id,npc}).unwrap();
        g.society.person_mut(npc).unwrap().fatigue=950;g.tick+=1;g.advance_work().unwrap();
        assert_eq!(g.work.orders[&id].progress_ticks,0);assert_eq!(g.work.orders[&id].wage_paid,0);
        assert_eq!(g.work_block(id).unwrap().code,BlockCode::WorkerUnavailable);
    }
    #[test]
    fn missing_road_is_a_blocked_job_not_a_retargeted_vector_index() {
        let mut g=game("river-crossing");g.command(g.scenario_action().unwrap()).unwrap();let id=*g.work.orders.keys().next_back().unwrap();
        g.economy.roads.remove(0);g.tick+=1;g.advance_work().unwrap();
        assert_eq!(g.work_block(id).unwrap().code,BlockCode::InvalidTarget);
        assert_eq!(g.work.orders[&id].progress_ticks,0);assert_eq!(g.work.orders[&id].reserved,g.work.orders[&id].cost);
        g.command(crate::Action::CancelWork{id}).unwrap();g.command(crate::Action::RefundWork{id}).unwrap();
    }
    #[test]
    fn unsafe_site_blocks_progress_without_spending_materials() {
        let mut g=game("dry-fields");g.command(g.scenario_action().unwrap()).unwrap();let id=*g.work.orders.keys().next_back().unwrap();
        let i=g.atlas.index(g.work.orders[&id].at).unwrap();g.atlas.cells[i].fire=300;
        let reserved=g.work.orders[&id].reserved.clone();g.tick+=1;g.advance_work().unwrap();
        assert_eq!(g.work.orders[&id].progress_ticks,0);assert_eq!(reserved,g.work.orders[&id].reserved);
        assert_eq!(g.work_block(id).unwrap().code,BlockCode::UnsafeSite);
    }
}
