//! Household demography on the game's 120-day calendar. All births have new stable ids.
//! Dead records remain addressable by memories and kinship; assets transfer only once.
use std::collections::{BTreeMap, BTreeSet};
use crate::{content::Catalog, economy::Economy, society::{Intent, Npc, Society},
    terrain::Atlas, types::*, Error, Result};

pub const MAX_PEOPLE: usize = 4096;
pub const ADULT_DAYS: u64 = 18 * DAYS_PER_YEAR;
#[derive(Debug, Clone)]
pub struct LifeEvent { pub kind: &'static str, pub text: String, pub at: Pos, pub town: usize }
impl Npc {
    pub fn age_days(&self, day: u64) -> u64 {
        let days = i128::from(day) - i128::from(self.birth_day);
        days.clamp(0, i128::from(u64::MAX)) as u64
    }
    pub fn adult(&self, day: u64) -> bool { self.age_days(day) >= ADULT_DAYS }
}
impl Society {
    /// One pass per simulated day. A repeated call for the same day is an explicit no-op.
    pub fn demography(&mut self, atlas: &Atlas, economy: &mut Economy, catalog: &Catalog,
        day: u64) -> Result<Vec<LifeEvent>> {
        if day <= self.last_demography_day { return Ok(Vec::new()); }
        let mut events = Vec::new();
        for p in &mut self.people {
            if p.hp == 0 { continue; }
            let years = p.age_days(day) / DAYS_PER_YEAR;
            if years >= 70 && roll(atlas.seed, 720, day, p.id, 0, 10_000)
                < (years - 69).min(150) * 2 {
                p.hp = 0;
            }
        }
        self.settle_estates(economy, day, &mut events)?;
        // Maintain dependants from existing household purses, never from a money faucet.
        let dependants: Vec<_> = self.people.iter().filter(|p| p.hp > 0 && !p.adult(day) && p.coins < 5)
            .map(|p| (p.id, p.parents.clone())).collect();
        for (child, parents) in dependants {
            let donor = parents.into_iter().find(|&id| self.person(id).is_some_and(|p| p.hp > 0 && p.coins >= 10));
            if let Some(donor) = donor {
                self.person_mut(donor).expect("donor checked").coins -= 10;
                self.person_mut(child).expect("child checked").coins += 10;
            }
        }
        // Adult children can establish a reciprocal partnership, excluding known close kin.
        // The deterministic choice is an abstract household rule, not a romance simulation.
        if day % 30 == 0 {
            let mut paired = BTreeSet::new();
            let adults: Vec<_> = self.people.iter().filter(|p| p.hp > 0 && p.adult(day)
                && p.age_days(day) < 45 * DAYS_PER_YEAR && p.spouse.is_none()).map(|p|p.id).collect();
            for &a in &adults {
                if paired.contains(&a) { continue; }
                let candidate = adults.iter().copied().filter(|&b| b > a && !paired.contains(&b))
                    .find(|&b| {
                        let x = self.person(a).expect("known adult"); let y = self.person(b).expect("known adult");
                        x.settlement == y.settlement && x.household != y.household
                            && !x.kin.contains(&b) && !y.kin.contains(&a)
                            && !x.parents.iter().any(|id| y.parents.contains(id))
                    });
                if let Some(b) = candidate {
                    let home = self.person(a).expect("known adult").home;
                    let household = self.person(a).expect("known adult").household;
                    let x = self.person_mut(a).expect("known adult"); x.spouse = Some(b); x.birth_ready_day = day + 60;
                    let y = self.person_mut(b).expect("known adult"); y.spouse = Some(a); y.home = home;
                    y.household = household; y.birth_ready_day = day + 60;
                    paired.insert(a); paired.insert(b);
                }
            }
        }
        let pairs: Vec<_> = self.people.iter().filter_map(|a| {
            let id = a.spouse?; let b = self.person(id)?;
            (a.id < b.id && a.hp > 70 && b.hp > 70 && a.adult(day) && b.adult(day)
                && a.age_days(day) < 43 * DAYS_PER_YEAR && b.age_days(day) < 43 * DAYS_PER_YEAR
                && a.hunger < 450 && b.hunger < 450 && a.settlement == b.settlement
                && day >= a.birth_ready_day && day >= b.birth_ready_day).then_some((a.id,b.id))
        }).collect();
        for (a, b) in pairs {
            if self.people.len() >= MAX_PEOPLE { break; }
            let parent = self.person(a).expect("pair checked"); let town = parent.settlement;
            let living = self.people.iter().filter(|p|p.hp > 0 && p.settlement == town).count();
            let capacity = economy.buildings.iter().filter(|b|b.settlement == town && b.kind == "house" && b.condition > 0).count() * 8;
            if living >= capacity || self.people.iter().filter(|p|p.hp > 0 && p.household == parent.household).count() >= 8 { continue; }
            let food = economy.settlements[town].inventory.stacks.iter().map(|(&id,&n)|
                u64::from(catalog.items[id as usize].nutrition) * u64::from(n)).sum::<u64>();
            if food < living as u64 * 60 || roll(atlas.seed,721,day,a,b,1000) >= 10 { continue; }
            let child_id = self.next_person_id;
            let next_id = child_id.checked_add(1).ok_or_else(||Error::invalid("NPC id domain exhausted"))?;
            let other = self.person(b).expect("pair checked");
            let generation = parent.generation.max(other.generation).checked_add(1)
                .ok_or_else(||Error::invalid("generation counter exhausted"))?;
            let home = parent.home; let household = parent.household;
            let culture = parent.culture; let faction = parent.faction;
            let surname = parent.name.split_whitespace().last().unwrap_or("River");
            let names = ["Lark","Jun","Sora","Ari","Nell","Remy","Oren","Iona"];
            let name = format!("{} {}", names[roll(atlas.seed,722,day,child_id,0,8) as usize], surname);
            let mut kin = vec![a,b];
            kin.extend(self.people.iter().filter(|p|p.parents.contains(&a) || p.parents.contains(&b)).map(|p|p.id));
            kin.sort(); kin.dedup();
            let born = i64::try_from(day).map_err(|_|Error::invalid("birth day is out of range"))?;
            self.people.push(Npc { id: child_id, name: name.clone(), appearance: roll(atlas.seed,723,day,child_id,0,u64::MAX),
                settlement: town, household, kin: kin.clone(), occupation:"apprentice".into(),
                position:Position::at(home), home, workplace:home, hp:100,hunger:100,fatigue:0,courage:400,
                coins:0,inventory:Inventory::default(),intent:Intent::Learn,destination:home,path:Vec::new(),
                memories:Vec::new(),relationships:BTreeMap::new(),player_trust:0,attack_ready:0,
                birth_day:born,parents:vec![a,b],spouse:None,generation,culture,faction,
                death_day:None,estate_settled:false,birth_ready_day:day + ADULT_DAYS,last_contact_day:None });
            for relative in kin { if let Some(p)=self.person_mut(relative) {
                if !p.kin.contains(&child_id) {p.kin.push(child_id);p.kin.sort();}
            }}
            self.person_mut(a).expect("known parent").birth_ready_day = day + DAYS_PER_YEAR;
            self.person_mut(b).expect("known parent").birth_ready_day = day + DAYS_PER_YEAR;
            self.next_person_id = next_id; self.births += 1;
            events.push(LifeEvent { kind:"birth",text:format!("{name} was born into household {household}."),at:home,town });
        }
        // Assign a real existing workplace on adulthood. No new inventory or wages are minted.
        for p in &mut self.people {
            if p.hp > 0 && p.adult(day) && p.occupation == "apprentice" {
                p.occupation = "farmer".into(); p.workplace = economy.settlements[p.settlement].center;
                p.path.clear();
            }
        }
        if day % 30 == 0 { self.migrate_household(economy, &mut events); }
        self.refresh_population(economy);
        self.last_demography_day = day; Ok(events)
    }
    fn settle_estates(&mut self, economy:&mut Economy, day:u64, events:&mut Vec<LifeEvent>) -> Result<()> {
        let ids:Vec<_> = self.people.iter().filter(|p|p.hp == 0 && !p.estate_settled).map(|p|p.id).collect();
        for id in ids {
            let dead = self.person(id).expect("known estate");
            let mut heirs:Vec<_> = dead.spouse.into_iter().chain(
                self.people.iter().filter(|p|p.parents.contains(&id)).map(|p|p.id))
                .chain(dead.kin.iter().copied()).filter(|&h|h != id && self.person(h).is_some_and(|p|p.hp > 0)).collect();
            // One primary heir. Stable id order breaks ties among children/relatives.
            let spouse = dead.spouse.filter(|&h|self.person(h).is_some_and(|p|p.hp > 0));
            heirs.sort(); heirs.dedup();
            let heir = spouse.or_else(||heirs.first().copied());
            let town = dead.settlement; let at = dead.position.tile(); let name = dead.name.clone();
            let coins = dead.coins; let assets = dead.inventory.clone();
            if let Some(heir) = heir {
                let recipient = self.person(heir).expect("known heir");
                let money = recipient.coins.checked_add(coins).ok_or_else(||Error::invalid("inheritance money overflow"))?;
                let mut bag = recipient.inventory.clone();
                for (&item,&n) in &assets.stacks { bag.add(item,n)?; }
                let recipient = self.person_mut(heir).expect("known heir"); recipient.coins=money;recipient.inventory=bag;
            } else {
                let settlement=&mut economy.settlements[town];
                let money=settlement.treasury.checked_add(coins).ok_or_else(||Error::invalid("unclaimed estate overflow"))?;
                let mut bag=settlement.inventory.clone();for (&item,&n) in &assets.stacks {bag.add(item,n)?;}
                settlement.treasury=money;settlement.inventory=bag;
            }
            let dead = self.person_mut(id).expect("known estate");
            dead.coins=0;dead.inventory=Inventory::default();dead.estate_settled=true;dead.death_day=Some(day);dead.path.clear();
            self.deaths += 1;
            events.push(LifeEvent {kind:"death",text:format!("{name} died. Their estate passed to {}.",
                heir.map_or_else(||"the settlement".into(),|h|format!("person {h}"))),at,town});
        }
        Ok(())
    }
    fn refresh_population(&self, economy:&mut Economy) {
        for (i,s) in economy.settlements.iter_mut().enumerate() {
            s.population=self.people.iter().filter(|p|p.settlement == i && p.hp > 0).count() as u32;
        }
    }
    fn migrate_household(&mut self, economy:&Economy, events:&mut Vec<LifeEvent>) {
        let mut homes=BTreeMap::<u64,Vec<usize>>::new();
        for (i,p) in self.people.iter().enumerate().filter(|(_,p)|p.hp > 0) {
            homes.entry(p.household).or_default().push(i);
        }
        for (household,members) in homes {
            let from=self.people[members[0]].settlement;
            let origin=&economy.settlements[from];
            if origin.unrest < 500 {continue;}
            let target=economy.settlements.iter().enumerate().filter(|(i,t)|*i != from && t.unrest + 200 < origin.unrest)
                .filter(|(i,t)| {
                    let beds=economy.buildings.iter().filter(|b|b.settlement == *i && b.kind == "house" && b.condition > 0).count()*8;
                    t.population as usize + members.len() <= beds
                        && economy.roads.iter().any(|r|r.condition > 0 && ((r.from == from && r.to == *i)||(r.to == from && r.from == *i)))
                }).max_by_key(|(i,t)|(t.prosperity,std::cmp::Reverse(*i))).map(|(i,_)|i);
            let Some(to)=target else {continue;};
            let Some(home)=economy.buildings.iter().find(|b|b.settlement == to && b.kind == "house" && b.condition > 0).map(|b|b.door) else {continue;};
            // Coarse relocation along a verified open road, one household per 30-day pass.
            // This is not a frame-by-frame traveling caravan; ownership and identities persist.
            for i in members {
                let p=&mut self.people[i];p.settlement=to;p.home=home;p.position=Position::at(home);
                p.workplace=economy.settlements[to].center;p.destination=home;p.path.clear();
                p.culture=economy.settlements[to].id as u16;
            }
            events.push(LifeEvent {kind:"migration",text:format!("Household {household} moved from {} to {} along an open trade road.",
                origin.name,economy.settlements[to].name),at:home,town:to});
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Game,Settings,storage};
    fn world()->Game {Game::new(Settings{seed:42,size_m:1024,active_radius:0,sandbox:false}).unwrap()}
    #[test]
    fn birth_allocates_a_new_identity_and_zero_money_with_saved_parentage() {
        let mut g=world();let a=g.society.people[0].id;let b=g.society.people[1].id;
        for p in &mut g.society.people {p.birth_ready_day=u64::MAX;}
        for id in [a,b] {let p=g.society.person_mut(id).unwrap();p.birth_ready_day=0;p.birth_day=-(30*DAYS_PER_YEAR as i64);p.hunger=100;}
        let bread=g.catalog.item_id("bread").unwrap();g.economy.settlements[0].inventory.add(bread,1000).unwrap();
        let day=(1..=1000).find(|&d|roll(g.atlas.seed,721,d,a,b,1000)<10).expect("deterministic eligible birth day");
        let before=g.coin_total();let next=g.society.next_person_id;
        let events=g.society.demography(&g.atlas,&mut g.economy,&g.catalog,day).unwrap();
        assert!(events.iter().any(|e|e.kind=="birth"));let child=g.society.person(next).unwrap();
        assert_eq!(child.parents,vec![a,b]);assert_eq!(child.birth_day,day as i64);assert_eq!(child.coins,0);assert!(!child.adult(day));
        assert_eq!(g.coin_total(),before);assert_eq!(g.society.people.len(),151);assert_eq!(g.society.births,1);
        g.tick=day*1440*TICKS_PER_MINUTE;
        let restored=storage::from_snapshot(&storage::snapshot_bytes(&g).unwrap()).unwrap();
        assert_eq!(restored.society,g.society);
        assert!(g.society.demography(&g.atlas,&mut g.economy,&g.catalog,day).unwrap().is_empty());
    }
    #[test]
    fn death_transfers_assets_once_and_retains_the_persons_identity() {
        let mut g=world();let dead=g.society.people[0].id;let spouse=g.society.people[0].spouse.unwrap();let item=g.catalog.item_id("bread").unwrap();
        g.society.person_mut(dead).unwrap().inventory.add(item,2).unwrap();g.society.person_mut(dead).unwrap().hp=0;
        let coins=g.coin_total();let inherited=g.society.person(dead).unwrap().coins;let before=g.society.person(spouse).unwrap().coins;
        g.society.demography(&g.atlas,&mut g.economy,&g.catalog,1).unwrap();
        assert_eq!(g.society.people.len(),150);assert_eq!(g.society.person(spouse).unwrap().coins,before+inherited);
        assert_eq!(g.society.person(spouse).unwrap().inventory.count(item),2);assert!(g.society.person(dead).unwrap().estate_settled);
        assert_eq!(g.society.deaths,1);assert_eq!(g.coin_total(),coins);
        g.society.demography(&g.atlas,&mut g.economy,&g.catalog,2).unwrap();assert_eq!(g.society.deaths,1);assert_eq!(g.coin_total(),coins);
        g.society.validate(&g.atlas,&g.economy,&g.catalog).unwrap();
    }
    #[test]
    fn a_household_can_migrate_only_with_capacity_and_an_open_connection() {
        let mut g=world();g.economy.settlements[0].unrest=900;
        for road in &mut g.economy.roads {road.condition=0;}
        let old=g.society.clone();let mut events=Vec::new();g.society.migrate_household(&g.economy,&mut events);
        assert_eq!(g.society,old);assert!(events.is_empty());
        g.economy.roads[0].condition=1000;let money=g.coin_total();g.society.migrate_household(&g.economy,&mut events);
        assert_eq!(events.len(),1);assert_eq!(events[0].kind,"migration");assert_eq!(g.coin_total(),money);
        let moved=g.society.people.iter().zip(&old.people).filter(|(a,b)|a.settlement!=b.settlement).count();assert_eq!(moved,5);
        g.society.validate(&g.atlas,&g.economy,&g.catalog).unwrap();
    }
    #[test]
    fn adulthood_assigns_work_without_minting_assets() {
        let mut g=world();let id=g.society.people[2].id;g.society.person_mut(id).unwrap().birth_day=-(ADULT_DAYS as i64)+1;
        for p in &mut g.society.people {p.birth_ready_day=u64::MAX;}
        let coins=g.coin_total();g.society.demography(&g.atlas,&mut g.economy,&g.catalog,1).unwrap();
        assert!(g.society.person(id).unwrap().adult(1));assert_eq!(g.society.person(id).unwrap().occupation,"farmer");assert_eq!(g.coin_total(),coins);
    }
}
