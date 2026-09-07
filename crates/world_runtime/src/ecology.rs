//! Trait-driven plant patches and food-budgeted cohorts. Promotion never creates population.
use std::collections::{BTreeMap,BTreeSet};
use crate::{binary_struct,content::{Catalog,Diet},terrain::{Atlas,CELL_AREA},types::*,weather::{Weather,WeatherKind},Error,Result};

#[derive(Debug,Clone,Default,PartialEq,Eq)]
pub struct EcologyLedger {
    pub primary_growth_g:u64,pub sown_g:u64,pub grazed_g:u64,pub predation_g:u64,pub respired_g:u64,
    pub carcass_g:u64,pub birth_mass_g:u64,pub fire_loss_g:u64,pub detoxified_g:u64,
}
binary_struct!(EcologyLedger { primary_growth_g,sown_g,grazed_g,predation_g,respired_g,carcass_g,birth_mass_g,fire_loss_g,detoxified_g });
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct Herd {
    pub id:u64,pub species:SpeciesId,pub cell:usize,pub members:Vec<EntityId>,pub next_serial:u32,
    pub reserve_g:u64,pub birth_credit:u64,pub disease:u16,pub injuries:BTreeMap<EntityId,u16>,pub product_day:u64,pub product_used_g:u64,
}
binary_struct!(Herd { id,species,cell,members,next_serial,reserve_g,birth_credit,disease,injuries,product_day,product_used_g });
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct Animal {
    pub id:EntityId,pub herd:usize,pub position:Position,pub hp:u16,pub frightened_until:u64,
    pub attack_ready:u64,pub direction:u8,
}
binary_struct!(Animal { id,herd,position,hp,frightened_until,attack_ready,direction });
#[derive(Debug,Clone,Default,PartialEq,Eq)]
pub struct Ecology {
    pub herds:Vec<Herd>,pub active:BTreeMap<EntityId,Animal>,pub ledger:EcologyLedger,
}
binary_struct!(Ecology { herds,active,ledger });
impl Ecology {
    pub fn new(atlas:&Atlas,catalog:&Catalog)->Self {
        let mut result=Self::default();
        for i in (0..atlas.cells.len()).step_by(16) {
            let habitat=atlas.cells[i].habitat;
            for (species,def) in catalog.animals.iter().enumerate() {
                if !def.habitats.contains(&habitat) {continue;}
                let herd_index=result.herds.len(); let id=(2u64<<60)|((herd_index as u64)<<32);
                let count=if def.diet==Diet::Carnivore {1+roll(atlas.seed,301,0,id,0,2)} else {2+roll(atlas.seed,301,0,id,0,7)};
                let members=(1..=count).map(|j|id|j).collect();
                result.herds.push(Herd {id,species:species as u16,cell:i,members,next_serial:count as u32+1,
                    reserve_g:u64::from(def.food_g_day)*count*5,birth_credit:0,disease:0,injuries:BTreeMap::new(),product_day:0,product_used_g:0});
            }
        }
        result
    }
    pub fn population(&self)->usize {self.herds.iter().map(|h|h.members.len()).sum()}
    pub fn promote(&mut self,atlas:&Atlas,catalog:&Catalog,active_cells:&BTreeSet<usize>) {
        let leaving:Vec<_>=self.active.iter().filter(|(_,a)|!active_cells.contains(&self.herds[a.herd].cell)).map(|(&id,_)|id).collect();
        for id in leaving {
            if let Some(a)=self.active.remove(&id) {
                let herd=&mut self.herds[a.herd]; let max=catalog.animals[herd.species as usize].hp;
                if a.hp<max {herd.injuries.insert(id,a.hp);} else {herd.injuries.remove(&id);}
            }
        }
        for (hi,herd) in self.herds.iter().enumerate() {
            if !active_cells.contains(&herd.cell) {continue;}
            for &id in &herd.members {
                self.active.entry(id).or_insert_with(|| {
                    let center=atlas.centre(herd.cell);
                    let x=roll(atlas.seed,302,0,id,0,41) as i32-20;
                    let y=roll(atlas.seed,302,0,id,1,41) as i32-20;
                    Animal {id,herd:hi,position:Position::at(center.offset(x,y)),hp:herd.injuries.get(&id).copied().unwrap_or(catalog.animals[herd.species as usize].hp),frightened_until:0,attack_ready:0,direction:0}
                });
            }
        }
    }
    pub fn minute(&mut self,atlas:&mut Atlas,catalog:&Catalog,weather:&Weather,minute:u64,water:&mut WaterLedger) {
        let mut ignition=BTreeSet::new();
        for i in 0..atlas.cells.len() {
            if atlas.cells[i].fire==0 {continue;}
            let wind=&weather.cells[weather.cell_for(atlas,i)];
            let damp=atlas.cells[i].moisture();
            let neighbors=atlas.neighbours(i);
            let c=&mut atlas.cells[i];
            let mut burned=0;
            for patch in &mut c.plants {
                let resistance=u64::from(catalog.plants[patch.species as usize].fire_resistance);
                let loss=(patch.biomass_g*u64::from(c.fire)/(20_000+resistance*200)).min(patch.biomass_g);
                patch.biomass_g-=loss; burned+=loss;
            }
            self.ledger.fire_loss_g+=burned;
            c.dead_organic_g+=burned/10;
            c.fertility=(u64::from(c.fertility)+burned/1_000_000).min(1000) as u16;
            let steam=c.soil_l.min(u64::from(c.fire)*4);c.soil_l-=steam;water.evaporated_l+=steam;
            if burned<1000||damp>600||matches!(wind.kind,WeatherKind::Rain|WeatherKind::Snow|WeatherKind::Thunderstorm) {c.fire=c.fire.saturating_sub(40);}
            else {c.fire=(u32::from(c.fire)+10).min(1000) as u16;}
            for neighbor in neighbors.into_iter().flatten() {
                if roll(atlas.seed,310,minute, i as u64,neighbor as u64,1000)<u64::from(c.fire)/40 {ignition.insert(neighbor);}
            }
        }
        for i in ignition {
            if atlas.cells[i].moisture()<650 && atlas.cells[i].plant_mass()>10000 {atlas.cells[i].fire=atlas.cells[i].fire.max(100);}
        }
        if minute%60==0 {self.hour(atlas,catalog,weather,minute,water);}
        if minute%1440==0 {self.day(atlas,catalog,minute/1440);}
    }
    fn hour(&mut self,atlas:&mut Atlas,catalog:&Catalog,weather:&Weather,minute:u64,water:&mut WaterLedger) {
        for i in 0..atlas.cells.len() {
            let temp=weather.cells[weather.cell_for(atlas,i)].temperature;
            let cell=&mut atlas.cells[i];let moisture=cell.moisture();let fertility=cell.fertility;
            for patch in &mut cell.plants {
                let def=&catalog.plants[patch.species as usize];
                let comfortable=temp>=def.min_temp&&temp<=def.max_temp;
                let moisture_factor=(u64::from(moisture)*1000/u64::from(def.moisture.max(1))).min(1000);
                let mature_count=(patch.capacity_g/u64::from(def.mature_g)).max(1);
                let gross=if comfortable&&cell.fire==0 {u64::from(def.growth_g_day)*mature_count*moisture_factor*u64::from(fertility)/1_000_000}else{0};
                patch.growth_remainder+=gross;
                let proposed=patch.growth_remainder/24;patch.growth_remainder%=24;
                let growth=proposed.min(patch.capacity_g.saturating_sub(patch.biomass_g)).min(cell.soil_l*10);
                patch.biomass_g+=growth;self.ledger.primary_growth_g+=growth;
                let used_water=growth/10;cell.soil_l-=used_water;water.evaporated_l+=used_water;
                if !comfortable||moisture<30||cell.pollutant_g>500_000 {
                    let decay=patch.biomass_g/600;patch.biomass_g-=decay;cell.dead_organic_g+=decay;
                }
                if minute%1440==0 {patch.age_days=patch.age_days.saturating_add(1);}
                if patch.biomass_g==0&&patch.seed_bank>0&&comfortable&&moisture>150 {
                    let sprout=100.min(patch.capacity_g);patch.biomass_g=sprout;patch.seed_bank-=1;self.ledger.primary_growth_g+=sprout;
                }
            }
            let decomposed=cell.dead_organic_g/1000;cell.dead_organic_g-=decomposed;
            cell.fertility=(u64::from(cell.fertility)+decomposed/100000).min(1000) as u16;
            let detox=cell.pollutant_g/1000;cell.pollutant_g-=detox;self.ledger.detoxified_g+=detox;
        }
    }
    fn day(&mut self,atlas:&mut Atlas,catalog:&Catalog,day:u64) {
        for hi in 0..self.herds.len() {
            let species=self.herds[hi].species as usize;let def=&catalog.animals[species];
            let cell=self.herds[hi].cell;let count=self.herds[hi].members.len() as u64;
            if count==0 {continue;}
            let need=u64::from(def.food_g_day)*count;
            let mut food=0u64;let forage=need*2;
            match def.diet {
                Diet::Herbivore|Diet::Omnivore => {
                    for patch in &mut atlas.cells[cell].plants {
                        let edible=patch.biomass_g/10;let take=(forage-food).min(edible);patch.biomass_g-=take;food+=take;
                        if food>=forage {break;}
                    }
                    self.ledger.grazed_g+=food;
                }
                Diet::Carnivore => {
                    let neighbors=atlas.neighbours(cell);
                    let prey=(0..self.herds.len()).find(|&j|j!=hi&&!self.herds[j].members.is_empty()&&catalog.animals[self.herds[j].species as usize].diet!=Diet::Carnivore&&(self.herds[j].cell==cell||neighbors.contains(&Some(self.herds[j].cell))));
                    if let Some(pi)=prey {
                        let victim=*self.herds[pi].members.last().expect("nonempty prey");
                        let mass=u64::from(catalog.animals[self.herds[pi].species as usize].mass_g);
                        self.remove_member(pi,victim);
                        food=mass.min(need*3);atlas.cells[self.herds[pi].cell].dead_organic_g+=mass-food;
                        self.ledger.predation_g+=food;self.ledger.carcass_g+=mass-food;
                    }
                }
                Diet::Aquatic => {
                    // Detritus is an explicit food pool; no infinitely spawning fish food.
                    let take=atlas.cells[cell].dead_organic_g.min(forage);
                    atlas.cells[cell].dead_organic_g-=take;food=take;
                    self.ledger.grazed_g+=food;
                }
            }
            let herd=&mut self.herds[hi];herd.reserve_g=herd.reserve_g.saturating_add(food);
            let metabolism=herd.reserve_g.min(need);herd.reserve_g-=metabolism;self.ledger.respired_g+=metabolism;
            if metabolism<need || atlas.cells[cell].fire>500 || atlas.cells[cell].pollutant_g>2_000_000 {
                if let Some(&victim)=herd.members.last() {
                    let mass=u64::from(def.mass_g);self.remove_member(hi,victim);atlas.cells[cell].dead_organic_g+=mass;self.ledger.carcass_g+=mass;
                }
            } else {
                let herd=&mut self.herds[hi];
                herd.birth_credit+=count*u64::from(def.birth_permille);
                if herd.birth_credit>=1000&&herd.reserve_g>=u64::from(def.mass_g)&&herd.members.len()<256&&herd.next_serial<u32::MAX {
                    let id=herd.id|u64::from(herd.next_serial);herd.next_serial+=1;herd.members.push(id);
                    herd.reserve_g-=u64::from(def.mass_g);herd.birth_credit-=1000;self.ledger.birth_mass_g+=u64::from(def.mass_g);
                }
                let excess=herd.reserve_g.saturating_sub(need*30);herd.reserve_g-=excess;self.ledger.respired_g+=excess;
            }
            if food<need/2&&!self.active.values().any(|a|a.herd==hi) {
                let options:Vec<_>=atlas.neighbours(cell).into_iter().flatten().filter(|&i|def.habitats.contains(&atlas.cells[i].habitat)).collect();
                if !options.is_empty() {self.herds[hi].cell=options[roll(atlas.seed,318,day,hi as u64,0,options.len() as u64) as usize];}
            }
        }
    }
    pub fn product_available(&self,atlas:&Atlas,catalog:&Catalog,at:Pos,item:ItemId,max_units:u32,day:u64,require_near_individual:bool)->Option<(usize,u32)> {
        let key=catalog.items.get(item as usize)?.key.as_str();
        if !["milk","egg","wool","honey","fish"].contains(&key) {return None;}
        for (hi,h) in self.herds.iter().enumerate() {
            if h.members.is_empty()||catalog.animals[h.species as usize].product!=item {continue;}
            if require_near_individual {
                if !self.active.values().any(|a|a.herd==hi&&a.position.tile().distance2(at)<=25) {continue;}
            }else if atlas.centre(h.cell).distance2(at)>64*64 {continue;}
            let unit=u64::from(catalog.items[item as usize].mass_g);
            let available=if key=="fish" {u64::from(catalog.animals[h.species as usize].mass_g)*9/10/unit}
                else {
                    let daily=(h.members.len() as u64)*unit*if key=="wool" {1}else{2};
                    let used=if h.product_day==day {h.product_used_g}else{0};
                    daily.saturating_sub(used).min(h.reserve_g)/unit
                };
            let count=available.min(u64::from(max_units)) as u32;
            if count>0 {return Some((hi,count));}
        }
        None
    }
    pub fn take_product(&mut self,atlas:&mut Atlas,catalog:&Catalog,hi:usize,item:ItemId,count:u32,day:u64)->Result<()> {
        let h=self.herds.get(hi).ok_or_else(||Error::invalid("unknown animal cohort"))?;
        let def=&catalog.animals[h.species as usize];let key=catalog.items.get(item as usize).ok_or_else(||Error::invalid("unknown product"))?.key.as_str();
        if def.product!=item||count==0||h.members.is_empty() {return Err(Error::invalid("invalid animal harvest"));}
        let mass=u64::from(catalog.items[item as usize].mass_g)*u64::from(count);
        if key=="fish" {
            let body=u64::from(def.mass_g);if mass>body*9/10 {return Err(Error::invalid("fish harvest exceeds body mass"));}
            let victim=*h.members.last().expect("checked population");let cell=h.cell;
            self.remove_member(hi,victim);atlas.cells[cell].dead_organic_g+=body-mass;self.ledger.carcass_g+=body-mass;
        }else{
            if !["milk","egg","wool","honey"].contains(&key) {return Err(Error::invalid("not a renewable animal product"));}
            let unit=u64::from(catalog.items[item as usize].mass_g);let daily=h.members.len() as u64*unit*if key=="wool"{1}else{2};
            let used=if h.product_day==day {h.product_used_g}else{0};
            if mass>daily.saturating_sub(used)||mass>h.reserve_g {return Err(Error::invalid("animal reserve or daily product budget depleted"));}
            let h=&mut self.herds[hi];h.reserve_g-=mass;h.product_day=day;h.product_used_g=used+mass;
        }
        Ok(())
    }
    pub fn remove_member(&mut self,herd:usize,id:EntityId) {
        self.herds[herd].members.retain(|&v|v!=id);self.herds[herd].injuries.remove(&id);self.active.remove(&id);
    }
    pub fn harvest_plant(&mut self,atlas:&mut Atlas,catalog:&Catalog,at:Pos,preferred:Option<ItemId>,max_units:u32)->Result<(ItemId,u32)> {
        let i=atlas.index(at).ok_or_else(||Error::invalid("harvest outside world"))?;
        for patch in &mut atlas.cells[i].plants {
            let def=&catalog.plants[patch.species as usize];let item=def.harvest;
            if preferred.is_some_and(|p|p!=item) {continue;}
            let mass=u64::from(catalog.items[item as usize].mass_g);
            let count=(patch.biomass_g/mass).min(u64::from(max_units)) as u32;
            if count>0 {patch.biomass_g-=u64::from(count)*mass;return Ok((item,count));}
        }
        Err(Error::invalid("no harvestable biomass here"))
    }
    pub fn validate(&self,atlas:&Atlas,catalog:&Catalog)->Result<()> {
        let mut ids=BTreeSet::new();
        for h in &self.herds {
            if h.species as usize>=catalog.animals.len()||h.cell>=atlas.cells.len()||h.members.len()>256 {return Err(Error::invalid("invalid herd"));}
            for &id in &h.members {if !ids.insert(id)||(id&!0xffff_ffff)!=h.id||(id&0xffff_ffff)>=u64::from(h.next_serial) {return Err(Error::invalid("duplicate/invalid animal identity"));}}
            if h.injuries.keys().any(|id|!h.members.contains(id)) {return Err(Error::invalid("orphan animal injury"));}
        }
        for (&id,a) in &self.active {
            if id!=a.id||a.herd>=self.herds.len()||!self.herds[a.herd].members.contains(&id)||a.hp==0||a.hp>catalog.animals[self.herds[a.herd].species as usize].hp||atlas.index(a.position.tile()).is_none() {return Err(Error::invalid("invalid embodied animal"));}
        }
        Ok(())
    }
}
