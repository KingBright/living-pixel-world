use std::collections::{BTreeMap,BTreeSet};
use crate::{actions::*,binary_struct,codec::Binary,content::{Catalog,Diet},ecology::{Ecology,Herd},economy::{self,Economy,ProductionJob},navigation::walkable,
    quests::{ContractStatus,Goal,QuestBook},society::{Intent,Memory,Society},streaming::{self,Streaming,TileEdit},terrain::*,types::*,weather::Weather,Error,Result};

pub const RUNTIME_VERSION:u32=4;
pub const MAX_ACTIONS:usize=100_000;

#[derive(Debug,Clone,PartialEq,Eq)]
pub struct Settings {pub seed:u64,pub size_m:i32,pub active_radius:u8,pub sandbox:bool}
impl Default for Settings {fn default()->Self {Self{seed:42,size_m:8000,active_radius:1,sandbox:false}}}
binary_struct!(Settings {seed,size_m,active_radius,sandbox});
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct Equipment {pub item:ItemId,pub durability:u16}
binary_struct!(Equipment {item,durability});
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct Player {
    pub position:Position,pub dx:i8,pub dy:i8,pub facing:Pos,pub hp:u16,pub stamina:u16,pub hunger:u16,pub coins:u64,
    pub inventory:Inventory,pub equipment:Option<Equipment>,pub spare_equipment:Vec<Equipment>,pub crafting:Vec<ProductionJob>,pub sleeping:bool,
    pub attack_ready:u64,pub swing_tick:Option<u64>,pub dodge_until:u64,pub invulnerable_until:u64,pub gather_ready:u64,
    pub wanted:u16,pub reputation:i16,pub defeated:BTreeSet<EntityId>,pub visited:BTreeSet<usize>,pub deaths:u32,pub surveys:BTreeSet<usize>,pub light_until:u64,
}
binary_struct!(Player {position,dx,dy,facing,hp,stamina,hunger,coins,inventory,equipment,spare_equipment,crafting,sleeping,attack_ready,swing_tick,dodge_until,invulnerable_until,gather_ready,wanted,reputation,defeated,visited,deaths,surveys,light_until});
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct Structure {pub id:u64,pub kind:BuildKind,pub at:Pos,pub health:u16,pub open:bool,pub footprint:Vec<(Pos,i16)>,pub inventory:Inventory}
binary_struct!(Structure {id,kind,at,health,open,footprint,inventory});
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct GroundLoot {pub id:u64,pub at:Pos,pub inventory:Inventory,pub owner:u64}
binary_struct!(GroundLoot {id,at,inventory,owner});
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct Projectile {pub id:u64,pub position:Position,pub vx:i32,pub vy:i32,pub damage:u16,pub expires:u64}
binary_struct!(Projectile {id,position,vx,vy,damage,expires});
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct WorldEvent {pub id:u64,pub tick:u64,pub at:Pos,pub kind:String,pub text:String}
binary_struct!(WorldEvent {id,tick,at,kind,text});

#[derive(Debug,Clone)]
pub struct Game {
    pub settings:Settings,pub tick:u64,pub catalog:Catalog,pub atlas:Atlas,pub stream:Streaming,pub weather:Weather,
    pub ecology:Ecology,pub economy:Economy,pub society:Society,pub quests:QuestBook,pub player:Player,pub council:crate::civic::Council,
    pub structures:BTreeMap<u64,Structure>,pub loot:BTreeMap<u64,GroundLoot>,pub projectiles:Vec<Projectile>,
    pub water:WaterLedger,pub initial_coins:u64,pub next_id:u64,pub events:Vec<WorldEvent>,pub actions:Vec<RecordedAction>,pub next_sequence:u64,
}
binary_struct!(Game {settings,tick,catalog,atlas,stream,weather,ecology,economy,society,quests,player,council,structures,loot,projectiles,water,initial_coins,next_id,events,actions,next_sequence});
impl Game {
    pub fn new(settings:Settings)->Result<Self> {Self::with_catalog(settings,Catalog::builtin()?)}
    pub fn with_catalog(settings:Settings,catalog:Catalog)->Result<Self> {
        catalog.validate()?;
        let mut atlas=Atlas::generate(settings.seed,settings.size_m,&catalog)?;
        let mut stream=Streaming::new(settings.active_radius)?;
        let economy=Economy::new(&mut atlas,&catalog,&mut stream)?;
        let society=Society::new(&atlas,&economy);
        let mut ecology=Ecology::new(&atlas,&catalog);
        for town in &economy.settlements {
            for key in ["cow","chicken","sheep","honey_bee"] {
                let species=catalog.animals.iter().position(|d|d.key==key).expect("catalog integration validated");
                let hi=ecology.herds.len();let id=(2u64<<60)|((hi as u64)<<32);let count=if key=="chicken"{6}else{2};
                ecology.herds.push(Herd{id,species:species as u16,cell:town.cell,members:(1..=count).map(|serial|id|serial).collect(),next_serial:count as u32+1,
                    reserve_g:u64::from(catalog.animals[species].food_g_day)*count*10,birth_credit:0,disease:0,injuries:BTreeMap::new(),product_day:0,product_used_g:0});
            }
        }
        let weather=Weather::new(&atlas);let mut quests=QuestBook::new(&atlas,&economy,&catalog)?;
        let start=economy.settlements[0].center;
        let mut inventory=Inventory::default();
        for (key,n) in [("bread",6),("water",4),("knife",1),("axe",1),("seed",6),("torch",1),("rope",2)] {inventory.add(catalog.item_id(key)?,n)?;}
        // One authored threat has a real cohort, body and stable identity, initialized once.
        let wolf=catalog.animals.iter().position(|a|a.key=="wolf").ok_or_else(||Error::invalid("missing story animal wolf"))?;
        let den=start.offset(90,0);let den_cell=atlas.index(den).unwrap_or(economy.settlements[0].cell);
        let herd_index=ecology.herds.len();let herd_id=(2u64<<60)|((herd_index as u64)<<32);let wolf_id=herd_id|1;
        ecology.herds.push(Herd {id:herd_id,species:wolf as u16,cell:den_cell,members:vec![wolf_id],next_serial:2,reserve_g:100_000,birth_credit:0,disease:0,injuries:BTreeMap::new(),product_day:0,product_used_g:0});
        if let Some(c)=quests.contracts.iter_mut().find(|c|c.goal==Goal::Hunt) {c.target=atlas.centre(den_cell);c.target_id=wolf_id;}
        if let Some(c)=quests.contracts.iter().find(|c|c.goal==Goal::Clean) {if let Some(i)=atlas.index(c.target) {atlas.cells[i].pollutant_g=1_000_000;}}
        let player=Player {position:Position::at(start),dx:0,dy:0,facing:Pos::new(0,1),hp:100,stamina:100,hunger:100,coins:200,inventory,equipment:None,spare_equipment:Vec::new(),crafting:Vec::new(),sleeping:false,
            attack_ready:0,swing_tick:None,dodge_until:0,invulnerable_until:0,gather_ready:0,wanted:0,reputation:0,defeated:BTreeSet::new(),visited:BTreeSet::new(),deaths:0,surveys:BTreeSet::new(),light_until:0};
        stream.ensure(&mut atlas,start)?;
        let active=stream.active_ids(&atlas);ecology.promote(&atlas,&catalog,&active);
        let initial_water=atlas.total_water();let initial_coins=economy.coin_total()+society.coin_total()+200;
        let council=crate::civic::Council::new(&society,0);
        let mut game=Self {settings,tick:8*60*TICKS_PER_MINUTE,catalog,atlas,stream,weather,ecology,economy,society,quests,player,council,
            structures:BTreeMap::new(),loot:BTreeMap::new(),projectiles:Vec::new(),water:WaterLedger{initial_l:initial_water,..WaterLedger::default()},initial_coins,next_id:10_000_000,
            events:Vec::new(),actions:Vec::new(),next_sequence:0};
        game.emit("arrival","You arrive at Rivermeet. The valley is already at work.",start,None);
        game.validate()?;Ok(game)
    }
    pub fn minute(&self)->u64 {self.tick/TICKS_PER_MINUTE}
    pub fn day(&self)->u64 {self.minute()/1440+1}
    pub fn season(&self)->Season {Season::from_minute(self.minute())}
    pub fn checksum(&self)->u64 {
        // Only authoritative state belongs in the hash. Journal segment boundaries do not.
        let mut bytes=Vec::new();RUNTIME_VERSION.encode(&mut bytes);
        macro_rules! fields {($($field:ident),* $(,)?)=>{$(self.$field.encode(&mut bytes);)*};}
        fields!(settings,tick,catalog,atlas,stream,weather,ecology,economy,society,quests,player,council,
            structures,loot,projectiles,water,initial_coins,next_id,events);
        sim_core::checksum64(bytes)
    }
    pub fn coin_total(&self)->u64 {self.economy.coin_total()+self.society.coin_total()+self.quests.coin_total()+self.player.coins}
    pub fn emit(&mut self,kind:&str,text:&str,at:Pos,town:Option<usize>) {
        let id=self.next_id;self.next_id+=1;
        self.events.push(WorldEvent{id,tick:self.tick,at,kind:kind.into(),text:text.into()});
        if self.events.len()>256 {self.events.remove(0);}
        self.society.remember(at,town,Memory{minute:self.minute(),kind:kind.into(),subject:id,value:0,text:text.into()});
    }
    pub(crate) fn require_near(&self,at:Pos,metres:i64)->Result<()> {
        if self.atlas.index(at).is_none()||self.player.position.tile().distance2(at)>metres*metres {Err(Error::invalid("target is out of reach"))}else{Ok(())}
    }
    pub(crate) fn require_town(&self,town:usize)->Result<()> {
        let s=self.economy.settlements.get(town).ok_or_else(||Error::invalid("unknown settlement"))?;self.require_near(s.center,32)
    }
    pub fn has_station(&self,station:&str)->bool {
        self.economy.station_near(self.player.position.tile(),station)||(station=="campfire"&&self.structures.values().any(|s|s.kind==BuildKind::Campfire&&s.health>0&&s.at.distance2(self.player.position.tile())<=36))
    }
    fn require_sandbox(&self)->Result<()> {if self.settings.sandbox {Ok(())}else{Err(Error::invalid("instrumentation requires a sandbox world"))}}
    pub fn carry_limit(&self)->u64 {
        if self.catalog.item_id("cart").ok().is_some_and(|id|self.player.inventory.count(id)>0) {300_000}else{80_000}
    }
    pub fn equipment_mass(&self)->u64 {
        self.player.equipment.iter().chain(&self.player.spare_equipment).map(|e|u64::from(self.catalog.items[e.item as usize].mass_g)).sum()
    }
    pub fn carried_mass(&self)->u64 {self.catalog.inventory_mass(&self.player.inventory)+self.equipment_mass()}
    pub(crate) fn can_receive(&self,item:ItemId,n:u32)->Result<()> {
        let def=self.catalog.items.get(item as usize).ok_or_else(||Error::invalid("unknown item"))?;
        if !self.player.inventory.can_add(item,n)||self.carried_mass().saturating_add(u64::from(n)*u64::from(def.mass_g))>self.carry_limit() {return Err(Error::invalid("backpack capacity exceeded"));}Ok(())
    }
    pub fn command(&mut self,action:Action)->Result<String> {
        if self.actions.len()>=MAX_ACTIONS {return Err(Error::invalid("action segment full; checkpoint it before more commands"));}
        if self.player.hp==0&&!matches!(action,Action::Respawn) {return Err(Error::invalid("you are incapacitated; respawn to continue"));}
        let response=self.apply(&action)?;
        self.actions.push(RecordedAction {tick:self.tick,sequence:self.next_sequence,action});self.next_sequence+=1;
        self.stream.sync_totals(&mut self.atlas);
        Ok(response)
    }
    fn apply(&mut self,action:&Action)->Result<String> {
        match *action {
            Action::Talk{npc,topic}=>self.converse(npc,topic),
            Action::Give{npc,item,quantity}=>self.give_item(npc,item,quantity),
            Action::Register{town}=>self.register_citizen(town as usize),
            Action::JoinFaction{faction}=>self.join_faction(faction),
            Action::StandForElection=>self.stand_for_election(),
            Action::Vote{candidate}=>self.vote(candidate),
            Action::SetTax{permille}=>self.set_tax(permille),
            Action::SetPolicy{policy,enabled}=>self.set_policy(policy,enabled),
            Action::Donate{town,coins}=>self.donate(town as usize,coins),
            Action::UseItem{item,at}=>self.use_item(item,at),
            Action::Plant{species,at}=>self.plant_seed(species,at),
            Action::RepairEquipment=>self.repair_equipment(),
            Action::Survey{at}=>self.survey(at),
            Action::Move{dx,dy}=>{
                if !(-1..=1).contains(&dx)||!(-1..=1).contains(&dy) {return Err(Error::invalid("movement axes must be -1, 0, or 1"));}
                self.player.dx=dx;self.player.dy=dy;if dx!=0||dy!=0 {self.player.facing=Pos::new(i32::from(dx),i32::from(dy));self.player.sleeping=false;}
                Ok("movement updated".into())
            }
            Action::Gather{at,item,quantity}=>self.gather(at,item,quantity),
            Action::Craft{recipe,batches}=>{
                let definition=self.catalog.recipes.get(recipe as usize).ok_or_else(||Error::invalid("unknown recipe"))?;
                if self.player.crafting.len()>=4||!self.has_station(&definition.station) {return Err(Error::invalid("crafting queue is full or station is out of reach"));}
                let title=definition.name.clone();let minute=self.minute();let job=economy::reserve_job(&mut self.player.inventory,&self.catalog,recipe,batches,minute)?;
                self.player.crafting.push(job);Ok(format!("Queued {batches} batch(es): {title}"))
            }
            Action::CancelCraft{slot}=>{
                let job=self.player.crafting.get(slot as usize).ok_or_else(||Error::invalid("unknown crafting slot"))?;
                let mut candidate=self.player.inventory.clone();for (&id,&n) in &job.reserved.stacks {candidate.add(id,n)?;}
                if self.catalog.inventory_mass(&candidate)+self.equipment_mass()>self.carry_limit() {return Err(Error::invalid("no room to return ingredients"));}
                self.player.inventory=candidate;self.player.crafting.remove(slot as usize);Ok("Ingredients returned.".into())
            }
            Action::Buy{town,item,quantity}=>{
                self.require_town(town as usize)?;self.can_receive(item,quantity)?;
                let cost=self.economy.buy(town as usize,item,quantity,&mut self.player.inventory,&mut self.player.coins)?;
                Ok(format!("Bought {quantity} for {cost} copper."))
            }
            Action::Sell{town,item,quantity}=>{
                self.require_town(town as usize)?;let pay=self.economy.sell(town as usize,item,quantity,&mut self.player.inventory,&mut self.player.coins)?;
                Ok(format!("Sold {quantity} for {pay} copper."))
            }
            Action::Eat{item}=>{
                let def=self.catalog.items.get(item as usize).ok_or_else(||Error::invalid("unknown item"))?;
                if def.nutrition==0&&def.group!="medicine" {return Err(Error::invalid("this item is not consumable"));}
                let nutrition=def.nutrition;let medicine=def.group=="medicine";let mass=def.mass_g;
                self.player.inventory.remove(item,1)?;self.player.hunger=self.player.hunger.saturating_sub(nutrition*10);
                if medicine {self.player.hp=(self.player.hp+35).min(100);}
                self.economy.ledger.consumed_g+=u64::from(mass);Ok("Consumed one item.".into())
            }
            Action::Equip{item}=>{
                let def=self.catalog.items.get(item as usize).ok_or_else(||Error::invalid("unknown equipment"))?;
                if def.durability==0 {return Err(Error::invalid("this item cannot be equipped"));}
                if self.player.equipment.as_ref().is_some_and(|e|e.item==item) {return Ok("Already equipped.".into());}
                let durability=def.durability;
                let existing=self.player.spare_equipment.iter().position(|e|e.item==item);
                if existing.is_none()&&self.player.equipment.is_some()&&self.player.spare_equipment.len()>=32 {return Err(Error::invalid("equipment rack is full"));}
                let next=if let Some(i)=existing {self.player.spare_equipment.remove(i)}else{
                    self.player.inventory.remove(item,1)?;Equipment{item,durability}
                };
                if let Some(old)=self.player.equipment.replace(next) {self.player.spare_equipment.push(old);}
                Ok("Equipment ready. Existing wear is preserved.".into())
            }
            Action::Attack=>{
                if self.tick<self.player.attack_ready||self.player.stamina<12 {return Err(Error::invalid("attack is cooling down or stamina is too low"));}
                self.player.stamina-=12;self.player.attack_ready=self.tick+32;self.player.swing_tick=Some(self.tick+9);self.player.sleeping=false;Ok("Attack committed.".into())
            }
            Action::Dodge=>{
                if self.tick<self.player.dodge_until+30||self.player.stamina<25 {return Err(Error::invalid("cannot dodge yet"));}
                self.player.stamina-=25;self.player.dodge_until=self.tick+14;self.player.invulnerable_until=self.tick+10;Ok("Dodge.".into())
            }
            Action::Fire{target}=>self.fire_arrow(target),
            Action::Build{kind,at}=>self.build(kind,at),
            Action::ToggleGate{id}=>{
                let gate=self.structures.get(&id).ok_or_else(||Error::invalid("unknown structure"))?;
                self.require_near(gate.at,4)?;if gate.kind!=BuildKind::Gate {return Err(Error::invalid("structure is not a gate"));}
                let open=!gate.open;let footprint=gate.footprint.clone();let at=gate.at;
                for (p,base) in footprint {let old=self.stream.edits.get(&p).map(|e|e.flags).unwrap_or(0);let flags=if open {(old|FLAG_GATE)&!FLAG_WALL}else{old|FLAG_GATE|FLAG_WALL};self.stream.edit(&self.atlas,p,TileEdit{elevation_dm:Some(if open{base}else{base.saturating_add(25)}),flags})?;}
                self.structures.get_mut(&id).expect("validated gate").open=open;
                self.emit("gate",if open{"The sluice gate opened."}else{"The sluice gate closed."},at,None);Ok(if open{"Gate open."}else{"Gate closed."}.into())
            }
            Action::RepairRoad{road}=>{
                let r=self.economy.roads.get(road as usize).ok_or_else(||Error::invalid("unknown road"))?;
                let at=r.bridge_cell.map(|i|self.atlas.centre(i)).unwrap_or(self.economy.settlements[r.from].center);self.require_near(at,12)?;
                self.economy.repair_road(road as usize,&self.atlas,&mut self.stream,&mut self.player.inventory,&self.catalog)?;
                self.emit("repair","A trade crossing has been restored.",at,Some(0));Ok("The road is open to trade.".into())
            }
            Action::CleanWater{at}=>{
                self.require_near(at,3)?;let cell=self.atlas.index(at).ok_or_else(||Error::invalid("outside world"))?;
                if self.atlas.cells[cell].pollutant_g==0 {return Err(Error::invalid("there is no pollution to remove"));}
                let charcoal=self.catalog.item_id("charcoal")?;self.player.inventory.remove(charcoal,1)?;
                let removed=self.atlas.cells[cell].pollutant_g.min(250_000);self.atlas.cells[cell].pollutant_g-=removed;self.ecology.ledger.detoxified_g+=removed;
                self.economy.ledger.consumed_g+=u64::from(self.catalog.items[charcoal as usize].mass_g);Ok(format!("Removed {removed} g of abstract pollutant load."))
            }
            Action::Accept{contract}=>{
                let town=self.quests.find(contract).ok_or_else(||Error::invalid("unknown contract"))?.town;self.require_town(town)?;
                let minute=self.minute();self.quests.accept(contract,&mut self.economy,minute)?;Ok("Contract accepted; reward is escrowed.".into())
            }
            Action::Claim{contract}=>self.claim(contract),
            Action::Abandon{contract}=>{self.quests.abandon(contract,&mut self.economy)?;Ok("Contract released; escrow returned.".into())}
            Action::Deposit{chest,item,quantity}=>self.chest_transfer(chest,item,quantity,false),
            Action::Withdraw{chest,item,quantity}=>self.chest_transfer(chest,item,quantity,true),
            Action::Loot{id}=>{
                let drop=self.loot.get(&id).ok_or_else(||Error::invalid("unknown ground loot"))?;self.require_near(drop.at,2)?;
                let mut bag=self.player.inventory.clone();for (&item,&n) in &drop.inventory.stacks {bag.add(item,n)?;}
                if self.catalog.inventory_mass(&bag)+self.equipment_mass()>self.carry_limit() {return Err(Error::invalid("backpack capacity exceeded"));}
                let theft=drop.owner!=0;let at=drop.at;self.player.inventory=bag;self.loot.remove(&id);
                if theft {self.player.wanted=(self.player.wanted+100).min(1000);self.emit("theft","Goods were taken without their owners consent.",at,None);}
                Ok("Loot collected.".into())
            }
            Action::Rest{sleeping}=>{self.player.sleeping=sleeping;self.player.dx=0;self.player.dy=0;Ok(if sleeping{"Resting."}else{"Awake."}.into())}
            Action::Respawn=>{
                if self.player.hp!=0 {return Err(Error::invalid("you are not incapacitated"));}
                let penalty=self.player.coins/10;self.player.coins-=penalty;self.economy.settlements[0].treasury+=penalty;
                self.player.hp=100;self.player.stamina=100;self.player.hunger=200;self.player.wanted=0;self.player.dx=0;self.player.dy=0;
                self.player.position=Position::at(self.economy.settlements[0].center);self.stream.ensure(&mut self.atlas,self.player.position.tile())?;Ok("Recovered at Rivermeet.".into())
            }
            Action::Ignite{at}=>{
                self.require_near(at,3)?;let torch=self.catalog.item_id("torch")?;
                if self.player.inventory.count(torch)==0 {return Err(Error::invalid("a torch is required"));}
                let i=self.atlas.index(at).ok_or_else(||Error::invalid("outside world"))?;
                if self.atlas.cells[i].plant_mass()==0 {return Err(Error::invalid("nothing flammable here"));}
                self.atlas.cells[i].fire=self.atlas.cells[i].fire.max(350);
                if let Some(town)=self.economy.nearest(at,64) {self.player.wanted=(self.player.wanted+200).min(1000);self.emit("arson","A fire was started near the settlement.",at,Some(town));}
                Ok("Vegetation ignited.".into())
            }
            Action::Pour{at,litres}=>{
                self.require_sandbox()?;let i=self.atlas.index(at).ok_or_else(||Error::invalid("outside world"))?;
                if litres>1_000_000 {return Err(Error::invalid("injection limit is 1000000 litres per command"));}
                self.atlas.cells[i].surface_l+=u64::from(litres);self.water.injected_l+=u64::from(litres);self.stream.reconcile(&self.atlas);Ok("Water source recorded.".into())
            }
            Action::Rain{millimetres}=>{
                self.require_sandbox()?;if millimetres>100 {return Err(Error::invalid("rain command limit is 100 mm"));}
                for c in &mut self.atlas.cells {c.surface_l+=u64::from(millimetres)*CELL_AREA;}
                self.water.injected_l+=u64::from(millimetres)*CELL_AREA*self.atlas.cells.len() as u64;self.stream.reconcile(&self.atlas);Ok("Instrumented rainfall recorded.".into())
            }
            Action::Teleport{at}=>{
                self.require_sandbox()?;if self.atlas.index(at).is_none() {return Err(Error::invalid("outside world"));}
                self.stream.ensure(&mut self.atlas,at)?;self.player.position=Position::at(at);self.player.dx=0;self.player.dy=0;
                self.ecology.promote(&self.atlas,&self.catalog,&self.stream.active_ids(&self.atlas));Ok("Observer moved.".into())
            }
            Action::EditHeight{at,elevation_dm}=>{
                self.require_sandbox()?;let mut e=self.stream.edits.get(&at).cloned().unwrap_or_default();e.elevation_dm=Some(elevation_dm);
                self.stream.edit(&self.atlas,at,e)?;Ok("Terrain edited without creating or removing water.".into())
            }
        }
    }
    fn gather(&mut self,at:Pos,preferred:Option<ItemId>,quantity:u32)->Result<String> {
        self.require_near(at,3)?;
        if quantity==0||quantity>8||self.tick<self.player.gather_ready||self.player.stamina<5 {return Err(Error::invalid("gather needs stamina, a ready tool and quantity 1..=8"));}
        let cell=self.atlas.index(at).expect("validated position");
        if let Some(item)=preferred {if item as usize>=self.catalog.items.len() {return Err(Error::invalid("unknown item"));}}
        if let Some(item)=preferred {
            let key=self.catalog.items[item as usize].key.clone();
            if ["milk","egg","wool","honey","fish"].contains(&key.as_str()) {
                if key=="fish"&&!self.player.equipment.as_ref().is_some_and(|e|self.catalog.items[e.item as usize].key=="net") {return Err(Error::invalid("fishing requires an equipped net"));}
                let day=self.minute()/1440;
                let (herd,count)=self.ecology.product_available(&self.atlas,&self.catalog,at,item,quantity,day,true).ok_or_else(||Error::invalid("no reachable animal product is ready"))?;
                self.can_receive(item,count)?;
                self.ecology.take_product(&mut self.atlas,&self.catalog,herd,item,count,day)?;
                self.player.inventory.add(item,count)?;self.economy.ledger.harvested_g+=u64::from(self.catalog.items[item as usize].mass_g)*u64::from(count);
                self.player.gather_ready=self.tick+30;self.player.stamina-=5;
                if key=="fish" {self.wear_equipment();}
                return Ok(format!("Collected {count} {} from an actual cohort.",self.catalog.items[item as usize].name));
            }
        }
        let water_id=self.catalog.item_id("water")?;
        let plant=self.atlas.cells[cell].plants.iter().find_map(|p| {
            let item=self.catalog.plants[p.species as usize].harvest;
            let mass=u64::from(self.catalog.items[item as usize].mass_g);
            if preferred.is_none_or(|id|id==item)&&p.biomass_g>=mass {Some((item,(p.biomass_g/mass).min(u64::from(quantity)) as u32))}else{None}
        });
        let (item,count,source)=if preferred==Some(water_id) {
            (water_id,self.atlas.cells[cell].surface_l.min(u64::from(quantity)) as u32,1u8)
        } else if let Some((item,n))=plant {(item,n,0)}
        else if let Some(item)=preferred {
            let key=self.catalog.items[item as usize].key.as_str();
            let mineral=crate::geology::Mineral::from_item(key)
                .ok_or_else(||Error::invalid("that resource is not available here"))?;
            if ["iron_ore","copper_ore","tin_ore","coal"].contains(&key)&&!self.player.equipment.as_ref().is_some_and(|e|self.catalog.items[e.item as usize].key=="pickaxe") {return Err(Error::invalid("ore extraction requires an equipped pickaxe"));}
            let mass=u64::from(self.catalog.items[item as usize].mass_g);
            (item,(self.atlas.cells[cell].geology.available(mineral)/mass).min(u64::from(quantity)) as u32,2)
        } else {return Err(Error::invalid("there is nothing ready to gather here"));};
        if self.council.forest_protection&&self.catalog.items[item as usize].key=="log"&&self.economy.nearest(at,256).is_some() {
            return Err(Error::invalid("the forest protection ordinance forbids local logging"));
        }
        if count==0 {return Err(Error::invalid("the resource stock is depleted"));}self.can_receive(item,count)?;
        let mass=u64::from(self.catalog.items[item as usize].mass_g)*u64::from(count);
        match source {
            0=>{let _=self.ecology.harvest_plant(&mut self.atlas,&self.catalog,at,Some(item),count)?;}
            1=>{self.atlas.cells[cell].surface_l-=u64::from(count);self.water.harvested_l+=u64::from(count);self.stream.reconcile(&self.atlas);}
            _=>{
                let mineral=crate::geology::Mineral::from_item(&self.catalog.items[item as usize].key)
                    .ok_or_else(||Error::invalid("invalid extraction source"))?;
                self.atlas.cells[cell].geology.extract(mineral,mass)?;
                if mineral.needs_pickaxe() {self.wear_equipment();}
            }
        }
        self.player.inventory.add(item,count)?;self.player.stamina-=5;self.player.gather_ready=self.tick+30;
        self.economy.ledger.harvested_g+=mass;
        Ok(format!("Gathered {count} {}.",self.catalog.items[item as usize].name))
    }
    fn chest_transfer(&mut self,id:u64,item:ItemId,quantity:u32,withdraw:bool)->Result<String> {
        if quantity==0||quantity>10000 {return Err(Error::invalid("storage quantity must be 1..=10000"));}
        let chest=self.structures.get(&id).ok_or_else(||Error::invalid("unknown chest"))?;
        self.require_near(chest.at,3)?;if chest.kind!=BuildKind::Chest {return Err(Error::invalid("this is not a storage chest"));}
        if withdraw {self.can_receive(item,quantity)?;}
        let chest=self.structures.get_mut(&id).expect("validated chest");
        if withdraw {chest.inventory.transfer(&mut self.player.inventory,item,quantity)?;}
        else {self.player.inventory.transfer(&mut chest.inventory,item,quantity)?;}
        Ok("Storage transfer settled.".into())
    }
    fn build(&mut self,kind:BuildKind,at:Pos)->Result<String> {
        self.require_near(at,4)?;
        if self.structures.len()>=10000||self.structures.values().any(|s|s.footprint.iter().any(|(p,_)|*p==at)) {return Err(Error::invalid("building limit reached or site occupied"));}
        let costs:&[(&str,u32)]=match kind {
            BuildKind::Campfire=>&[("firewood",2),("stone",2)],BuildKind::Gate=>&[("plank",4),("rope",1)],
            BuildKind::Bridge=>&[("plank",4),("rope",1)],BuildKind::Wall=>&[("stone",3)],
            BuildKind::Farm=>&[("seed",1)],BuildKind::Well=>&[("stone",5),("rope",1)],BuildKind::Chest=>&[("plank",2),("nail",2)],
        };
        let ingredients:Vec<_>=costs.iter().map(|&(key,n)|Ok((self.catalog.item_id(key)?,n))).collect::<Result<_>>()?;
        if !self.player.inventory.contains_all(&ingredients,1) {return Err(Error::invalid("missing construction materials"));}
        let mut footprint=Vec::new();let width=if kind==BuildKind::Gate||kind==BuildKind::Bridge {5}else{1};
        for j in 0..width {
            let at=at.offset(j-width/2,0);if self.atlas.index(at).is_none()||self.stream.tile(&self.atlas,at).flags&FLAG_WALL!=0||self.structures.values().any(|s|s.footprint.iter().any(|(p,_)|*p==at)) {return Err(Error::invalid("building footprint overlaps an obstruction"));}
            footprint.push((at,self.stream.tile(&self.atlas,at).elevation_dm));
        }
        if self.stream.edits.len()+footprint.len()>1_000_000 {return Err(Error::invalid("terrain edit budget exhausted"));}
        if kind==BuildKind::Farm {
            let i=self.atlas.index(at).expect("validated build position");
            if self.atlas.cells[i].plants.len()>=16 {return Err(Error::invalid("farm patch budget exhausted"));}
        }
        let mut bag=self.player.inventory.clone();for &(item,n) in &ingredients {bag.remove(item,n)?;}
        let id=self.next_id;self.next_id+=1;self.player.inventory=bag;
        for &(p,elevation) in &footprint {
            let mut edit=self.stream.edits.get(&p).cloned().unwrap_or_default();
            match kind {
                BuildKind::Gate=>{edit.elevation_dm=Some(elevation.saturating_add(25));edit.flags|=FLAG_GATE|FLAG_WALL;}
                BuildKind::Wall=>{edit.elevation_dm=Some(elevation.saturating_add(25));edit.flags|=FLAG_WALL;}
                BuildKind::Bridge=>{edit.flags|=FLAG_BRIDGE;}
                BuildKind::Farm=>{edit.flags|=FLAG_FARM;}
                _=>{}
            }
            self.stream.edit(&self.atlas,p,edit)?;
        }
        if kind==BuildKind::Farm {
            let i=self.atlas.index(at).expect("validated build position");let species=self.catalog.plants.iter().position(|p|p.key=="wheat").expect("required crop");
            self.atlas.cells[i].plants.push(PlantPatch {species:species as u16,biomass_g:100,capacity_g:100_000,age_days:0,growth_remainder:0,seed_bank:32});
        }
        self.economy.ledger.consumed_g+=self.catalog.mass(&ingredients);
        self.structures.insert(id,Structure{id,kind,at,health:1000,open:false,footprint,inventory:Inventory::default()});
        self.emit("construction",&format!("A {kind:?} was built."),at,None);Ok(format!("Built {kind:?}, structure #{id}."))
    }
    fn claim(&mut self,id:u64)->Result<String> {
        let c=self.quests.find(id).ok_or_else(||Error::invalid("unknown contract"))?.clone();
        if c.status!=ContractStatus::Accepted {return Err(Error::invalid("contract has not been accepted"));}
        self.require_town(c.town)?;
        let target_cell=self.atlas.index(c.target).expect("validated target");
        let completed=match c.goal {
            Goal::Deliver=>self.player.inventory.count(c.item)>=c.quantity,
            Goal::Repair=>self.economy.roads.get(c.target_id as usize).is_some_and(|r|r.condition==1000),
            Goal::Visit=>self.player.visited.contains(&target_cell),
            Goal::Clean=>self.atlas.cells[target_cell].pollutant_g<=1000,
            Goal::Hunt=>self.player.defeated.contains(&c.target_id)||(self.player.visited.contains(&target_cell)&&!self.ecology.herds.iter().any(|h|h.members.contains(&c.target_id))),
            Goal::Relationship=>self.player.reputation>=60,
            Goal::Network=>self.economy.roads.iter().all(|r|r.condition>0)&&self.player.inventory.count(c.item)>=c.quantity,
        };
        if !completed {return Err(Error::invalid("the real-world contract conditions have not been met"));}
        let reward=self.player.coins.checked_add(c.escrow).ok_or_else(||Error::invalid("coin overflow"))?;
        let mut bag=self.player.inventory.clone();let mut stock=self.economy.settlements[c.town].inventory.clone();
        if c.goal==Goal::Deliver||c.goal==Goal::Network {bag.transfer(&mut stock,c.item,c.quantity)?;}
        self.player.inventory=bag;self.economy.settlements[c.town].inventory=stock;self.player.coins=reward;
        self.player.reputation=(self.player.reputation+15).min(1000);
        if let Some(person)=self.society.person_mut(1_000_000+c.town as u64*30) {person.player_trust=(person.player_trust+20).min(1000);}
        let contract=self.quests.find_mut(id).expect("validated contract");contract.escrow=0;contract.status=ContractStatus::Completed;
        self.emit("contract",&format!("Completed: {}.",c.title),self.player.position.tile(),Some(c.town));
        let minute=self.minute();self.quests.update(&mut self.economy,&self.catalog,minute);Ok(format!("Contract complete. Paid {} copper.",c.reward))
    }
    fn fire_arrow(&mut self,target:Pos)->Result<String> {
        if self.projectiles.len()>=128||self.tick<self.player.attack_ready||self.player.stamina<8 {return Err(Error::invalid("bow is not ready"));}
        if !self.player.equipment.as_ref().is_some_and(|e|self.catalog.items[e.item as usize].key=="bow") {return Err(Error::invalid("equip a bow first"));}
        if self.atlas.index(target).is_none() {return Err(Error::invalid("target is outside world"));}
        let dx=target.x*256+128-self.player.position.x;let dy=target.y*256+128-self.player.position.y;
        let length=isqrt((i64::from(dx).pow(2)+i64::from(dy).pow(2)) as u64) as i64;
        if length==0 {return Err(Error::invalid("choose a different target"));}
        let arrow=self.catalog.item_id("arrow")?;self.player.inventory.remove(arrow,1)?;
        self.economy.ledger.consumed_g+=u64::from(self.catalog.items[arrow as usize].mass_g);
        let id=self.next_id;self.next_id+=1;
        self.projectiles.push(Projectile {id,position:self.player.position,vx:(i64::from(dx)*100/length) as i32,vy:(i64::from(dy)*100/length) as i32,damage:35,expires:self.tick+180});
        self.player.stamina-=8;self.player.attack_ready=self.tick+45;self.wear_equipment();Ok("Arrow released.".into())
    }
    pub(crate) fn wear_equipment(&mut self) {
        if let Some(e)=&mut self.player.equipment {e.durability=e.durability.saturating_sub(1);}
        if self.player.equipment.as_ref().is_some_and(|e|e.durability==0) {
            let broken=self.player.equipment.take().expect("broken item");self.economy.ledger.consumed_g+=u64::from(self.catalog.items[broken.item as usize].mass_g);
        }
    }
    /// A bounded fixed-tick batch. Frame rate and wall-clock time never enter the simulation.
    pub fn advance(&mut self,ticks:u64)->Result<()> {
        if ticks>60_000 {return Err(Error::invalid("advance batches are limited to 60000 ticks"));}
        self.tick.checked_add(ticks).ok_or_else(||Error::invalid("simulation clock exhausted"))?;
        for _ in 0..ticks {
            self.tick+=1;self.move_player();
            self.society.motion(&self.atlas,&self.stream,self.player.position,self.tick);
            self.move_animals();self.move_projectiles();
            if self.player.swing_tick==Some(self.tick) {self.player.swing_tick=None;self.resolve_melee();}
            if self.tick%6==0 {hydrology::step(&mut self.stream.active);self.stream.sync_totals(&mut self.atlas);}
            if self.tick%12==0 {self.player.stamina=(self.player.stamina+1).min(100);}
            if self.tick%60==0 {self.environment_damage();}
            if self.tick%TICKS_PER_MINUTE==0 {self.minute_step()?;}
            self.stream.ensure(&mut self.atlas,self.player.position.tile())?;
            if let Some(i)=self.atlas.index(self.player.position.tile()) {self.player.visited.insert(i);self.quests.discovered.insert(i);}
            if self.tick%60==0 {self.ecology.promote(&self.atlas,&self.catalog,&self.stream.active_ids(&self.atlas));}
        }
        self.stream.sync_totals(&mut self.atlas);Ok(())
    }
    fn player_walkable(&self,at:Pos)->bool {
        if walkable(&self.atlas,&self.stream,at) {return true;}
        self.atlas.index(at).is_some()&&self.stream.tile(&self.atlas,at).flags&FLAG_WALL==0&&self.catalog.item_id("boat").ok().is_some_and(|id|self.player.inventory.count(id)>0)
    }
    fn move_player(&mut self) {
        if self.player.hp==0||self.player.sleeping {return;}
        let (mut dx,mut dy)=(i32::from(self.player.dx),i32::from(self.player.dy));
        if self.tick<self.player.dodge_until {dx=self.player.facing.x;dy=self.player.facing.y;}
        let base=if self.tick<self.player.dodge_until {48}else{18};
        let weather=self.weather.at(&self.atlas,self.player.position.tile()).kind;
        let mut speed=base*i32::from(weather.travel_permille())/1000;
        if dx!=0&&dy!=0 {speed=speed*181/256;}
        let next_x=Position{x:self.player.position.x+dx*speed,y:self.player.position.y};
        if self.player_walkable(next_x.tile()) {self.player.position.x=next_x.x;}
        let next_y=Position{x:self.player.position.x,y:self.player.position.y+dy*speed};
        if self.player_walkable(next_y.tile()) {self.player.position.y=next_y.y;}
    }
    fn minute_step(&mut self)->Result<()> {
        let minute=self.minute();self.stream.sync_totals(&mut self.atlas);
        self.weather.step(&mut self.atlas,minute,&mut self.water);
        self.ecology.minute(&mut self.atlas,&self.catalog,&self.weather,minute,&mut self.water);
        // Market water collection moves ground water into item inventories; no hidden source.
        let before=self.atlas.total_water();
        self.economy.minute(&mut self.atlas,&self.catalog,&mut self.ecology,minute,self.council.forest_protection);
        let after=self.atlas.total_water();if before>=after {self.water.harvested_l+=before-after;}
        self.society.minute(&self.atlas,&self.stream,&mut self.economy,&self.catalog,&self.weather,minute,self.player.position,self.player.wanted);
        let gates=self.structures.values().filter(|s|s.kind==BuildKind::Gate&&!s.open).filter_map(|s|self.atlas.index(s.at)).collect();
        let active=self.stream.active_ids(&self.atlas);
        streaming::regional_water(&mut self.atlas,&active,&gates,&mut self.water);
        for s in self.structures.values_mut() {
            if let Some(i)=self.atlas.index(s.at) {
                if self.atlas.cells[i].fire>500 {s.health=s.health.saturating_sub(2);}
                if s.kind==BuildKind::Well&&s.health>0 {
                    let n=self.atlas.cells[i].soil_l.min(2);self.atlas.cells[i].soil_l-=n;self.atlas.cells[i].surface_l+=n;
                }
            }
        }
        // A ruined structure ceases to collide or hold a gate shut. Stored items survive as loot.
        let ruined:Vec<_>=self.structures.iter().filter(|(_,s)|s.health==0).map(|(&id,_)|id).collect();
        for id in ruined {
            if let Some(s)=self.structures.remove(&id) {
                for &(at,base) in &s.footprint {
                    let mut edit=self.stream.edits.get(&at).cloned().unwrap_or_default();
                    match s.kind {
                        BuildKind::Gate=>{edit.flags&=!(FLAG_GATE|FLAG_WALL);edit.elevation_dm=Some(base);}
                        BuildKind::Wall=>{edit.flags&=!FLAG_WALL;edit.elevation_dm=Some(base);}
                        BuildKind::Bridge=>edit.flags&=!FLAG_BRIDGE,
                        _=>{}
                    }
                    let _=self.stream.edit(&self.atlas,at,edit);
                }
                if !s.inventory.stacks.is_empty() {self.loot.insert(id,GroundLoot{id,at:s.at,inventory:s.inventory,owner:0});}
            }
        }
        if minute%1440==0 {
            let broken:BTreeSet<_>=self.economy.roads.iter().filter(|r|r.condition==0).filter_map(|r|r.bridge_cell).collect();
            let edits:Vec<_>=self.stream.edits.iter().filter(|(p,e)|e.flags&FLAG_ROAD!=0&&e.flags&FLAG_BRIDGE!=0&&self.atlas.index(**p).is_some_and(|i|broken.contains(&i))).map(|(&p,e)|(p,e.clone())).collect();
            for (at,mut edit) in edits {edit.flags&=!FLAG_BRIDGE;let _=self.stream.edit(&self.atlas,at,edit);}
        }
        self.complete_crafting();
        self.quests.update(&mut self.economy,&self.catalog,minute);
        if self.player.hp>0 {
            self.player.hunger=(self.player.hunger+1).min(1000);
            if self.player.sleeping&&self.player.hunger<800 {self.player.hp=(self.player.hp+1).min(100);self.player.stamina=100;}
            if self.player.hunger>=1000&&minute%30==0 {self.hurt_player(2);}
            if minute%60==0 {self.player.wanted=self.player.wanted.saturating_sub(1);}
        }
        if minute%1440==0 {
            self.economy.ledger.spoiled_g+=economy::spoil(&mut self.player.inventory,&self.catalog,self.settings.seed,minute/1440,0);
            for s in self.structures.values_mut() {self.economy.ledger.spoiled_g+=economy::spoil(&mut s.inventory,&self.catalog,self.settings.seed,minute/1440,s.id);}
            for l in self.loot.values_mut() {self.economy.ledger.spoiled_g+=economy::spoil(&mut l.inventory,&self.catalog,self.settings.seed,minute/1440,l.id);}
        }
        self.stream.reconcile(&self.atlas);
        if minute%1440==0 {
            let life=self.society.demography(&self.atlas,&mut self.economy,&self.catalog,minute/1440)?;
            for event in life {self.emit(event.kind,&event.text,event.at,Some(event.town));}
            self.civic_day(minute/1440)?;
        }
        Ok(())
    }
    fn complete_crafting(&mut self) {
        let minute=self.minute();let mut finished=Vec::new();
        for (i,job) in self.player.crafting.iter().enumerate() {
            if job.due_minute>minute {continue;}
            let recipe=&self.catalog.recipes[job.recipe as usize];let mut bag=self.player.inventory.clone();
            let valid=recipe.outputs.iter().all(|&(item,n)|n.checked_mul(job.batches).is_some_and(|count|bag.add(item,count).is_ok()));
            if !valid||self.catalog.inventory_mass(&bag)+self.equipment_mass()>self.carry_limit() {continue;}
            self.player.inventory=bag;
            let input=self.catalog.mass(&recipe.inputs)*u64::from(job.batches);let output=self.catalog.mass(&recipe.outputs)*u64::from(job.batches);
            self.economy.ledger.produced_g+=output;self.economy.ledger.process_waste_g+=input-output;finished.push(i);
        }
        for i in finished.into_iter().rev() {self.player.crafting.remove(i);}
    }
    fn move_animals(&mut self) {
        let ids:Vec<_>=self.ecology.active.keys().copied().collect();let mut attacks=0u16;
        for id in ids {
            let Some(mut animal)=self.ecology.active.get(&id).cloned() else {continue;};
            let herd=&self.ecology.herds[animal.herd];let definition=&self.catalog.animals[herd.species as usize];
            let aggressive=definition.diet==Diet::Carnivore||(definition.diet==Diet::Omnivore&&definition.fear<50);
            let distance=animal.position.tile().distance2(self.player.position.tile());
            let mut dx=0i32;let mut dy=0i32;let mut speed=5;
            if aggressive&&distance<20*20&&self.player.hp>0 {
                dx=(self.player.position.x-animal.position.x).signum();dy=(self.player.position.y-animal.position.y).signum();speed=20;
                if distance<=2&&self.tick>=animal.attack_ready {attacks=attacks.saturating_add(12);animal.attack_ready=self.tick+90;}
            } else if distance<8*8&&definition.fear>50 {
                dx=(animal.position.x-self.player.position.x).signum();dy=(animal.position.y-self.player.position.y).signum();speed=22;animal.frightened_until=self.tick+120;
            } else {
                if self.tick%90==id%90 {animal.direction=roll(self.settings.seed,601,self.tick/90,id,0,5) as u8;}
                match animal.direction {1=>dx=1,2=>dx= -1,3=>dy=1,4=>dy= -1,_=>{}}
            }
            if dx!=0&&dy!=0 {speed=speed*181/256;}
            let next=Position{x:animal.position.x+dx*speed,y:animal.position.y+dy*speed};
            let permitted=if definition.diet==Diet::Aquatic {self.atlas.index(next.tile()).is_some_and(|i|self.atlas.cells[i].surface_l>0)}else{walkable(&self.atlas,&self.stream,next.tile())};
            if permitted&&next.tile().distance2(self.atlas.centre(herd.cell))<100*100 {animal.position=next;}
            self.ecology.active.insert(id,animal);
        }
        for p in &mut self.society.people {
            if p.intent==Intent::Guard&&p.hp>0&&p.position.near(self.player.position,2)&&self.tick>=p.attack_ready {
                attacks=attacks.saturating_add(8);p.attack_ready=self.tick+90;
            }
        }
        if attacks>0 {self.hurt_player(attacks);}
    }
    fn move_projectiles(&mut self) {
        let mut keep=Vec::new();let mut animal_hits=Vec::new();let mut npc_hits=Vec::new();
        for mut projectile in std::mem::take(&mut self.projectiles) {
            if self.tick>=projectile.expires {continue;}
            projectile.position.x+=projectile.vx;projectile.position.y+=projectile.vy;
            let at=projectile.position.tile();
            if self.atlas.index(at).is_none()||self.stream.tile(&self.atlas,at).flags&FLAG_WALL!=0 {continue;}
            if let Some((&id,_))=self.ecology.active.iter().find(|(_,a)|a.position.near(projectile.position,1)) {animal_hits.push((id,projectile.damage));continue;}
            if let Some(p)=self.society.people.iter().find(|p|p.hp>0&&p.position.near(projectile.position,1)) {npc_hits.push((p.id,projectile.damage));continue;}
            keep.push(projectile);
        }
        self.projectiles=keep;
        for (id,damage) in animal_hits {self.hurt_animal(id,damage);}
        for (id,damage) in npc_hits {self.hurt_npc(id,damage);}
    }
    fn resolve_melee(&mut self) {
        if self.player.hp==0 {return;}
        let pos=self.player.position.tile();let facing=self.player.facing;
        let in_arc=|other:Pos|{let dx=other.x-pos.x;let dy=other.y-pos.y;pos.distance2(other)<=9&&dx*facing.x+dy*facing.y>=0};
        let damage=self.player.equipment.as_ref().map_or(8,|e|match self.catalog.items[e.item as usize].key.as_str(){"sword"=>35,"axe"=>28,"spear"=>24,"knife"=>18,_=>10});
        let animal=self.ecology.active.iter().filter(|(_,a)|in_arc(a.position.tile())).min_by_key(|&(id,a)|(a.position.tile().distance2(pos),*id)).map(|(&id,_)|id);
        if let Some(id)=animal {self.hurt_animal(id,damage);}else{
            let npc=self.society.people.iter().filter(|p|p.hp>0&&in_arc(p.position.tile())).min_by_key(|p|(p.position.tile().distance2(pos),p.id)).map(|p|p.id);
            if let Some(id)=npc {self.hurt_npc(id,damage);}
        }
        self.wear_equipment();
    }
    fn hurt_animal(&mut self,id:EntityId,damage:u16) {
        let Some(animal)=self.ecology.active.get_mut(&id) else {return;};
        animal.hp=animal.hp.saturating_sub(damage);animal.frightened_until=self.tick+180;
        if animal.hp!=0 {return;}
        let herd=animal.herd;let at=animal.position.tile();
        let species=self.ecology.herds[herd].species as usize;let def=self.catalog.animals[species].clone();
        let mut inventory=Inventory::default();let mut allocated=0u64;
        for (key,share) in [("raw_meat",60u64),("bone",10),("fur",5)] {
            let item=match self.catalog.item_id(key){Ok(id)=>id,Err(_)=>continue};let mass=u64::from(self.catalog.items[item as usize].mass_g);
            let quantity=(u64::from(def.mass_g)*share/100/mass) as u32;
            let _=inventory.add(item,quantity);allocated+=u64::from(quantity)*mass;
        }
        if let Some(i)=self.atlas.index(at) {self.atlas.cells[i].dead_organic_g+=u64::from(def.mass_g)-allocated;}
        self.ecology.remove_member(herd,id);self.player.defeated.insert(id);self.economy.ledger.harvested_g+=allocated;
        let loot_id=self.next_id;self.next_id+=1;
        self.loot.insert(loot_id,GroundLoot{id:loot_id,at,inventory,owner:0});
        self.emit("hunt",&format!("A {} was killed.",def.name),at,None);
    }
    fn hurt_npc(&mut self,id:EntityId,damage:u16) {
        let Some(npc)=self.society.person_mut(id) else {return;};
        npc.hp=npc.hp.saturating_sub(damage);npc.player_trust=(npc.player_trust-50).max(-1000);
        let at=npc.position.tile();let town=npc.settlement;let name=npc.name.clone();let dead=npc.hp==0;
        self.player.wanted=(self.player.wanted+100).min(1000);self.player.reputation=(self.player.reputation-30).max(-1000);
        self.emit("assault",&format!("{} was {}.",name,if dead{"killed"}else{"attacked"}),at,Some(town));
    }
    fn hurt_player(&mut self,mut damage:u16) {
        if self.player.hp==0||self.tick<self.player.invulnerable_until {return;}
        if self.player.equipment.as_ref().is_some_and(|e|self.catalog.items[e.item as usize].key=="shield") {damage=(damage*2/3).max(1);self.wear_equipment();}
        self.player.hp=self.player.hp.saturating_sub(damage);self.player.invulnerable_until=self.tick+30;self.player.sleeping=false;
        if self.player.hp==0 {
            let id=self.next_id;self.next_id+=1;let at=self.player.position.tile();let inventory=std::mem::take(&mut self.player.inventory);
            self.loot.insert(id,GroundLoot{id,at,inventory,owner:0});self.player.deaths+=1;self.player.dx=0;self.player.dy=0;
            self.emit("defeat","You fell. Your backpack remains where you collapsed.",at,None);
        }
    }
    fn environment_damage(&mut self) {
        let Some(i)=self.atlas.index(self.player.position.tile()) else {return;};
        if self.atlas.cells[i].fire>0 {self.hurt_player(3);}
        let weather=self.weather.at(&self.atlas,self.player.position.tile());
        if (weather.temperature< -250||weather.temperature>430)&&!self.catalog.item_id("clothes").ok().is_some_and(|id|self.player.inventory.count(id)>0) {self.hurt_player(1);}
    }
    pub fn validate(&self)->Result<()> {
        self.catalog.validate()?;self.atlas.validate(&self.catalog)?;self.weather.validate(&self.atlas)?;
        self.stream.validate(&self.atlas)?;self.ecology.validate(&self.atlas,&self.catalog)?;
        self.economy.validate(&self.atlas,&self.catalog)?;self.society.validate(&self.atlas,&self.economy,&self.catalog)?;
        self.quests.validate(&self.atlas,&self.economy,&self.catalog)?;self.council.validate(self)?;
        if self.player.surveys.iter().any(|&i|i>=self.atlas.cells.len())||self.society.last_demography_day>self.minute()/1440||self.society.people.iter().any(|p|p.last_contact_day.is_some_and(|day|day>self.minute()/1440)) {return Err(Error::invalid("invalid survey or demographic clock"));}
        if self.settings.seed!=self.atlas.seed||self.settings.size_m!=self.atlas.size_m||self.settings.active_radius!=self.stream.radius||self.tick>u64::MAX-1_000_000 {return Err(Error::invalid("inconsistent world settings or time"));}
        if self.player.hp>100||self.player.stamina>100||self.player.hunger>1000||self.player.wanted>1000||self.atlas.index(self.player.position.tile()).is_none()||!(-1..=1).contains(&self.player.dx)||!(-1..=1).contains(&self.player.dy) {return Err(Error::invalid("invalid player state"));}
        self.player.inventory.validate(&self.catalog)?;
        if self.player.crafting.len()>4||self.structures.len()>10000||self.loot.len()>100_000||self.projectiles.len()>128||self.events.len()>256||self.actions.len()>MAX_ACTIONS {return Err(Error::invalid("entity budget exceeded"));}
        if self.player.spare_equipment.len()>32 {return Err(Error::invalid("equipment rack exceeds budget"));}
        for e in self.player.equipment.iter().chain(&self.player.spare_equipment) {
            if e.item as usize>=self.catalog.items.len()||e.durability==0||e.durability>self.catalog.items[e.item as usize].durability {return Err(Error::invalid("invalid equipment"));}
        }
        for job in &self.player.crafting {economy::validate_job(job,&self.catalog)?;}
        for (&id,s) in &self.structures {
            if id!=s.id||s.health>1000||s.footprint.len()>16||self.atlas.index(s.at).is_none()||s.footprint.iter().any(|(p,_)|self.atlas.index(*p).is_none()) {return Err(Error::invalid("invalid structure"));}s.inventory.validate(&self.catalog)?;
        }
        for (&id,l) in &self.loot {if id!=l.id||self.atlas.index(l.at).is_none() {return Err(Error::invalid("invalid ground loot"));}l.inventory.validate(&self.catalog)?;}
        for p in &self.projectiles {if p.vx.unsigned_abs()>1000||p.vy.unsigned_abs()>1000||self.atlas.index(p.position.tile()).is_none() {return Err(Error::invalid("invalid projectile"));}}
        for pair in self.actions.windows(2) {if pair[0].tick>pair[1].tick||pair[0].sequence>=pair[1].sequence {return Err(Error::invalid("action log is out of order"));}}
        if self.actions.last().is_some_and(|a|a.tick>self.tick||a.sequence>=self.next_sequence) {return Err(Error::invalid("invalid action log tail"));}
        if self.water.residual(self.atlas.total_water())!=0 {return Err(Error::invalid("water ledger does not balance"));}
        if self.coin_total()!=self.initial_coins {return Err(Error::invalid("currency ledger does not balance"));}
        Ok(())
    }
}
fn isqrt(n:u64)->u64 {
    if n<2 {return n;}let mut x=n;let mut y=x/2+1;
    while y<x {x=y;y=(x+n/x)/2;}x
}
