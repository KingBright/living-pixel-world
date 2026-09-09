//! Data-only initial conditions. Runtime systems do not branch on scenario identity.
use std::{collections::BTreeSet, path::Path};
use crate::{content::Catalog, navigation::walkable, resources, terrain::*, types::*,
    work::WorkSpec, Action, BuildKind, Game, Settings, Error, Result};

pub const SCENARIO_SCHEMA: u32 = 1;
pub const MAX_SCENARIO_BYTES: usize = 64 * 1024;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScenarioState {
    pub key: String, pub title: String, pub briefing: String, pub source: String,
    pub objective: Option<WorkSpec>, pub focus: Pos, pub supplier: usize,
}
crate::binary_struct!(ScenarioState { key,title,briefing,source,objective,focus,supplier });
impl ScenarioState {
    pub fn validate(&self, game: &Game) -> Result<()> {
        if self.key.len() > 64 || self.title.len() > 256 || self.briefing.len() > 4096
            || self.source.len() > MAX_SCENARIO_BYTES || self.supplier >= game.economy.settlements.len()
            || game.atlas.index(self.focus).is_none() {
            return Err(Error::invalid("invalid scenario metadata"));
        }
        let parsed = ScenarioDefinition::parse(&self.source)?;
        if parsed.key != self.key || parsed.title != self.title || parsed.briefing != self.briefing {
            return Err(Error::invalid("scenario provenance mismatch"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone)]
enum GoalDefinition { Work, Delivery{road:usize,to:usize,item:String,quantity:u64}, Irrigation{litres:u64}, Contract{id:u64}, Procurement{town:usize,item:String} }

#[derive(Debug, Clone)]
pub struct ScenarioDefinition {
    key: String, title: String, briefing: String, source: String, supplier: usize,
    roads: Option<u16>, road_overrides: Vec<(usize, u16)>, focus_kind: String,
    focus_index: usize, objective: String, surface_l: Option<u64>, soil_l: Option<u64>,
    supplies: Vec<(String, u32)>, stock_moves: Vec<(usize,usize,String,u32)>,
    goals: Vec<(String,String,GoalDefinition)>, start_day: Option<u64>,
}
fn number<T: std::str::FromStr>(s: &str) -> Result<T> {
    s.parse().map_err(|_| Error::invalid(format!("invalid scenario number: {s}")))
}
impl ScenarioDefinition {
    pub fn parse(source: &str) -> Result<Self> {
        if source.len() > MAX_SCENARIO_BYTES { return Err(Error::invalid("scenario definition exceeds 64 KiB")); }
        let mut d = Self { key: String::new(), title: String::new(), briefing: String::new(), source: source.into(),
            supplier: 0, roads: None, road_overrides: Vec::new(), focus_kind: String::new(), focus_index: 0,
            objective: String::new(), surface_l: None, soil_l: None, supplies: Vec::new(), stock_moves: Vec::new(),goals:Vec::new(),start_day:None };
        let mut seen = BTreeSet::new();
        let mut road_ids = BTreeSet::new();
        for (line, text) in source.lines().enumerate() {
            let text = text.trim();
            if text.is_empty() || text.starts_with('#') { continue; }
            let fields: Vec<_> = text.split('\t').collect();
            let key = fields[0];
            if key != "goal" && key != "supplies" && key != "road" && key != "stock_move" && !seen.insert(key) {
                return Err(Error::invalid(format!("duplicate scenario key at line {}: {key}", line+1)));
            }
            match fields.as_slice() {
                ["schema", version] if number::<u32>(version)? == SCENARIO_SCHEMA => {},
                ["key", value] => d.key = (*value).into(),
                ["title", value] => d.title = (*value).into(),
                ["briefing", value] => d.briefing = (*value).into(),
                ["goal", id, "work", title] => d.goals.push(((*id).into(),(*title).into(),GoalDefinition::Work)),
                ["goal", id, "delivery", road, to, item, quantity, title] => d.goals.push(((*id).into(),(*title).into(),GoalDefinition::Delivery{road:number(road)?,to:number(to)?,item:(*item).into(),quantity:number(quantity)?})),
                ["goal", id, "irrigation", litres, title] => d.goals.push(((*id).into(),(*title).into(),GoalDefinition::Irrigation{litres:number(litres)?})),
                ["goal", id, "contract", contract, title] => d.goals.push(((*id).into(),(*title).into(),GoalDefinition::Contract{id:number(contract)?})),
                ["start_day", value] => d.start_day=Some(number(value)?),
                ["goal", id, "procurement", town, item, title] => d.goals.push(((*id).into(),(*title).into(),GoalDefinition::Procurement{town:number(town)?,item:(*item).into()})),
                ["supplier", value] => d.supplier = number(value)?,
                ["roads", value] => d.roads = Some(number(value)?),
                ["road", index, state] => {
                    let index = number(index)?;
                    if !road_ids.insert(index) { return Err(Error::invalid("duplicate road initializer")); }
                    d.road_overrides.push((index, number(state)?));
                }
                ["focus", kind, index] if *kind == "town" || *kind == "road" => {
                    d.focus_kind = (*kind).into(); d.focus_index = number(index)?;
                }
                ["objective", kind] if ["repair", "irrigation", "well", "farm", "campfire", "none"].contains(kind) => d.objective = (*kind).into(),
                ["surface_l", amount] => d.surface_l = Some(number(amount)?),
                ["soil_l", amount] => d.soil_l = Some(number(amount)?),
                ["stock_move", from, to, item, amount] => {
                    let amount=number(amount)?;
                    if amount==0||amount>10000||d.stock_moves.len()>=80 {return Err(Error::invalid("invalid stock transfer initializer"));}
                    d.stock_moves.push((number(from)?,number(to)?,(*item).into(),amount));
                }
                ["supplies", item, amount] => {
                    let amount = number(amount)?;
                    if amount == 0 || amount > 1000 || d.supplies.len() >= 80 { return Err(Error::invalid("invalid supply quantity or row count")); }
                    d.supplies.push(((*item).into(), amount));
                }
                _ => return Err(Error::invalid(format!("unknown or malformed scenario field on line {}", line+1))),
            }
        }
        if !seen.contains("schema") || d.key.is_empty() || d.key.len() > 64
            || !d.key.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
            || d.title.is_empty() || d.title.len() > 256 || d.briefing.len() > 4096
            || d.focus_kind.is_empty() || d.objective.is_empty() || d.start_day.is_some_and(|d|d>=DAYS_PER_YEAR)
            || d.roads.is_some_and(|n| n > 1000) || d.road_overrides.iter().any(|(_,n)| *n > 1000)
            || d.surface_l.is_some_and(|n| n > 1_000_000_000)
            || d.soil_l.is_some_and(|n| n > crate::waterworks::SOIL_CAPACITY_L) {
            return Err(Error::invalid("incomplete or out-of-range scenario definition"));
        }
        if d.objective == "repair" && d.focus_kind != "road" {
            return Err(Error::invalid("road-repair objectives require a road focus"));
        }
        let mut goal_keys=BTreeSet::new();
        if d.goals.len()>16 {return Err(Error::invalid("scenario goal budget exceeded"));}
        for (key,title,condition) in &d.goals {
            let target=match condition {GoalDefinition::Delivery{quantity,..}=>*quantity,GoalDefinition::Irrigation{litres}=>*litres,_=>1};
            if key.is_empty()||key.len()>64||!key.chars().all(|c|c.is_ascii_lowercase()||c.is_ascii_digit()||c=='-')||!goal_keys.insert(key)||title.is_empty()||title.len()>256||target==0||target>1_000_000_000 {
                return Err(Error::invalid("invalid or duplicate scenario goal"));
            }
        }
        if d.objective=="none"&&d.goals.iter().any(|(_,_,g)|matches!(g,GoalDefinition::Work)) {return Err(Error::invalid("work goals require a work objective"));}
        Ok(d)
    }
    pub fn builtin(key: &str) -> Result<Self> {
        let text = match key {
            "river-crossing" => include_str!("../../../assets/scenarios/river-crossing.tsv"),
            "dry-fields" => include_str!("../../../assets/scenarios/dry-fields.tsv"),
            _ => return Err(Error::invalid("unknown built-in scenario")),
        };
        Self::parse(text)
    }
    pub fn from_path(path: &Path) -> Result<Self> {
        use std::io::Read;
        let mut source = String::new();
        std::fs::File::open(path)?.take(MAX_SCENARIO_BYTES as u64 + 1).read_to_string(&mut source)?;
        Self::parse(&source)
    }
    pub fn select(key_or_path: &str) -> Result<Self> {
        if matches!(key_or_path, "river-crossing" | "dry-fields") { Self::builtin(key_or_path) }
        else { Self::from_path(Path::new(key_or_path)) }
    }

    /// Consumes fresh configuration, not an existing played world. No scenario-reset Action exists.
    pub fn instantiate(self, settings: Settings, catalog: Catalog) -> Result<Game> {
        let mut g = Game::with_catalog(settings, catalog)?;
        if let Some(day)=self.start_day {
            // A starting calendar date, not a fast-forward or simulated past history.
            g.tick=(day*MINUTES_PER_DAY+480)*TICKS_PER_MINUTE;
            g.society.last_demography_day=day;g.council.last_daily=day;
            g.economy.polity.election_day=day+30;
            for event in &mut g.events {event.tick=g.tick;}
            for person in &mut g.society.people {for memory in &mut person.memories {memory.minute=g.tick/TICKS_PER_MINUTE;}}
            let offset=Season::from_minute(g.minute()).temperature_offset();
            for cell in &mut g.weather.cells {cell.temperature=(cell.temperature+offset).clamp(-500,550);}
        }
        if self.supplier >= g.economy.settlements.len() { return Err(Error::invalid("unknown scenario supplier")); }
        if self.road_overrides.iter().any(|(i,_)| *i >= g.economy.roads.len()) { return Err(Error::invalid("unknown scenario road")); }
        if let Some(condition) = self.roads { for r in &mut g.economy.roads { r.condition = condition; } }
        for &(index, condition) in &self.road_overrides { g.economy.roads[index].condition = condition; }
        let bridge_states: Vec<_> = g.economy.roads.iter().filter_map(|r| r.bridge_cell.map(|i| (i, r.condition > 0))).collect();
        let edits: Vec<_> = g.stream.edits.iter().filter(|(_,e)| e.flags & FLAG_ROAD != 0)
            .map(|(&p,e)| (p,e.clone())).collect();
        for (p, mut edit) in edits {
            if let Some(open) = bridge_states.iter().filter(|(i,_)| g.atlas.index(p) == Some(*i)).map(|(_,open)| *open).reduce(|a,b| a && b) {
                if open { edit.flags |= FLAG_BRIDGE; } else { edit.flags &= !FLAG_BRIDGE; }
                g.stream.edit(&g.atlas, p, edit)?;
            }
        }
        let focus = if self.focus_kind == "town" {
            g.economy.settlements.get(self.focus_index).ok_or_else(|| Error::invalid("unknown focus town"))?.center
        } else {
            let r = g.economy.roads.get(self.focus_index).ok_or_else(|| Error::invalid("unknown focus road"))?;
            r.bridge_cell.map(|i| g.atlas.centre(i)).unwrap_or(g.economy.settlements[r.from].center)
        };
        let objective = match self.objective.as_str() {
            "none" => None,
            "repair" => Some(WorkSpec::RepairRoad { road: g.economy.roads[self.focus_index].id }),
            "irrigation" => Some(WorkSpec::Irrigation { at: focus }),
            kind => Some(WorkSpec::Construct { kind: match kind { "well" => BuildKind::Well, "farm" => BuildKind::Farm, _ => BuildKind::Campfire }, at: focus }),
        };
        g.stream.sync_totals(&mut g.atlas);
        let cell = g.atlas.index(focus).expect("generated focus");
        if let Some(amount) = self.surface_l { g.atlas.cells[cell].surface_l = amount; }
        if let Some(amount) = self.soil_l { g.atlas.cells[cell].soil_l = amount; }
        // These are founding reservoirs, not post-start injections. Record a fresh initial balance.
        g.water.initial_l = g.atlas.total_water();
        g.stream.reconcile(&g.atlas);
        for (from,to,key,n) in &self.stock_moves {
            if from==to||*from>=g.economy.settlements.len()||*to>=g.economy.settlements.len() {return Err(Error::invalid("invalid starting stock owners"));}
            let item=g.catalog.item_id(key)?;
            let mut source=g.economy.settlements[*from].inventory.clone();
            let mut target=g.economy.settlements[*to].inventory.clone();
            source.transfer(&mut target,item,*n)?;
            g.economy.settlements[*from].inventory=source;g.economy.settlements[*to].inventory=target;
        }
        let supply_rows: Vec<_> = self.supplies.iter().map(|(key,n)| Ok((g.catalog.item_id(key)?, *n))).collect::<Result<_>>()?;
        let supplies = resources::quantities(&supply_rows)?;
        resources::transfer_all(&mut g.economy.settlements[self.supplier].inventory, &mut g.player.inventory, &supplies)?;
        if g.carried_mass() > g.carry_limit() { return Err(Error::invalid("scenario supplies exceed player carrying capacity")); }
        g.stream.ensure(&mut g.atlas, focus)?;
        let radius: i32 = if matches!(objective, Some(WorkSpec::RepairRoad { .. })) { 12 } else { 4 };
        let mut candidates = Vec::new();
        for y in -radius..=radius { for x in -radius..=radius {
            if x*x+y*y <= radius*radius {
                let p = focus.offset(x,y);
                if walkable(&g.atlas, &g.stream, p) { candidates.push(p); }
            }
        }}
        let spawn = candidates.into_iter().min_by_key(|p| (p.distance2(focus), *p))
            .ok_or_else(|| Error::invalid("no walkable spawn within the configured worksite radius"))?;
        g.player.position = Position::at(spawn);
        g.stream.ensure(&mut g.atlas, spawn)?;
        g.ecology.promote(&g.atlas, &g.catalog, &g.stream.active_ids(&g.atlas));
        g.economy.refresh_prices(&g.catalog);
        g.update_contracts()?;
        use crate::objectives::Condition;
        if self.goals.is_empty() {
            if let Some(spec)=objective {g.objectives.add("work","Complete the configured project",Condition::Work{spec},g.tick,0)?;}
        }
        for (key,title,definition) in &self.goals {
            let condition=match definition {
                GoalDefinition::Work=>Condition::Work{spec:objective.ok_or_else(||Error::invalid("work objective missing"))?},
                GoalDefinition::Delivery{road,to,item,quantity}=>Condition::Delivery{
                    road:g.economy.roads.get(*road).ok_or_else(||Error::invalid("unknown goal road"))?.id,to:*to,item:g.catalog.item_id(item)?,quantity:*quantity},
                GoalDefinition::Irrigation{litres}=>Condition::Irrigation{at:focus,litres:*litres},
                GoalDefinition::Contract{id}=>Condition::Contract{id:*id},
                GoalDefinition::Procurement{town,item}=>{
                    let item=g.catalog.item_id(item)?;
                    let c=g.quests.contracts.iter().find(|c|c.town==*town&&c.item==item&&c.terms.demand.is_some()&&c.can_accept())
                        .ok_or_else(||Error::invalid("scenario procurement has no real funded notice; change initial stock or choose a different goal"))?;
                    Condition::Contract{id:c.id}
                }
            };
            let baseline=if matches!(condition,Condition::Irrigation{..}) {g.waterworks.at_cell(&g.atlas,focus).map_or(0,|c|c.transferred_l)}else{0};
            g.objectives.add(key,title,condition,g.tick,baseline)?;
        }
        g.scenario = Some(ScenarioState { key: self.key, title: self.title, briefing: self.briefing,
            source: self.source, objective, focus, supplier: self.supplier });
        let briefing = g.scenario.as_ref().expect("configured scenario").briefing.clone();
        g.emit("arrival", &briefing, spawn, None);
        g.validate()?;
        Ok(g)
    }
}

impl Game {
    pub fn new_scenario(settings: Settings, key_or_path: &str) -> Result<Self> {
        ScenarioDefinition::select(key_or_path)?.instantiate(settings, Catalog::builtin()?)
    }
    pub fn scenario_action(&self) -> Result<Action> {
        Ok(Action::StartWork { spec: self.scenario.as_ref().ok_or_else(|| Error::invalid("this world has no configured objective"))?.objective.ok_or_else(||Error::invalid("this scenario uses procurement notices, not a construction objective"))? })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn builtins_are_data_definitions_not_world_specific_systems() {
        for key in ["river-crossing", "dry-fields"] { ScenarioDefinition::builtin(key).unwrap(); }
    }
    #[test]
    fn unknown_duplicate_and_oversized_fields_are_rejected() {
        let source = include_str!("../../../assets/scenarios/dry-fields.tsv");
        assert!(ScenarioDefinition::parse(&format!("{source}\nexecute\tarbitrary_code")).is_err());
        assert!(ScenarioDefinition::parse(&format!("{source}\nsoil_l\t1")).is_err());
        assert!(ScenarioDefinition::parse(&"x".repeat(MAX_SCENARIO_BYTES+1)).is_err());
        assert!(ScenarioDefinition::parse(&source.replace("schema\t1", "schema\t2")).is_err());
    }
    #[test]
    fn a_third_config_can_select_an_existing_component_without_new_rules() {
        let source = "schema\t1\nkey\tpublic-well\ntitle\tPublic Well\nfocus\ttown\t0\nobjective\twell\nsupplies\tstone\t5\nsupplies\trope\t1\n";
        let d = ScenarioDefinition::parse(source).unwrap();
        assert_eq!(d.objective, "well");
    }
}
