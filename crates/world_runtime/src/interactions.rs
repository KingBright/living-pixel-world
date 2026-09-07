//! Material-backed uses and planting. Commands validate before debiting inventory.
use crate::{game::Game,terrain::{PlantPatch,CELL_AREA,FLAG_FARM},types::*,Error,Result};

impl Game {
    pub(crate) fn use_item(&mut self,item:ItemId,at:Pos)->Result<String> {
        self.require_near(at,3)?;
        let def=self.catalog.items.get(item as usize).ok_or_else(||Error::invalid("unknown item"))?.clone();
        if self.player.inventory.count(item)==0 {return Err(Error::invalid("item is not in your backpack"));}
        let index=self.atlas.index(at).expect("reachable tile");
        let message=match def.key.as_str() {
            "medicine"|"cloth"=>{
                let amount=if def.key=="medicine"{35}else{10};
                if at==self.player.position.tile() {
                    if self.player.hp>=100 {return Err(Error::invalid("you do not need treatment"));}
                    self.player.inventory.remove(item,1)?;self.player.hp=(self.player.hp+amount).min(100);
                    "Treated your injury using one item."
                }else{
                    let id=self.society.people.iter().filter(|p|p.hp>0&&p.hp<100&&p.position.tile().distance2(at)<=1)
                        .min_by_key(|p|p.id).map(|p|p.id).ok_or_else(||Error::invalid("no injured living person at the target"))?;
                    self.player.inventory.remove(item,1)?;
                    let person=self.society.person_mut(id).expect("validated patient");person.hp=(person.hp+amount).min(100);
                    "Treated a living person using one item."
                }
            }
            "water"=>{
                if self.atlas.cells[index].soil_l>=CELL_AREA*1000 {return Err(Error::invalid("soil reservoir is full"));}
                let returned=self.water.returned_l.checked_add(1).ok_or_else(||Error::invalid("water ledger exhausted"))?;
                self.player.inventory.remove(item,1)?;
                self.atlas.cells[index].soil_l+=1;self.water.returned_l=returned;
                "Poured one carried litre into the regional soil reservoir."
            }
            "compost"=>{
                let cell=&self.atlas.cells[index];
                if cell.fertility>=1000 {return Err(Error::invalid("fertility is already at its ceiling"));}
                let organic=cell.dead_organic_g.checked_add(u64::from(def.mass_g)).ok_or_else(||Error::invalid("organic reservoir overflow"))?;
                self.player.inventory.remove(item,1)?;
                self.atlas.cells[index].dead_organic_g=organic;
                self.atlas.cells[index].fertility=(self.atlas.cells[index].fertility+10).min(1000);
                "Added compost to the soil. Plant growth uses the updated fertility."
            }
            "torch"|"oil"=>{
                if def.key=="oil" {
                    let lantern=self.catalog.item_id("lantern")?;
                    let owned=self.player.inventory.count(lantern)>0||self.player.equipment.iter().chain(&self.player.spare_equipment).any(|e|e.item==lantern);
                    if !owned {return Err(Error::invalid("oil needs a carried or equipped lantern"));}
                }
                let duration=if def.key=="torch"{30*TICKS_PER_MINUTE}else{60*TICKS_PER_MINUTE};
                // Refuelling early cannot bank unbounded future light.
                if self.player.light_until>self.tick+5*TICKS_PER_MINUTE {return Err(Error::invalid("the current light still has ample fuel"));}
                self.player.inventory.remove(item,1)?;
                self.player.light_until=self.player.light_until.max(self.tick)+duration;
                "Fuel consumed. The local light will go out when its timer expires."
            }
            _=>return Err(Error::invalid("this item has no direct use; check recipes or equipment")),
        };
        self.economy.ledger.consumed_g+=u64::from(def.mass_g);
        self.player.sleeping=false;Ok(message.into())
    }
    pub(crate) fn plant_seed(&mut self,species:SpeciesId,at:Pos)->Result<String> {
        self.require_near(at,3)?;
        if self.tick<self.player.gather_ready||self.player.stamina<5 {return Err(Error::invalid("planting needs a ready hand and stamina"));}
        if self.stream.tile(&self.atlas,at).flags&FLAG_FARM==0 {return Err(Error::invalid("planting requires a prepared farm tile"));}
        let def=self.catalog.plants.get(species as usize).ok_or_else(||Error::invalid("unknown plant species"))?.clone();
        let index=self.atlas.index(at).expect("reachable field");let cell=&self.atlas.cells[index];
        if !def.habitats.contains(&cell.habitat) {return Err(Error::invalid("this species cannot establish in this habitat"));}
        let weather=self.weather.at(&self.atlas,at);
        if weather.temperature<def.min_temp||weather.temperature>def.max_temp||cell.fire>0 {
            return Err(Error::invalid("fire or seasonal temperature prevents establishment"));
        }
        let seed=self.catalog.item_id("seed")?;let mass=u64::from(self.catalog.items[seed as usize].mass_g);
        let position=cell.plants.iter().position(|p|p.species==species);
        if position.is_none()&&cell.plants.len()>=32 {return Err(Error::invalid("regional plant patch limit reached"));}
        if let Some(i)=position {
            let p=&cell.plants[i];
            if p.capacity_g.saturating_add(u64::from(def.mature_g))>1_000_000_000_000||p.biomass_g.checked_add(mass).is_none() {
                return Err(Error::invalid("plant patch capacity exceeded"));
            }
        }
        self.player.inventory.remove(seed,1)?;
        let cell=&mut self.atlas.cells[index];
        if let Some(i)=position {let p=&mut cell.plants[i];p.capacity_g+=u64::from(def.mature_g);p.biomass_g+=mass;}
        else {cell.plants.push(PlantPatch {species,biomass_g:mass,capacity_g:u64::from(def.mature_g).max(mass),age_days:0,growth_remainder:0,seed_bank:0});}
        self.ecology.ledger.sown_g+=mass;
        self.player.stamina-=5;self.player.gather_ready=self.tick+30;
        Ok(format!("Sowed {}. Only seed mass was added; further growth needs soil water and suitable weather.",def.name))
    }
    pub(crate) fn repair_equipment(&mut self)->Result<String> {
        let equipment=self.player.equipment.as_ref().ok_or_else(||Error::invalid("equip the item to repair first"))?;
        let def=&self.catalog.items[equipment.item as usize];
        if equipment.durability>=def.durability {return Err(Error::invalid("equipment is already fully repaired"));}
        let (material,station)=match def.key.as_str() {
            "knife"|"axe"|"pickaxe"|"sword"|"spear"=>("iron","forge"),
            "bow"|"shield"=>("plank","workbench"),
            "net"=>("fiber","hand"),
            _=>return Err(Error::invalid("this equipment has no repair recipe yet")),
        };
        if !self.has_station(station) {return Err(Error::invalid(format!("repair requires a nearby {station}")));}
        let restored=(def.durability/3).max(1);let maximum=def.durability;
        let item=self.catalog.item_id(material)?;
        self.player.inventory.remove(item,1)?;
        let eq=self.player.equipment.as_mut().expect("validated equipment");eq.durability=eq.durability.saturating_add(restored).min(maximum);
        self.economy.ledger.consumed_g+=u64::from(self.catalog.items[item as usize].mass_g);
        Ok(format!("Used one {material}; durability is now {} / {maximum}.",eq.durability))
    }
    pub(crate) fn survey(&mut self,at:Pos)->Result<String> {
        self.require_near(at,4)?;
        if self.player.stamina<5||self.tick<self.player.gather_ready {return Err(Error::invalid("survey needs stamina and a ready hand"));}
        let index=self.atlas.index(at).expect("reachable survey");
        let description=self.atlas.cells[index].geology.description();
        self.player.surveys.insert(index);self.player.stamina-=5;self.player.gather_ready=self.tick+30;
        Ok(format!("Mapped region {index}: {description}"))
    }
}
