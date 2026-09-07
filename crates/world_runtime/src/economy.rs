//! Inventories, work-in-progress, finite resources, price signals and timed physical shipments.
use std::collections::{BTreeMap,BTreeSet};
use crate::{binary_struct,content::Catalog,ecology::Ecology,navigation::{macro_path,PathResult},streaming::{Streaming,TileEdit},terrain::*,types::*,Error,Result};

#[derive(Debug,Clone,PartialEq,Eq)]
pub struct Building {pub id:u64,pub settlement:usize,pub kind:String,pub origin:Pos,pub width:u16,pub height:u16,pub door:Pos,pub station:String,pub condition:u16}
binary_struct!(Building {id,settlement,kind,origin,width,height,door,station,condition});
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct ProductionJob {pub recipe:u16,pub batches:u32,pub due_minute:u64,pub reserved:Inventory}
binary_struct!(ProductionJob {recipe,batches,due_minute,reserved});
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct Settlement {
    pub id:u64,pub name:String,pub center:Pos,pub cell:usize,pub tier:u8,pub treasury:u64,pub inventory:Inventory,
    pub prices:BTreeMap<ItemId,u32>,pub jobs:Vec<ProductionJob>,pub population:u32,pub prosperity:u16,pub unrest:u16,
    pub workers_active:u16,pub stations:BTreeSet<String>,pub recipes:Vec<u16>,pub histories:Vec<String>,
}
binary_struct!(Settlement {id,name,center,cell,tier,treasury,inventory,prices,jobs,population,prosperity,unrest,workers_active,stations,recipes,histories});
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct Road {pub id:u64,pub from:usize,pub to:usize,pub cells:Vec<usize>,pub bridge_cell:Option<usize>,pub condition:u16,pub length_m:u32}
binary_struct!(Road {id,from,to,cells,bridge_cell,condition,length_m});
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct Caravan {pub id:u64,pub road:usize,pub from:usize,pub to:usize,pub item:ItemId,pub quantity:u32,pub escrow:u64,pub remaining_minutes:u32,pub waiting:bool}
binary_struct!(Caravan {id,road,from,to,item,quantity,escrow,remaining_minutes,waiting});
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct DeliveryReceipt {pub sequence:u64,pub caravan:u64,pub minute:u64,pub road_id:u64,pub from:usize,pub to:usize,pub item:ItemId,pub quantity:u32,pub payment:u64}
binary_struct!(DeliveryReceipt {sequence,caravan,minute,road_id,from,to,item,quantity,payment});
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct Polity {pub name:String,pub leader:u64,pub tax_permille:u16,pub legitimacy:u16,pub election_day:u64}
binary_struct!(Polity {name,leader,tax_permille,legitimacy,election_day});
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct Economy {
    pub settlements:Vec<Settlement>,pub buildings:Vec<Building>,pub roads:Vec<Road>,pub caravans:Vec<Caravan>,
    pub polity:Polity,pub next_caravan:u64,pub ledger:MaterialLedger,pub deliveries:Vec<DeliveryReceipt>,pub next_delivery:u64,
}
binary_struct!(Economy {settlements,buildings,roads,caravans,polity,next_caravan,ledger,deliveries,next_delivery});

impl Economy {
    pub fn new(atlas:&mut Atlas,catalog:&Catalog,stream:&mut Streaming)->Result<Self> {
        let mut sites=Vec::new();
        for _ in 0..5 {
            let candidate=(0..atlas.cells.len()).filter(|&i| {
                let c=&atlas.cells[i];c.habitat!=Habitat::Ocean&&c.elevation_dm>100&&c.elevation_dm<2600
                    &&sites.iter().all(|&other|atlas.centre(i).distance2(atlas.centre(other))>i64::from((atlas.size_m/8).max(128)).pow(2))
            }).max_by_key(|&i| {
                let c=&atlas.cells[i];let river=if c.accumulation>80 {400}else{0};
                let distance=atlas.centre(i).manhattan(Pos::new(atlas.size_m/2,atlas.size_m/2)) as i64;
                (i64::from(c.fertility)*4+river-i64::from(c.elevation_dm.unsigned_abs())/3-distance/8,std::cmp::Reverse(i))
            }).ok_or_else(||Error::invalid("seed has too few viable settlement sites"))?;
            sites.push(candidate);
        }
        let names=["Rivermeet","Willowbank","Highmeadow","Emberford","Reedhaven"];
        let mut result=Self {settlements:Vec::new(),buildings:Vec::new(),roads:Vec::new(),caravans:Vec::new(),
            polity:Polity {name:"The River Compact".into(),leader:1_000_000,tax_permille:30,legitimacy:650,election_day:30},next_caravan:1,ledger:MaterialLedger::default(),deliveries:Vec::new(),next_delivery:0};
        for (index,&cell) in sites.iter().enumerate() {
            let center=atlas.centre(cell);
            let stations:BTreeSet<String>=["hand","campfire","kitchen","oven","mill","loom","sawmill","forge","kiln","workbench","brewery","apothecary","shipyard"].into_iter().map(String::from).collect();
            let mut settlement=Settlement {id:100+index as u64,name:names[index].into(),center,cell,tier:if index==0 {2}else{1},treasury:20_000,
                inventory:Inventory::default(),prices:BTreeMap::new(),jobs:Vec::new(),population:30,prosperity:600,unrest:0,workers_active:0,stations,
                recipes:Vec::new(),histories:vec!["Founded near fresh water and workable land.".into()]};
            for key in ["wheat","barley","water","log","herb","iron_ore","clay","salt","fiber","wool","leather","tallow","sand","ash","tin_ore","copper_ore"] {
                settlement.inventory.add(catalog.item_id(key)?,80)?;
            }
            for key in ["bread","firewood","plank","charcoal","flour","iron","yarn","cloth","rope","medicine","clothes","torch"] {
                settlement.inventory.add(catalog.item_id(key)?,20)?;
            }
            for (recipe,r) in catalog.recipes.iter().enumerate() {
                if recipe%5==index||["mill_flour","bake_bread","split_firewood"].contains(&r.key.as_str()) {settlement.recipes.push(recipe as u16);}
            }
            // Arable plots are established with the founding stock, not spawned each production tick.
            let crop=catalog.plants.iter().position(|p|p.key==["wheat","barley","flax","oats","apple_tree"][index]).ok_or_else(||Error::invalid("missing founding crop"))?;
            atlas.cells[cell].plants.push(PlantPatch {species:crop as u16,biomass_g:3_000_000,capacity_g:6_000_000,age_days:60,growth_remainder:0,seed_bank:128});
            let base=atlas.tile_base(center).elevation_dm;
            for y in -36i32..=36 {for x in -24i32..=24 {
                if x.abs()<=1||y.abs()<=1 {stream.edit(atlas,center.offset(x,y),TileEdit {elevation_dm:Some(base),flags:FLAG_ROAD})?;}
            }}
            for slot in 0..18 {
                let sx=if slot%2==0 {-18}else{8};let sy=(slot/2) as i32*8-34;
                let origin=center.offset(sx,sy);let door=origin.offset(3,5);
                let station=["workbench","forge","oven","loom","apothecary","mill","kitchen","kiln","sawmill","brewery","shipyard","campfire"].get(slot).copied().unwrap_or("");
                result.buildings.push(Building {id:10000+index as u64*100+slot as u64,settlement:index,kind:if slot<12 {"workshop".into()}else{"house".into()},origin,width:7,height:6,door,station:station.into(),condition:1000});
                for y in 0..6 {for x in 0..7 {
                    let p=origin.offset(x,y);let wall=(x==0||y==0||x==6||y==5)&&p!=door;
                    stream.edit(atlas,p,TileEdit {elevation_dm:Some(base),flags:if wall {FLAG_WALL}else{FLAG_ROAD}})?;
                }}
            }
            result.settlements.push(settlement);
        }
        for index in 1..sites.len() {
            let path=match macro_path(atlas,sites[0],sites[index]) {PathResult::Found(p)=>p,_=>return Err(Error::invalid("cannot connect settlement road"))};
            let mut cells=vec![sites[0]];cells.extend(path.into_iter().map(|p|p.y as usize*atlas.side+p.x as usize));
            let bridge_cell=cells.iter().copied().filter(|&i|i!=sites[0]&&i!=sites[index]).max_by_key(|&i|atlas.cells[i].accumulation);
            let condition=if index==1 {0}else{1000};
            let length_m=(cells.len() as u32).saturating_mul(64);
            result.roads.push(Road {id:20000+index as u64,from:0,to:index,cells:cells.clone(),bridge_cell,condition,length_m});
            for segment in cells.windows(2) {
                let a=atlas.centre(segment[0]);let b=atlas.centre(segment[1]);
                let mut p=a;
                while p!=b {
                    p=p.offset((b.x-p.x).signum(),(b.y-p.y).signum());
                    let is_bridge=bridge_cell==atlas.index(p);
                    let old=stream.edits.get(&p).cloned().unwrap_or_default();
                    if old.flags&FLAG_WALL==0 {
                        stream.edit(atlas,p,TileEdit {elevation_dm:old.elevation_dm,flags:old.flags|FLAG_ROAD|if is_bridge&&condition>0 {FLAG_BRIDGE}else{0}})?;
                    }
                }
            }
        }
        result.refresh_prices(catalog);Ok(result)
    }
    pub fn nearest(&self,at:Pos,max_distance:u32)->Option<usize> {
        self.settlements.iter().enumerate().filter(|(_,s)|s.center.distance2(at)<=i64::from(max_distance).pow(2)).min_by_key(|(i,s)|(s.center.distance2(at),*i)).map(|(i,_)|i)
    }
    pub fn station_near(&self,at:Pos,station:&str)->bool {
        station=="hand"||self.buildings.iter().any(|b|b.condition>0&&b.station==station&&b.door.distance2(at)<=12*12)
    }

    pub fn refresh_prices(&mut self,catalog:&Catalog) {
        for s in &mut self.settlements {
            for (id,item) in catalog.items.iter().enumerate() {
                let desired=if item.nutrition>0 {s.population*2}else{12};
                let stock=s.inventory.count(id as u16);
                let raw=u64::from(item.base_price)*(u64::from(desired)+20)/(u64::from(stock)+20);
                s.prices.insert(id as u16,raw.clamp(u64::from(item.base_price)/4+1,u64::from(item.base_price)*8).min(u64::from(u32::MAX)) as u32);
            }
        }
    }
    pub fn trade_quote(&self,town:usize,item:ItemId,quantity:u32,buy:bool,bag:&Inventory,coins:u64)
        ->std::result::Result<u64,crate::affordances::RuleIssue> {
        use crate::affordances::{ReasonCode as C,RuleIssue as I};
        if quantity==0||quantity>10000 {return Err(I::new(C::InvalidQuantity,"trade quantity must be 1..=10000"));}
        let s=self.settlements.get(town).ok_or_else(||I::new(C::InvalidTarget,"unknown settlement"))?;
        let price=u64::from(*s.prices.get(&item).ok_or_else(||I::new(C::InvalidTarget,"unknown trade item"))?);
        let total=(if buy {price}else{(price*4/5).max(1)})*u64::from(quantity);
        let available=if buy {s.inventory.count(item)}else{bag.count(item)};
        if available<quantity {return Err(I::new(C::Depleted,"insufficient item stock").shortfall(Some(item),u64::from(quantity-available)));}
        let funds=if buy {coins}else{s.treasury};
        if funds<total {return Err(I::new(if buy{C::PlayerFunds}else{C::MarketFunds},"insufficient money to settle trade").shortfall(None,total-funds));}
        let receiver=if buy{bag}else{&s.inventory};let wallet=if buy{s.treasury}else{coins};
        if !receiver.can_add(item,quantity)||wallet.checked_add(total).is_none() {return Err(I::new(C::Capacity,"receiving inventory or wallet is full"));}
        Ok(total)
    }
    pub fn buy(&mut self,town:usize,item:ItemId,quantity:u32,bag:&mut Inventory,coins:&mut u64)->Result<u64> {
        let cost=self.trade_quote(town,item,quantity,true,bag,*coins)?;
        let s=&mut self.settlements[town];s.inventory.transfer(bag,item,quantity)?;
        *coins-=cost;s.treasury+=cost;Ok(cost)
    }
    pub fn sell(&mut self,town:usize,item:ItemId,quantity:u32,bag:&mut Inventory,coins:&mut u64)->Result<u64> {
        let total=self.trade_quote(town,item,quantity,false,bag,*coins)?;
        let s=&mut self.settlements[town];bag.transfer(&mut s.inventory,item,quantity)?;
        s.treasury-=total;*coins+=total;Ok(total)
    }
    pub fn minute(&mut self,atlas:&mut Atlas,catalog:&Catalog,ecology:&mut Ecology,minute:u64,protect_forests:bool) -> Vec<DeliveryReceipt> {
        for town in &mut self.settlements {
            if town.workers_active==0 {for job in &mut town.jobs {job.due_minute=job.due_minute.saturating_add(1);}continue;}
            let mut completed=Vec::new();
            for (i,job) in town.jobs.iter().enumerate() {
                if minute<job.due_minute {continue;}
                let recipe=&catalog.recipes[job.recipe as usize];let mut candidate=town.inventory.clone();
                let valid=recipe.outputs.iter().all(|&(item,n)|n.checked_mul(job.batches).is_some_and(|count|candidate.add(item,count).is_ok()));
                if valid {
                    town.inventory=candidate;let input=catalog.mass(&recipe.inputs)*u64::from(job.batches);let output=catalog.mass(&recipe.outputs)*u64::from(job.batches);
                    self.ledger.produced_g+=output;self.ledger.process_waste_g+=input-output;completed.push(i);
                }
            }
            for i in completed.into_iter().rev() {town.jobs.remove(i);}
        }
        let arrivals=self.advance_caravans(minute);
        if minute%60==0 {
            for si in 0..self.settlements.len() {
                let town=&mut self.settlements[si];let at=town.center;
                if town.population==0||town.workers_active==0 {continue;}
                // Select before harvesting so capacity or policy cannot discard extracted goods.
                let harvest=atlas.cells[town.cell].plants.iter().find_map(|patch| {
                    let item=catalog.plants[patch.species as usize].harvest;
                    let def=&catalog.items[item as usize];
                    if (protect_forests&&def.key=="log")||patch.biomass_g<u64::from(def.mass_g) {return None;}
                    let n=(patch.biomass_g/u64::from(def.mass_g)).min(6) as u32;
                    town.inventory.can_add(item,n).then_some((item,n))
                });
                if let Some((item,n))=harvest {if let Ok((item,n))=ecology.harvest_plant(atlas,catalog,at,Some(item),n) {
                    town.inventory.add(item,n).expect("harvest capacity checked");
                    self.ledger.harvested_g+=u64::from(catalog.items[item as usize].mass_g)*u64::from(n);
                }}
                for key in ["milk","egg","wool","honey"] {
                    let item=catalog.item_id(key).expect("required content");
                    if let Some((hi,count))=ecology.product_available(atlas,catalog,at,item,2,minute/1440,false) {
                        if town.inventory.can_add(item,count)&&ecology.take_product(atlas,catalog,hi,item,count,minute/1440).is_ok() {
                            let _=town.inventory.add(item,count);self.ledger.harvested_g+=u64::from(count)*u64::from(catalog.items[item as usize].mass_g);
                        }
                    }
                }
                // Irrigation and drinking water draw from a real reservoir.
                let cell=&mut atlas.cells[town.cell];let water_item=catalog.item_id("water").expect("required content");
                let n=cell.surface_l.min(8) as u32;
                if town.inventory.can_add(water_item,n) {cell.surface_l-=u64::from(n);let _=town.inventory.add(water_item,n);self.ledger.harvested_g+=u64::from(n)*1000;}
                // Account for these litres in Game after this pass using inventory extraction delta.
                for &recipe_id in &town.recipes {
                    if town.jobs.len()>=4 {break;}
                    let recipe=&catalog.recipes[recipe_id as usize];
                    if recipe.outputs.iter().all(|&(item,_)|town.inventory.count(item)>80) {continue;}
                    if let Ok(job)=reserve_job(&mut town.inventory,catalog,recipe_id,1,minute) {town.jobs.push(job);}
                }
                if atlas.cells[town.cell].fire>0||atlas.cells[town.cell].surface_l>CELL_AREA*1000 {town.prosperity=town.prosperity.saturating_sub(1);town.unrest=(town.unrest+2).min(1000);}
            }
            self.extract_local_minerals(atlas,catalog);
            self.refresh_prices(catalog);self.dispatch_caravans(catalog);
        }
        if minute%1440==0 {
            for town in &mut self.settlements {self.ledger.spoiled_g+=spoil(&mut town.inventory,catalog,atlas.seed,minute/1440,town.id);}
            for road in &mut self.roads {
                if let Some(i)=road.bridge_cell {
                    if atlas.cells[i].surface_l>CELL_AREA*1200 {road.condition=road.condition.saturating_sub(100);}
                }
            }
        }
        arrivals
    }
    /// At most one short extraction job per staffed settlement per hour.
    /// Player and NPC extraction debit the same typed deposit, never a respawning stock.
    fn extract_local_minerals(&mut self,atlas:&mut Atlas,catalog:&Catalog) {
        use crate::geology::Mineral;
        let pickaxe=catalog.item_id("pickaxe").expect("required catalog item");
        for town in &mut self.settlements {
            if town.workers_active==0||town.population==0 {continue;}
            let center=atlas.centre(town.cell);
            let mut regions=Vec::new();
            for dy in -1..=1 {for dx in -1..=1 {if let Some(i)=atlas.index(center.offset(dx*64,dy*64)) {regions.push(i);}}}
            regions.sort_unstable();regions.dedup();
            let mut job=None;
            for mineral in [Mineral::Iron,Mineral::Copper,Mineral::Tin,Mineral::Coal,Mineral::Stone,Mineral::Clay,Mineral::Sand,Mineral::Salt] {
                if mineral.needs_pickaxe()&&town.inventory.count(pickaxe)==0 {continue;}
                let item=catalog.item_id(mineral.item_key()).expect("required mineral content");
                if town.inventory.count(item)>=60 {continue;}
                let mass=u64::from(catalog.items[item as usize].mass_g);
                for &i in &regions {
                    let count=(atlas.cells[i].geology.available(mineral)/mass).min(2) as u32;
                    if count>0&&town.inventory.can_add(item,count) {job=Some((i,mineral,item,count,mass));break;}
                }
                if job.is_some() {break;}
            }
            if let Some((i,mineral,item,count,mass))=job {
                let grams=u64::from(count)*mass;
                if atlas.cells[i].geology.extract(mineral,grams).is_ok() {
                    town.inventory.add(item,count).expect("extraction capacity checked");
                    self.ledger.harvested_g+=grams;
                }
            }
        }
    }
    fn dispatch_caravans(&mut self,catalog:&Catalog) {
        if self.caravans.len()>=64 {return;}
        for ri in 0..self.roads.len() {
            if self.roads[ri].condition==0||self.caravans.iter().any(|c|c.road==ri) {continue;}
            let road=&self.roads[ri];let mut best=None;
            for (from,to) in [(road.from,road.to),(road.to,road.from)] {
                for item in 0..catalog.items.len() {
                    let item=item as u16;let source=&self.settlements[from];let target=&self.settlements[to];
                    if source.inventory.count(item)<24||target.inventory.count(item)>8 {continue;}
                    let price=source.prices[&item];let gain=target.prices[&item].saturating_sub(price);
                    if gain==0 {continue;}
                    let key=(gain,std::cmp::Reverse(item));
                    if best.as_ref().is_none_or(|(k,_,_,_)|key>*k) {best=Some((key,from,to,item));}
                }
            }
            let Some((_,from,to,item))=best else {continue;};
            let unit=u64::from(self.settlements[from].prices[&item]);
            let quantity=(self.settlements[to].treasury/unit).min(12) as u32;
            if quantity==0 {continue;}
            let escrow=unit*u64::from(quantity);
            if self.settlements[from].inventory.remove(item,quantity).is_err() {continue;}
            self.settlements[to].treasury-=escrow;
            self.caravans.push(Caravan {id:self.next_caravan,road:ri,from,to,item,quantity,escrow,remaining_minutes:(road.length_m/50).max(1),waiting:false});self.next_caravan+=1;
        }
    }
    fn advance_caravans(&mut self,minute:u64) -> Vec<DeliveryReceipt> {
        let mut done=Vec::new();let mut arrivals=Vec::new();
        for (i,c) in self.caravans.iter_mut().enumerate() {
            c.waiting=self.roads[c.road].condition==0;if c.waiting {continue;}
            c.remaining_minutes=c.remaining_minutes.saturating_sub(1);
            if self.next_delivery<u64::MAX&&c.remaining_minutes==0&&self.settlements[c.to].inventory.can_add(c.item,c.quantity)&&self.settlements[c.from].treasury.checked_add(c.escrow).is_some() {
                let _=self.settlements[c.to].inventory.add(c.item,c.quantity);self.settlements[c.from].treasury+=c.escrow;
                let receipt=DeliveryReceipt{sequence:self.next_delivery,caravan:c.id,minute,road_id:self.roads[c.road].id,from:c.from,to:c.to,item:c.item,quantity:c.quantity,payment:c.escrow};
                self.next_delivery+=1;arrivals.push(receipt.clone());self.deliveries.push(receipt);
                if self.deliveries.len()>128 {self.deliveries.remove(0);}
                done.push(i);
            }
        }
        for i in done.into_iter().rev() {self.caravans.remove(i);}
        arrivals
    }
    /// Called after a work order has reserved materials and completed labor.
    pub(crate) fn restore_road(&mut self,index:usize,atlas:&Atlas,stream:&mut Streaming)->Result<()> {
        let road=self.roads.get(index).ok_or_else(||Error::invalid("unknown road"))?;
        if road.condition==1000 {return Err(Error::invalid("road already repaired"));}
        // Existing edit keys only: validate every point before publishing any geometry.
        let points:Vec<_>=road.bridge_cell.map(|cell|stream.edits.iter()
            .filter(|(p,e)|atlas.index(**p)==Some(cell)&&e.flags&FLAG_ROAD!=0)
            .map(|(&p,e)|(p,e.clone())).collect()).unwrap_or_default();
        if points.iter().any(|(p,_)|atlas.index(*p).is_none()) {return Err(Error::invalid("invalid road geometry"));}
        for (p,mut edit) in points {edit.flags|=FLAG_BRIDGE;stream.edit(atlas,p,edit)?;}
        self.roads[index].condition=1000;
        Ok(())
    }
    pub fn coin_total(&self)->u64 {self.settlements.iter().map(|s|s.treasury).sum::<u64>()+self.caravans.iter().map(|c|c.escrow).sum::<u64>()}
    pub fn validate(&self,atlas:&Atlas,catalog:&Catalog)->Result<()> {
        if self.settlements.len()!=5||self.roads.len()>10000||self.caravans.len()>64 {return Err(Error::invalid("invalid settlement or transport count"));}
        for s in &self.settlements {
            if atlas.index(s.center)!=Some(s.cell)||s.jobs.len()>16||s.prosperity>1000||s.unrest>1000 {return Err(Error::invalid("invalid settlement state"));}
            if s.prices.len()!=catalog.items.len()||s.prices.iter().any(|(&item,&price)|item as usize>=catalog.items.len()||price==0) {return Err(Error::invalid("invalid market price table"));}
            s.inventory.validate(catalog)?;
            for j in &s.jobs {validate_job(j,catalog)?;}
            if s.recipes.iter().any(|&i|i as usize>=catalog.recipes.len())||s.prices.keys().any(|&i|i as usize>=catalog.items.len()) {return Err(Error::invalid("invalid economic content reference"));}
        }
        for r in &self.roads {
            if r.from>=self.settlements.len()||r.to>=self.settlements.len()||r.cells.iter().any(|&i|i>=atlas.cells.len())||r.bridge_cell.is_some_and(|i|i>=atlas.cells.len())||r.condition>1000 {return Err(Error::invalid("invalid road"));}
        }
        if self.deliveries.windows(2).any(|w|w[0].sequence>=w[1].sequence) {return Err(Error::invalid("arrival receipts are out of order"));}
        if self.deliveries.len()>128 {return Err(Error::invalid("delivery receipt budget exceeded"));}
        let mut receipt_ids=BTreeSet::new();
        for d in &self.deliveries {
            if d.sequence>=self.next_delivery||d.caravan>=self.next_caravan||!receipt_ids.insert(d.caravan)||d.from>=5||d.to>=5||d.item as usize>=catalog.items.len()||d.quantity==0 {
                return Err(Error::invalid("invalid delivery receipt"));
            }
        }
        for c in &self.caravans {
            if c.road>=self.roads.len()||c.from>=5||c.to>=5||c.item as usize>=catalog.items.len()||c.quantity==0 {return Err(Error::invalid("invalid cargo"));}
        }
        Ok(())
    }
}
pub fn reserve_job(bag:&mut Inventory,catalog:&Catalog,recipe:u16,batches:u32,minute:u64)->Result<ProductionJob> {
    if batches==0||batches>100 {return Err(Error::invalid("craft batches must be 1..=100"));}
    let definition=catalog.recipes.get(recipe as usize).ok_or_else(||Error::invalid("unknown recipe"))?;
    if !bag.contains_all(&definition.inputs,batches) {return Err(Error::invalid("missing crafting ingredients"));}
    let due_minute=minute.checked_add(u64::from(definition.minutes)*u64::from(batches)).ok_or_else(||Error::invalid("craft time overflow"))?;
    let rows:Vec<_>=definition.inputs.iter().map(|&(item,n)|
        Ok((item,n.checked_mul(batches).ok_or_else(||Error::invalid("craft quantity overflow"))?)))
        .collect::<Result<_>>()?;
    let cost=crate::resources::quantities(&rows)?;
    let mut reserved=Inventory::default();
    crate::resources::transfer_all(bag,&mut reserved,&cost)?;
    Ok(ProductionJob {recipe,batches,due_minute,reserved})
}
pub fn validate_job(job:&ProductionJob,catalog:&Catalog)->Result<()> {
    let definition=catalog.recipes.get(job.recipe as usize).ok_or_else(||Error::invalid("unknown queued recipe"))?;
    if job.batches==0||job.batches>100 {return Err(Error::invalid("invalid queued batch count"));}
    let mut expected=Inventory::default();
    for &(item,n) in &definition.inputs {expected.add(item,n.checked_mul(job.batches).ok_or_else(||Error::invalid("recipe overflow"))?)?;}
    if expected!=job.reserved {return Err(Error::invalid("work-in-progress does not match reserved inputs"));}Ok(())
}
pub fn spoil(bag:&mut Inventory,catalog:&Catalog,seed:u64,day:u64,owner:u64)->u64 {
    let mut waste=0;
    for (&item,&quantity) in &bag.stacks.clone() {
        let def=&catalog.items[item as usize];if def.perish_days==0 {continue;}
        let days=u32::from(def.perish_days);
        let lost=(quantity/days)+u32::from(roll(seed,411,day,owner,u64::from(item),u64::from(days))<u64::from(quantity%days));
        let _=bag.remove(item,lost);waste+=u64::from(lost)*u64::from(def.mass_g);
    }
    waste
}
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn recipe_reservation_is_atomic_and_time_bound() {
        let c=Catalog::builtin().unwrap();let mut bag=Inventory::default();let log=c.item_id("log").unwrap();let r=c.recipe_id("split_firewood").unwrap();
        let before=bag.clone();assert!(reserve_job(&mut bag,&c,r,1,0).is_err());assert_eq!(bag,before);
        bag.add(log,1).unwrap();let job=reserve_job(&mut bag,&c,r,1,0).unwrap();assert_eq!(bag.count(log),0);assert!(job.due_minute>0);validate_job(&job,&c).unwrap();
    }
}

#[cfg(test)]
mod living_resource_tests {
    use super::*;
    use crate::{Game,Settings,geology::Mineral};
    fn world()->Game {Game::new(Settings{seed:42,size_m:1024,active_radius:0,sandbox:false}).unwrap()}
    #[test]
    fn npc_extraction_debits_the_same_reserve_seen_by_player_mining() {
        let mut g=world();let stone=g.catalog.item_id("stone").unwrap();
        for town in &mut g.economy.settlements {town.workers_active=0;}
        g.economy.settlements[0].workers_active=1;
        let before:u64=g.atlas.cells.iter().map(|c|c.geology.available(Mineral::Stone)).sum();
        let bag=g.economy.settlements[0].inventory.count(stone);
        let mass=u64::from(g.catalog.items[stone as usize].mass_g);let ledger=g.economy.ledger.harvested_g;
        g.economy.extract_local_minerals(&mut g.atlas,&g.catalog);
        let after:u64=g.atlas.cells.iter().map(|c|c.geology.available(Mineral::Stone)).sum();
        assert_eq!(before-after,2*mass);assert_eq!(g.economy.settlements[0].inventory.count(stone),bag+2);
        assert_eq!(g.economy.ledger.harvested_g-ledger,2*mass);
        for c in &g.atlas.cells {c.geology.validate().unwrap();}
    }
    #[test]
    fn forest_protection_also_changes_npc_harvest_not_only_player_permissions() {
        let mut protected=world();let oak=protected.catalog.plants.iter().position(|p|p.key=="oak").unwrap() as u16;
        let log=protected.catalog.item_id("log").unwrap();let cell=protected.economy.settlements[0].cell;
        protected.atlas.cells[cell].plants=vec![PlantPatch{species:oak,biomass_g:100_000,capacity_g:200_000,age_days:100,growth_remainder:0,seed_bank:0}];
        for town in &mut protected.economy.settlements {town.jobs.clear();town.recipes.clear();town.workers_active=0;}
        protected.economy.settlements[0].workers_active=1;protected.economy.settlements[0].inventory=Inventory::default();
        let mut unprotected=protected.clone();
        protected.economy.minute(&mut protected.atlas,&protected.catalog,&mut protected.ecology,60,true);
        unprotected.economy.minute(&mut unprotected.atlas,&unprotected.catalog,&mut unprotected.ecology,60,false);
        assert_eq!(protected.economy.settlements[0].inventory.count(log),0);
        assert_eq!(unprotected.economy.settlements[0].inventory.count(log),6);
    }
}

#[cfg(test)]
mod work_delivery_tests {
    use super::*;
    use crate::{Action,Game,Settings,work::WorkStatus};
    #[test]
    fn reopening_a_crossing_enables_a_real_debit_transit_credit_path() {
        let mut g=Game::new_scenario(Settings{seed:42,size_m:1024,active_radius:0,sandbox:false},"river-crossing").unwrap();
        for w in &mut g.weather.cells {w.kind=crate::weather::WeatherKind::Clear;}
        let total=g.coin_total();
        g.economy.dispatch_caravans(&g.catalog);
        assert!(!g.economy.caravans.iter().any(|c|c.road==0));
        g.command(g.scenario_action().unwrap()).unwrap();let job=*g.work.orders.keys().next_back().unwrap();
        for _ in 0..g.work.orders[&job].labor_ticks {g.tick+=1;g.advance_work().unwrap();}
        assert_eq!(g.work.orders[&job].status,WorkStatus::Completed);
        let stock=g.economy.settlements[1].inventory.clone();
        g.economy.dispatch_caravans(&g.catalog);
        let caravan=g.economy.caravans.iter().find(|c|c.road==0).expect("shortage has a supplier").clone();
        assert_eq!(stock,g.economy.settlements[1].inventory,"opening/dispatch is not arrival");
        let minute=g.minute();for _ in 0..caravan.remaining_minutes {g.economy.advance_caravans(minute);}
        let receipt=g.economy.deliveries.iter().find(|r|r.caravan==caravan.id).unwrap();
        assert_eq!(receipt.road_id,g.economy.roads[0].id);
        assert_eq!(g.economy.settlements[caravan.to].inventory.count(caravan.item),stock.count(caravan.item)+caravan.quantity);
        let after=g.economy.settlements[caravan.to].inventory.clone();g.economy.advance_caravans(minute);
        assert_eq!(g.economy.settlements[caravan.to].inventory,after);assert_eq!(g.coin_total(),total);
    }
    #[test]
    fn a_worker_on_a_project_cannot_also_generate_a_workshop_wage() {
        let mut g=Game::new_scenario(Settings{seed:42,size_m:1024,active_radius:0,sandbox:false},"dry-fields").unwrap();
        for w in &mut g.weather.cells {w.kind=crate::weather::WeatherKind::Clear;}
        g.command(g.scenario_action().unwrap()).unwrap();let job=*g.work.orders.keys().next_back().unwrap();
        let npc=g.society.people.iter().find(|p|p.adult(0)).unwrap().id;let at=g.player.position;
        {let p=g.society.person_mut(npc).unwrap();p.position=at;p.workplace=at.tile();p.hunger=100;p.fatigue=100;}
        g.command(Action::HireWork{id:job,npc}).unwrap();
        let purse=g.society.person(npc).unwrap().coins;let assignments=g.work_assignments();
        g.society.minute_with_work(&g.atlas,&g.stream,&mut g.economy,&g.catalog,&g.weather,540,g.player.position,0,&assignments);
        assert_eq!(g.society.person(npc).unwrap().coins,purse);
        let town=g.society.person(npc).unwrap().settlement;
        let expected=g.society.people.iter().filter(|p|p.settlement==town&&p.hp>0&&p.intent==crate::society::Intent::Work
            &&p.position.tile().distance2(p.workplace)<=16&&!assignments.contains_key(&p.id)).count() as u16;
        assert_eq!(g.economy.settlements[town].workers_active,expected);
    }
}
