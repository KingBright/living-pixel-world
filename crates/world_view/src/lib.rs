//! Software pixel renderer. Reads the authoritative world; never advances or changes it.
#![forbid(unsafe_code)]
mod work_ui;
mod atelier_ui;
mod local_life_ui;
pub mod actors;
pub mod experience_ui;
mod text;
pub use text::{RasterGlyph,TextRasterizer};
use std::{fs::File, io::Write, path::Path};
use sim_core::splitmix64;
use world_runtime::{Action, BuildKind, Game, Pos, Position, Result};
use world_runtime::{quests::ContractStatus, terrain::*, types::Habitat, weather::WeatherKind};

pub const WIDTH: usize = 960;
pub const HEIGHT: usize = 540;
pub const TILE: i32 = 32;
const INK: u32 = 0x192735;
const PAPER: u32 = 0xebe3cb;
const ACCENT: u32 = 0x95c9b1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel { None, Inventory, Gather, Crafting, Market, Journal, Storage, Map, Help, Dialogue, Council, Gardening, Use, Work, Context, Guide, Time, Atelier, Orders }
#[derive(Debug, Clone)]
pub struct UiState {
    pub order_focus:Option<u64>,
    pub cancel_order_confirm:Option<u64>,
    pub workshop: Option<u64>,
    pub workshop_page: u8,
    pub route_notice: Option<u64>,
    pub reset_visuals: bool,
    pub focus: Option<world_runtime::targets::TargetRef>,
    pub waypoint: Option<world_runtime::targets::TargetRef>,
    pub work_focus: Option<u64>,
    pub market: Option<u64>,
    pub guide_visible: bool,
    pub clock: world_runtime::session::SessionClock,
    pub panel: Panel,
    pub selection: usize,
    pub inspect: Option<Pos>,
    pub message: String,
    pub build: Option<BuildKind>,
    pub paused: bool,
    pub speed: u32,
    pub selling: bool,
    pub chest: Option<u64>,
    pub speaker: Option<u64>,
    pub chinese: bool,
}
impl Default for UiState {
    fn default() -> Self {
        Self { order_focus:None,cancel_order_confirm:None,workshop:None,workshop_page:0,route_notice:None,reset_visuals:false, focus: None, waypoint: None, work_focus: None, market: None, guide_visible: true,
            clock: Default::default(), panel: Panel::None, selection: 0, inspect: None,
            message: "WASD move | Q select | E actions | F1 guide | F3 orders | Y time. Menus pause by default.".into(),
            build: None, paused: false, speed: 1, selling: false, chest: None, speaker: None, chinese:false }
    }
}
impl UiState {
    pub fn sync_time(&mut self) {
        self.paused=self.clock.pause_reason(self.panel!=Panel::None).is_some();
        self.speed=if self.clock.wait.is_some(){16}else{self.clock.speed};
    }
    pub fn reset_for_loaded_world(&mut self) {
        self.reset_visuals=true;self.order_focus=None;self.cancel_order_confirm=None;
        self.workshop=None;self.workshop_page=0;self.route_notice=None;
        self.focus=None;self.waypoint=None;self.work_focus=None;self.market=None;self.speaker=None;self.chest=None;
        self.inspect=None;self.build=None;self.panel=Panel::None;self.selection=0;
        self.clock.reset_after_load();self.sync_time();
    }
}
#[derive(Debug, Clone)]
pub struct MenuEntry { pub label: String, pub detail: String, pub action: Option<Action> }
pub fn menu_entries(game:&Game,ui:&UiState)->Vec<MenuEntry> {
    let mut entries=raw_menu_entries(game,ui);
    for e in &mut entries {
        if let Some(p)=e.action.and_then(|a|game.interaction_preview(a)) {
            e.detail=p.detail(game,ui.chinese);
            if !p.allowed() {e.label=format!("{} {}",if ui.chinese {"不可执行"}else{"BLOCKED"},e.label);e.action=None;}
        }
    }
    entries
}
fn raw_menu_entries(game: &Game, ui: &UiState) -> Vec<MenuEntry> {
    match ui.panel {
        Panel::Orders => local_life_ui::entries(game,ui),
        Panel::Atelier => atelier_ui::entries(game,ui),
        Panel::Context | Panel::Guide | Panel::Time => experience_ui::entries(game,ui),
        Panel::Work => work_ui::entries(game,ui),
        Panel::Inventory => {
            let mut entries:Vec<_>=game.player.inventory.stacks.iter().map(|(&id,&n)| {
                let d=&game.catalog.items[id as usize];
                let action=if d.nutrition>0||d.key=="medicine" {Some(Action::Eat{item:id})}else if d.durability>0 {Some(Action::Equip{item:id})}else{None};
                MenuEntry{label:format!("{} x{}",d.name,n),detail:format!("{} g each. Nutrition {}. Enter: eat or equip.",d.mass_g,d.nutrition),action}
            }).collect();
            for e in game.player.equipment.iter().chain(&game.player.spare_equipment) {
                entries.push(MenuEntry{label:format!("{} [wear {}/{}]",game.catalog.items[e.item as usize].name,e.durability,game.catalog.items[e.item as usize].durability),detail:"Owned equipment instance. Enter: equip without resetting wear.".into(),action:Some(Action::Equip{item:e.item})});
            }
            entries
        }
        Panel::Gather => {
            let at=ui.inspect.unwrap_or(game.player.position.tile());
            let Some(cell)=game.atlas.index(at) else {return Vec::new();};
            let mut items:std::collections::BTreeSet<u16>=game.atlas.cells[cell].plants.iter().map(|p|game.catalog.plants[p.species as usize].harvest).collect();
            if game.atlas.cells[cell].surface_l>0 {if let Ok(id)=game.catalog.item_id("water") {items.insert(id);}}
            for deposit in &game.atlas.cells[cell].geology.deposits {if deposit.remaining_g>0 {
                if let Ok(id)=game.catalog.item_id(deposit.mineral.item_key()) {items.insert(id);}
            }}
            for key in ["milk","egg","wool","honey","fish"] {if let Ok(id)=game.catalog.item_id(key) {
                if game.ecology.product_available(&game.atlas,&game.catalog,at,id,1,game.minute()/1440,true).is_some(){items.insert(id);}
            }}
            items.into_iter().map(|item|MenuEntry{label:game.catalog.items[item as usize].name.clone(),detail:format!("Target {},{}. Enter: gather one. Mining needs a pickaxe; fishing needs a net.",at.x,at.y),action:Some(Action::Gather{at,item:Some(item),quantity:1})}).collect()
        }
        Panel::Use => {
            let at=ui.inspect.unwrap_or(game.player.position.tile());
            let mut entries:Vec<_>=game.player.inventory.stacks.iter().filter(|(id,_)|["medicine","cloth","water","compost","torch","oil"].contains(&game.catalog.items[**id as usize].key.as_str())).map(|(&id,&n)|MenuEntry{
                label:format!("Use {} x{n}",game.catalog.items[id as usize].name),detail:format!("Target {},{}. Watering, healing, compost or light consumes real inventory.",at.x,at.y),action:Some(Action::UseItem{item:id,at})}).collect();
            entries.push(MenuEntry{label:"Repair equipped item".into(),detail:"Consumes iron, plank or fibre. Most repairs need a workstation.".into(),action:Some(Action::RepairEquipment)});
            entries
        }
        Panel::Gardening => {
            let at=ui.inspect.unwrap_or(game.player.position.tile());
            let Some(cell)=game.atlas.index(at) else {return Vec::new();};
            game.catalog.plants.iter().enumerate().filter(|(_,p)|p.habitats.contains(&game.atlas.cells[cell].habitat)).map(|(i,p)|MenuEntry{
                label:format!("Sow {}",p.name),detail:format!("At {},{}. Requires a farm tile and one seed. Temperature range {}..{} deci-C. Growth draws from soil water.",at.x,at.y,p.min_temp,p.max_temp),action:Some(Action::Plant{species:i as u16,at})}).collect()
        }
        Panel::Dialogue => {
            use world_runtime::civic::Topic;
            let Some(npc)=ui.speaker.and_then(|id|game.society.person(id)) else {return Vec::new();};
            let mut entries:Vec<_>=[Topic::Greeting,Topic::News,Topic::Work,Topic::Family,Topic::Politics,Topic::Promises].into_iter().map(|topic|MenuEntry{
                label:format!("{}: {topic:?}",npc.name),detail:"Replies use the person's state and memories. Trust can improve only once per person per day.".into(),action:Some(Action::Talk{npc:npc.id,topic})}).collect();
            for (&item,&n) in &game.player.inventory.stacks {
                entries.push(MenuEntry{label:format!("Give one {} (own {n})",game.catalog.items[item as usize].name),detail:"The recipient owns the item afterward. Repeated small gifts cannot farm same-day trust.".into(),action:Some(Action::Give{npc:npc.id,item,quantity:1})});
            }
            entries
        }
        Panel::Council => {
            use world_runtime::civic::{Policy,FACTIONS,PLAYER_CANDIDATE};
            let c=&game.council;let p=&game.economy.polity;let mut entries=Vec::new();
            entries.push(MenuEntry{label:format!("Leader {} | election day {} | term {}",p.leader,p.election_day+1,c.term),detail:format!("Tax {}/1000. Citizen {:?}. Faction {:?}. Votes {:?}.",p.tax_permille,c.citizenship,c.player_faction,c.last_results),action:None});
            if let Some(town)=game.economy.nearest(game.player.position.tile(),32) {
                if c.citizenship.is_none() {entries.push(MenuEntry{label:"Register citizenship: 10 copper".into(),detail:"Transfers the registration fee to this settlement's treasury.".into(),action:Some(Action::Register{town:town as u16})});}
                entries.push(MenuEntry{label:"Donate 50 copper".into(),detail:"Actual treasury transfer; lifetime donation reputation is capped.".into(),action:Some(Action::Donate{town:town as u16,coins:50})});
            }
            for (i,name) in FACTIONS.iter().enumerate() {entries.push(MenuEntry{label:format!("Join {name}"),detail:"Citizenship required. Faction affinity influences voting preferences.".into(),action:Some(Action::JoinFaction{faction:i as u8})});}
            entries.push(MenuEntry{label:"Stand for election".into(),detail:"At Rivermeet: citizenship, reputation 20 and no warrant required.".into(),action:Some(Action::StandForElection)});
            for id in c.candidates(&game.society,&game.player,game.minute()/1440) {
                let name=if id==PLAYER_CANDIDATE{"You".into()}else{game.society.person(id).map(|p|p.name.clone()).unwrap_or_default()};
                entries.push(MenuEntry{label:format!("Vote: {name}"),detail:"One ballot per term, at your citizenship settlement. Adults also cast real simulated votes.".into(),action:Some(Action::Vote{candidate:id})});
            }
            if p.leader==PLAYER_CANDIDATE {
                for (policy,value) in [(Policy::PublicRelief,c.public_relief),(Policy::ForestProtection,c.forest_protection)] {entries.push(MenuEntry{label:format!("{policy:?}: {}",if value{"repeal"}else{"enact"}),detail:"Must be at Rivermeet. Relief consumes stored food; forest protection restricts logging.".into(),action:Some(Action::SetPolicy{policy,enabled:!value})});}
                for tax in [0,10,25,50,100,200] {entries.push(MenuEntry{label:format!("Set levy to {tax}/1000"),detail:"Applied to real NPC purse balances at the next daily collection.".into(),action:Some(Action::SetTax{permille:tax})});}
            }
            entries
        }
        Panel::Crafting => game.catalog.recipes.iter().enumerate().map(|(i, d)| {
            let ingredients = d.inputs.iter().map(|&(id, n)| format!("{} {}/{}",game.catalog.items[id as usize].key,game.player.inventory.count(id),n)).collect::<Vec<_>>().join(", ");
            MenuEntry { label: d.name.clone(), detail: format!("{} | {} min | {}",d.station,d.minutes,ingredients), action: Some(Action::Craft { recipe: i as u16, batches: 1 }) }
        }).collect(),
        Panel::Market => {
            let town = match ui.market {
                Some(id) => game.economy.settlements.iter().position(|s|s.id==id),
                None => game.economy.nearest(game.player.position.tile(),32),
            };
            let Some(town) = town else { return Vec::new(); };
            let market = &game.economy.settlements[town];
            market.prices.iter().map(|(&id, &price)| {
                let d = &game.catalog.items[id as usize];
                MenuEntry { label: format!("{}  stock {}  price {}",d.name,market.inventory.count(id),if ui.selling {(u64::from(price)*4/5).max(1)} else {u64::from(price)}),
                    detail: format!("{} | bag {} | Enter: {} ONE unit",market.name,game.player.inventory.count(id),if ui.selling {"sell"}else{"buy"}),
                    action: Some(if ui.selling {Action::Sell {town:town as u16,item:id,quantity:1}} else {Action::Buy {town:town as u16,item:id,quantity:1}}) }
            }).collect()
        }
        Panel::Storage => {
            let Some(chest)=ui.chest.and_then(|id|game.structures.get(&id)) else {return Vec::new();};
            let bag=if ui.selling {&game.player.inventory}else{&chest.inventory};
            bag.stacks.iter().map(|(&item,&n)| MenuEntry {
                label:format!("{} x{}",game.catalog.items[item as usize].name,n),
                detail:format!("Enter: {} one unit. Tab: change direction.",if ui.selling {"deposit"}else{"withdraw"}),
                action:Some(if ui.selling {Action::Deposit{chest:chest.id,item,quantity:1}}else{Action::Withdraw{chest:chest.id,item,quantity:1}}),
            }).collect()
        }
        Panel::Journal => {
            let mut entries:Vec<_>=game.objectives.entries.iter().map(|o|MenuEntry {
                label:format!("{} {}/{} {}",if o.completed_tick.is_some(){if ui.chinese{"已完成"}else{"DONE"}}else{if ui.chinese{"目标"}else{"GOAL"}},o.progress,o.condition.target(),o.title),
                detail:world_runtime::interaction_protocol::goal_hint(game,o,ui.chinese),action:None,
            }).collect();
            entries.extend(game.quests.contracts.iter().map(|q| MenuEntry {
            label: format!("{:?} | {}",q.status,q.title),
            detail: game.contract_progress_text(q.id,ui.chinese).unwrap_or_default(),
            action: match q.status {ContractStatus::Available=>Some(Action::Accept {contract:q.id}),ContractStatus::Accepted=>Some(Action::Claim {contract:q.id}),ContractStatus::Cancelled if q.authored=>Some(Action::Accept{contract:q.id}),_=>None},
        }));
            for c in game.economy.caravans.iter().rev().take(8) {
                entries.push(MenuEntry{label:format!("IN TRANSIT #{} {} x{}",c.id,game.catalog.items[c.item as usize].name,c.quantity),
                    detail:format!("{} -> {} | {} game minutes | waiting {} | payment escrow {}. Not counted as delivery yet.",game.economy.settlements[c.from].name,game.economy.settlements[c.to].name,c.remaining_minutes,c.waiting,c.escrow),action:None});
            }
            for c in game.economy.deliveries.iter().rev().take(8) {
                entries.push(MenuEntry{label:format!("ARRIVED #{} {} x{}",c.caravan,game.catalog.items[c.item as usize].name,c.quantity),
                    detail:format!("Arrival sequence {} | {} -> {} | paid {} | minute {}. Receipt is settled inventory, not a dispatch promise.",c.sequence,game.economy.settlements[c.from].name,game.economy.settlements[c.to].name,c.payment,c.minute),action:None});
            }
            entries
        },
        _ => Vec::new(),
    }
}

pub struct Frame { pub pixels: Vec<u32>,
    actor_animator: actors::ActorAnimator,
    text_source:Option<Box<dyn TextRasterizer>>,
    text_cache:std::collections::BTreeMap<char,Option<RasterGlyph>>,
}
impl Default for Frame { fn default() -> Self { Self::new() } }
impl Frame {
    pub fn new() -> Self { Self {pixels: vec![0;WIDTH*HEIGHT],actor_animator:Default::default(),text_source:None,text_cache:Default::default()} }
    pub fn clear_presentation(&mut self) { self.actor_animator.clear(); }
    pub fn pixel(&mut self,x:i32,y:i32,c:u32) {
        if x>=0 && y>=0 && x<WIDTH as i32 && y<HEIGHT as i32 {self.pixels[y as usize*WIDTH+x as usize]=c;}
    }
    pub fn rect(&mut self,x:i32,y:i32,w:i32,h:i32,c:u32) {
        let x0=x.clamp(0,WIDTH as i32);let x1=x.saturating_add(w).clamp(0,WIDTH as i32);
        let y0=y.clamp(0,HEIGHT as i32);let y1=y.saturating_add(h).clamp(0,HEIGHT as i32);
        for row in y0..y1 {if x1>x0 {self.pixels[row as usize*WIDTH+x0 as usize..row as usize*WIDTH+x1 as usize].fill(c);}}
    }
    pub fn outline(&mut self,x:i32,y:i32,w:i32,h:i32,c:u32) {
        self.rect(x,y,w,1,c);self.rect(x,y+h-1,w,1,c);self.rect(x,y,1,h,c);self.rect(x+w-1,y,1,h,c);
    }
    pub fn line(&mut self,mut x:i32,mut y:i32,x1:i32,y1:i32,c:u32) {
        let dx=(x1-x).abs();let sx=(x1-x).signum();let dy=-(y1-y).abs();let sy=(y1-y).signum();let mut err=dx+dy;
        for _ in 0..4096 {
            self.pixel(x,y,c);if x==x1&&y==y1 {break;}
            let e=2*err;if e>=dy {err+=dy;x+=sx;}if e<=dx {err+=dx;y+=sy;}
        }
    }
    pub fn ellipse(&mut self,cx:i32,cy:i32,rx:i32,ry:i32,c:u32) {
        if rx<=0||ry<=0{return;}
        for y in -ry..=ry {for x in -rx..=rx {if x*x*ry*ry+y*y*rx*rx<=rx*rx*ry*ry {self.pixel(cx+x,cy+y,c);}}}
    }
    pub fn write_bmp(&self,path:impl AsRef<Path>)->Result<()> {
        let row=(WIDTH*3+3)&!3;let length=54+row*HEIGHT;
        let mut header=[0u8;54];header[0..2].copy_from_slice(b"BM");header[2..6].copy_from_slice(&(length as u32).to_le_bytes());header[10..14].copy_from_slice(&54u32.to_le_bytes());header[14..18].copy_from_slice(&40u32.to_le_bytes());
        header[18..22].copy_from_slice(&(WIDTH as i32).to_le_bytes());header[22..26].copy_from_slice(&(HEIGHT as i32).to_le_bytes());header[26..28].copy_from_slice(&1u16.to_le_bytes());header[28..30].copy_from_slice(&24u16.to_le_bytes());
        let mut file=File::create(path)?;file.write_all(&header)?;let mut bytes=vec![0u8;row];
        for y in (0..HEIGHT).rev() {for x in 0..WIDTH {let p=self.pixels[y*WIDTH+x];bytes[x*3]=p as u8;bytes[x*3+1]=(p>>8) as u8;bytes[x*3+2]=(p>>16) as u8;}file.write_all(&bytes)?;}
        file.sync_all()?;Ok(())
    }
}

fn shade(c:u32,factor:u32)->u32 {
    let r=((c>>16)&255)*factor/1000;let g=((c>>8)&255)*factor/1000;let b=(c&255)*factor/1000;
    (r.min(255)<<16)|(g.min(255)<<8)|b.min(255)
}
fn terrain_color(h:Habitat)->u32 {match h {
    Habitat::Ocean=>0x427b95,Habitat::Tundra=>0x929a81,Habitat::Taiga=>0x526e5b,
    Habitat::Forest=>0x67845a,Habitat::Grassland=>0x90a466,Habitat::Wetland=>0x678e82,
    Habitat::Desert=>0xc3b180,Habitat::Alpine=>0x999c95,
}}
pub fn world_to_screen(game:&Game,p:Position)->(i32,i32) {
    (WIDTH as i32/2+(p.x-game.player.position.x)/8,HEIGHT as i32/2+(p.y-game.player.position.y)/8)
}
pub fn screen_to_world(game:&Game,x:f32,y:f32)->Pos {
    Position {x:game.player.position.x+(x as i32-WIDTH as i32/2)*8,y:game.player.position.y+(y as i32-HEIGHT as i32/2)*8}.tile()
}
fn point(game:&Game,p:Pos)->(i32,i32) {world_to_screen(game,Position::at(p))}
fn seed_at(seed:u64,p:Pos)->u64 {splitmix64(seed^(p.x as u64).wrapping_mul(0x9e3779b97f4a7c15)^(p.y as u64).rotate_left(29))}

enum Drawable {Tree(Pos,u64,Habitat),Building(usize),Person(usize),Animal(u64),Structure(u64),Loot(u64),Player}

pub fn render(game:&Game,ui:&UiState,frame:&mut Frame) {
    render_internal(game,ui,frame,true);
}
/// Same scene and map renderer; accessible responsive browser DOM owns its HUD and menus.
pub fn render_browser(game:&Game,ui:&UiState,frame:&mut Frame) {
    render_internal(game,ui,frame,false);
}
fn render_internal(game:&Game,ui:&UiState,frame:&mut Frame,native_overlays:bool) {
    frame.pixels.fill(0x1b2831);
    let center=game.player.position.tile();let mut objects:Vec<(i32,u64,Drawable)>=Vec::new();
    for y in center.y-11..=center.y+12 {for x in center.x-17..=center.x+17 {
        let p=Pos::new(x,y);let Some(ci)=game.atlas.index(p) else {continue;};
        let cell=&game.atlas.cells[ci];let tile=game.stream.tile(&game.atlas,p);let (sx,sy)=point(game,p);let n=seed_at(game.settings.seed,p);
        let mut color=terrain_color(cell.habitat);if tile.flags&FLAG_ROAD!=0 {color=0xa79877;}
        if cell.snow_l/CELL_AREA>10 {color=0xc8d2cb;}
        if tile.flags&FLAG_FARM!=0 {color=0x806449;}
        frame.rect(sx-16,sy-16,32,32,shade(color,940+(n%120) as u32));
        for k in 0..7 {let a=splitmix64(n+k);frame.rect(sx-14+(a%28) as i32,sy-14+((a>>8)%28) as i32,2,1,shade(color,780));}
        for (dx,dy) in [(1,0),(0,1)] {
            let q=p.offset(dx,dy);if let Some(j)=game.atlas.index(q) {if game.atlas.cells[j].habitat!=cell.habitat {
                let edge=shade(terrain_color(game.atlas.cells[j].habitat),850);
                if dx==1 {frame.rect(sx+13,sy-16,3,32,edge);}else{frame.rect(sx-16,sy+13,32,3,edge);}
            }}
        }
        if tile.water_mm>20 {
            let depth=tile.water_mm.min(2000);let wc=shade(0x5c98a5,1000-depth/5);
            frame.rect(sx-16,sy-16,32,32,wc);
            let ripple=((game.tick/10+n)%22) as i32;
            frame.rect(sx-13+ripple/3,sy-10+(n%19) as i32,9,1,shade(wc,1250));
            if tile.water_mm<150 {frame.rect(sx-16,sy+13,32,3,0x80b2a7);}
        }
        if cell.ice_l/CELL_AREA>100 {frame.rect(sx-16,sy-16,32,32,0xb0d1ce);frame.line(sx-12,sy-7,sx+3,sy+8,0x92b9c2);}
        if tile.flags&FLAG_BRIDGE!=0 {
            frame.rect(sx-16,sy-13,32,26,0x594c39);
            for k in 0..8 {frame.rect(sx-15+k*4,sy-12,3,24,0xad9163);}
        }
        if tile.flags&FLAG_WALL!=0 {frame.rect(sx-16,sy-29,32,42,0x737b76);frame.rect(sx-16,sy-31,32,6,0xb1b3a0);}
        let tree_habitat=matches!(cell.habitat,Habitat::Forest|Habitat::Taiga|Habitat::Wetland);
        if tree_habitat&&tile.flags==0&&tile.water_mm<200&&cell.plant_mass()>200_000&&n%21==0 {
            objects.push((sy,n,Drawable::Tree(p,n,cell.habitat)));
        }else if tile.flags&FLAG_FARM!=0||tile.flags==0&&tile.water_mm<100&&cell.plant_mass()>100_000&&n%4==0 {
            let plant=if game.season()==world_runtime::types::Season::Autumn {0xb6a25c}else{0x577244};
            for k in 0..3 {frame.rect(sx-8+k*7,sy-2,2,9,plant);frame.pixel(sx-9+k*7,sy,0xbdc57e);}
        }
        if cell.fire>0&&n%4==0 {flame(frame,sx,sy,game.tick+n);}
    }}
    work_ui::sites(game,frame);
    for b in &game.economy.buildings {if atelier_ui::cutaway(game,b.id){atelier_ui::floor(game,b.id,frame);}}
    for (i,b) in game.economy.buildings.iter().enumerate() {
        let p=b.origin.offset(i32::from(b.width)/2,i32::from(b.height));let (x,y)=point(game,p);
        if x> -250&&x<WIDTH as i32+250&&y> -250&&y<HEIGHT as i32+250 {objects.push((y,b.id,Drawable::Building(i)));}
    }
    for (i,p) in game.society.people.iter().enumerate() {if p.hp>0&&p.position.near(game.player.position,24) {let (_,y)=world_to_screen(game,p.position);objects.push((y,p.id,Drawable::Person(i)));}}
    for (&id,a) in &game.ecology.active {if a.position.near(game.player.position,24) {let (_,y)=world_to_screen(game,a.position);objects.push((y,id,Drawable::Animal(id)));}}
    for (&id,s) in &game.structures {if s.at.distance2(center)<600 {objects.push((point(game,s.at).1,id,Drawable::Structure(id)));}}
    for (&id,l) in &game.loot {if l.at.distance2(center)<600 {objects.push((point(game,l.at).1,id,Drawable::Loot(id)));}}
    objects.push((HEIGHT as i32/2,u64::MAX,Drawable::Player));objects.sort_by_key(|v|(v.0,v.1));
    for (_,_,object) in objects {match object {
        Drawable::Tree(p,n,h)=>{let (x,y)=point(game,p);tree(frame,x,y,n,h,game.season());}
        Drawable::Building(i)=>{
            let b=&game.economy.buildings[i];
            if atelier_ui::cutaway(game,b.id) {continue;}
            let b=&game.economy.buildings[i];let (x,y)=point(game,b.origin);let w=i32::from(b.width)*TILE;let h=i32::from(b.height)*TILE;
            frame.rect(x-10,y-8,w,h+6,0x435444);frame.rect(x-16,y-24,w,h,0xbaa786);
            frame.rect(x-20,y-45,w+8,h-14,0x66585a);
            for row in 0..(h-14)/8 {let c=if row%2==0 {0x9a7667}else{0x87655b};frame.rect(x-20,y-45+row*8,w+8,6,c);}
            frame.rect(x-22,y-49,w+12,6,0x51494a);
            let (dx,dy)=point(game,b.door);frame.rect(dx-11,dy-27,22,27,0x433f3a);frame.rect(dx+5,dy-12,2,2,0xe3c47b);
            frame.rect(x+10,y+h-54,22,21,0x52696b);frame.outline(x+10,y+h-54,22,21,0x8d7960);
            if !b.station.is_empty() {frame.rect(dx-35,dy-46,70,12,INK);frame.text(dx-32,dy-44,&b.station,PAPER,1);}
        }
        Drawable::Person(i)=>{
            let n=&game.society.people[i];let (x,y)=world_to_screen(game,n.position);
            if let Some(state)=game.actor_activity(world_runtime::activity::ActorRef::Person(n.id)) {
                let pose=frame.actor_animator.sample(&state,game.tick);actors::draw(frame,x,y,pose);
            }
        }
        Drawable::Player=>{
            let (x,y)=(WIDTH as i32/2,HEIGHT as i32/2);
            if game.player.hp==0 || game.tick>=game.player.invulnerable_until || game.tick%6<3 {
                if let Some(state)=game.actor_activity(world_runtime::activity::ActorRef::Player) {
                    let pose=frame.actor_animator.sample(&state,game.tick);actors::draw(frame,x,y,pose);
                }
                if game.player.swing_tick.is_some() {let d=game.player.facing;frame.line(x+d.x*9,y-18+d.y*9,x+d.x*36+5,y-18+d.y*30,0xe4e6ca);}
            }
        }
        Drawable::Animal(id)=>{let a=&game.ecology.active[&id];let def=&game.catalog.animals[game.ecology.herds[a.herd].species as usize];let (x,y)=world_to_screen(game,a.position);animal(frame,x,y,&def.key,game.tick,id);if a.hp<def.hp {bar(frame,x-15,y-26,30,3,u32::from(a.hp),u32::from(def.hp),0xc47a69);}}
        Drawable::Structure(id)=>{let s=&game.structures[&id];let (x,y)=point(game,s.at);match s.kind {
            BuildKind::Campfire=>{frame.ellipse(x,y,12,6,0x57504a);flame(frame,x,y,game.tick);}
            BuildKind::Chest=>{frame.rect(x-13,y-19,26,22,0x67523a);frame.rect(x-12,y-21,24,9,0xa48a5a);frame.rect(x-2,y-14,4,7,0xd3bf7b);}
            BuildKind::Well=>{frame.ellipse(x,y,17,10,0xaaa992);frame.ellipse(x,y-2,11,6,0x304e63);frame.rect(x-17,y-36,4,37,0x806b4e);frame.rect(x+13,y-36,4,37,0x806b4e);frame.rect(x-20,y-39,40,5,0x9c8961);}
            BuildKind::Gate=>{frame.text(x-18,y-33,if s.open {"OPEN"}else{"SHUT"},PAPER,1);}
            _=>{}
        }}
        Drawable::Loot(id)=>{let p=&game.loot[&id];let (x,y)=point(game,p.at);frame.ellipse(x,y,9,4,0x485644);frame.rect(x-6,y-13,12,13,0xc3a26a);frame.rect(x-3,y-15,6,3,0x8a7551);}
    }}
    atelier_ui::cargo_markers(game,frame);
    for p in &game.projectiles {let(x,y)=world_to_screen(game,p.position);frame.line(x,y,x-p.vx/8,y-p.vy/8,0xe1d6ae);}
    // Post-processing never feeds back into the simulation.
    let hour=game.minute()%1440/60;let light=match hour {0..=4|21..=23=>440,5|20=>600,6|19=>780,_=>1000};
    if light<1000 {
        let (cx,cy)=point(game,game.player.position.tile());
        let lit=game.player.light_until>game.tick&&game.player.hp>0;let radius=5*TILE;
        for (i,px) in frame.pixels.iter_mut().enumerate() {
            let x=i as i32%WIDTH as i32;let y=i as i32/WIDTH as i32;
            let d2=(x-cx)*(x-cx)+(y-cy)*(y-cy);
            let local=if lit&&d2<radius*radius {(900*(radius*radius-d2)/(radius*radius)) as u32}else{0};
            *px=shade(*px,light.max(local));
        }
    }
    let weather=game.weather.at(&game.atlas,center);
    if matches!(weather.kind,WeatherKind::Rain|WeatherKind::Drizzle|WeatherKind::Thunderstorm|WeatherKind::Hail|WeatherKind::Snow|WeatherKind::Blizzard) {
        let snow=matches!(weather.kind,WeatherKind::Snow|WeatherKind::Blizzard);
        for i in 0..120u64 {let h=splitmix64(i*977);let x=((h%WIDTH as u64+game.tick*(if snow {1}else{3}))%WIDTH as u64) as i32;let y=(((h>>20)%HEIGHT as u64+game.tick*(if snow {2}else{9}))%HEIGHT as u64) as i32;
            if snow {frame.rect(x,y,2,2,0xdce8e0);}else{frame.line(x,y,x-2,y-7,0x9dbbbd);}
        }
    }
    if matches!(weather.kind,WeatherKind::Fog|WeatherKind::DustStorm) {for y in 0..HEIGHT {for x in 0..WIDTH {if (x+y+game.tick as usize/10)%3==0 {let c=frame.pixels[y*WIDTH+x];frame.pixels[y*WIDTH+x]=(shade(c,700)&0xffffff).saturating_add(0x202020).min(0xffffff);}}}}
    if let Some(p)=ui.inspect {let (x,y)=point(game,p);frame.outline(x-16,y-16,32,32,0xe4d4a0);}
    if let Some(at)=ui.inspect {let (x,y)=point(game,at);frame.outline(x-17,y-17,34,34,ACCENT);}
    if native_overlays {
        hud(game,ui,frame);
        experience_ui::overlay(game,ui,frame);
        match ui.panel {Panel::None=>{},Panel::Map=>{map(game,frame);experience_ui::map_pin(game,ui,frame)},Panel::Help=>help(frame,ui),_=>menu(game,ui,frame)}
    } else if ui.panel==Panel::Map {
        map(game,frame);experience_ui::map_pin(game,ui,frame);
    }
}
fn flame(frame:&mut Frame,x:i32,y:i32,tick:u64) {
    let flicker=(tick/4%4) as i32;frame.rect(x-7,y-13,14,13,0xc66c45);frame.rect(x-4,y-22-flicker,8,20+flicker,0xe9ad58);frame.rect(x-2,y-10,4,10,0xf1d98c);
}
fn tree(f:&mut Frame,x:i32,y:i32,n:u64,h:Habitat,season:world_runtime::types::Season) {
    f.ellipse(x+4,y+1,24,9,0x455844);f.rect(x-4,y-35,8,35,0x6c5842);f.rect(x-2,y-33,2,31,0x91724e);
    let green=if season==world_runtime::types::Season::Autumn&&h!=Habitat::Taiga {0xaa8855}else{0x527250};
    if h==Habitat::Taiga {for k in 0..4 {let w=28-k*5;f.rect(x-w/2,y-29-k*10,w,14,shade(green,900+k as u32*30));}}
    else {for k in 0..7 {let v=splitmix64(n+k);f.ellipse(x+(v%27) as i32-13,y-40-((v>>8)%20) as i32,18,14,shade(green,850+(v%250) as u32));}}
}
fn animal(f:&mut Frame,x:i32,y:i32,key:&str,tick:u64,id:u64) {
    if key=="honey_bee" {
        f.ellipse(x,y,12,4,0x445749);f.rect(x-10,y-20,20,18,0xbc985b);
        for n in 0..3 {f.rect(x-10,y-17+n*5,20,2,0x72593d);}
        f.rect(x-4,y-4,8,3,INK);
        let phase=((tick/8+id)%16) as i32;f.rect(x-8+phase,y-26,3,2,0xeac66b);return;
    }

    let large=matches!(key,"deer"|"cow"|"bear"|"boar"|"wolf");let w=if large {28}else{17};
    let color=match key {"wolf"=>0x85847c,"fox"=>0xb77f55,"sheep"=>0xc8c6ad,"cow"=>0xa7987f,"trout"|"perch"=>0x93b6b3,_=>0x917962};
    f.ellipse(x,y,w/2,4,0x445749);f.ellipse(x,y-11,w/2,8,color);f.rect(x+w/2-6,y-22,9,12,color);
    f.rect(x-w/2+3,y-7,3,8,shade(color,700));f.rect(x+w/2-6,y-7,3,8-((tick/9).wrapping_add(id)%2) as i32,shade(color,700));
    f.pixel(x+w/2,y-18,INK);
    if matches!(key,"rabbit"|"deer") {f.rect(x+w/2-6,y-30,2,10,color);f.rect(x+w/2-1,y-29,2,9,color);}
}
fn bar(f:&mut Frame,x:i32,y:i32,w:i32,h:i32,value:u32,max:u32,color:u32) {f.rect(x,y,w,h,0x34414a);f.rect(x,y,(i64::from(w)*i64::from(value.min(max))/i64::from(max.max(1))) as i32,h,color);}
fn hud(game:&Game,ui:&UiState,f:&mut Frame) {
    f.rect(0,0,WIDTH as i32,38,INK);f.text(12,8,"LIVING PIXEL WORLD",PAPER,1);
    f.text(260,8,&format!("DAY {}  {}  {:02}:{:02}  {:?}",game.day(),game.season(),game.minute()%1440/60,game.minute()%60,game.weather.at(&game.atlas,game.player.position.tile()).kind),ACCENT,1);
    f.text(760,8,&format!("{} COIN | {}X{}",game.player.coins,ui.speed,if ui.paused {" PAUSE"}else{""}),PAPER,1);
    f.text(12,24,"HP",PAPER,1);bar(f,31,24,70,5,u32::from(game.player.hp),100,0xc87768);
    f.text(115,24,"ST",PAPER,1);bar(f,135,24,70,5,u32::from(game.player.stamina),100,0x9abc86);
    f.text(224,24,"FOOD",PAPER,1);bar(f,254,24,70,5,u32::from(1000-game.player.hunger.min(1000)),1000,0xc8b16e);
    let p=game.player.position.tile();f.text(760,24,&format!("{},{}",p.x,p.y),ACCENT,1);
    f.rect(0,HEIGHT as i32-42,WIDTH as i32,42,INK);f.wrapped(12,HEIGHT as i32-35,&ui.message,153,2,PAPER);
    if let Some(kind)=ui.build {f.text(350,24,&format!("BUILD {:?} | CLICK TO PLACE",kind),PAPER,1);}
    if ui.build.is_none() {work_ui::progress(game,f);}
    if ui.panel==Panel::None {
        f.rect(8,43,790,21,INK);
        f.text(16,46,if ui.chinese {"WASD 移动  Q 选目标  E 操作  F1 指引  Y 时间  V 工程  P 暂停"}else{"WASD MOVE | Q TARGET | E ACTIONS | F1 GUIDE | Y TIME | V WORK | P PAUSE"},PAPER,1);
        if ui.paused {f.rect(368,150,580,27,INK);f.text(380,156,
            ui.clock.pause_reason(false).map_or(if ui.chinese{"世界暂停"}else{"WORLD PAUSED"},|p|p.label(ui.chinese)),0xe9dbad,1);}
    }
    if game.player.hp==0 {f.rect(280,210,400,60,INK);f.text(320,225,"INCAPACITATED",0xcf967c,2);f.text(310,253,"ENTER TO RESPAWN. BAG REMAINS HERE.",PAPER,1);}
}
fn menu(game:&Game,ui:&UiState,f:&mut Frame) {
    let entries=menu_entries(game,ui);let selected=ui.selection.min(entries.len().saturating_sub(1));let start=selected.saturating_sub(11);
    f.rect(80,52,800,427,INK);f.outline(80,52,800,427,0x718d85);
    let title=match (ui.panel,ui.chinese) {(Panel::Orders,true)=>"订单与地方生活".into(),(Panel::Atelier,true)=>"作坊与生产".into(),(Panel::Context,true)=>"对象操作".into(),(Panel::Guide,true)=>"河谷手册".into(),(Panel::Time,true)=>"时间控制".into(),_=>format!("{:?}",ui.panel)};
    f.text(99,69,&title,ACCENT,2);
    f.text(410,65,if ui.chinese {"上下 选择   Enter 执行   Esc 关闭"}else{"UP/DOWN SELECT | ENTER ACT | ESC CLOSE"},PAPER,1);
    let time_label=ui.clock.pause_reason(true).map_or(if ui.chinese{"菜单中时间继续；P 暂停"}else{"TIME RUNS | P PAUSES"},|p|p.label(ui.chinese));
    f.text(410,83,time_label,ACCENT,1);
    if matches!(ui.panel,Panel::Market|Panel::Storage) {f.text(99,95,if ui.selling {"SELL MODE. TAB: BUY"}else{"BUY MODE. TAB: SELL"},PAPER,1);}
    if entries.is_empty() {f.wrapped(99,130,"Nothing available here. Markets require proximity to a settlement.",95,2,PAPER);}
    for (index,entry) in entries.iter().enumerate().skip(start).take(15) {
        let y=117+(index-start) as i32*18;if index==selected {f.rect(92,y-4,775,17,0x38544f);}
        f.text(102,y,&text::fit(&entry.label,748),if index==selected {0xe9dbad}else{PAPER},1);
    }
    if let Some(entry)=entries.get(selected) {f.rect(93,397,774,68,0x263b41);f.wrapped(103,403,&entry.detail,122,4,PAPER);}
}
fn map(game:&Game,f:&mut Frame) {
    f.rect(70,47,820,440,INK);f.text(88,61,"VALLEY ATLAS  |  VISITED LAND",ACCENT,2);
    let size=384i32;let ox=285;let oy=92;
    for y in 0..size {for x in 0..size {
        let cx=x as usize*game.atlas.side/size as usize;let cy=y as usize*game.atlas.side/size as usize;let i=cy*game.atlas.side+cx;let cell=&game.atlas.cells[i];
        let known=game.player.visited.contains(&i)||game.settings.sandbox;
        let mut color=if known {terrain_color(cell.habitat)}else{0x293d43};
        if known&&cell.surface_l/CELL_AREA>100 {color=0x568e9d;}
        f.pixel(ox+x,oy+y,color);
    }}
    let project=|p:Pos|(ox+p.x*size/game.atlas.size_m,oy+p.y*size/game.atlas.size_m);
    for r in &game.economy.roads {for pair in r.cells.windows(2) {let a=project(game.atlas.centre(pair[0]));let b=project(game.atlas.centre(pair[1]));f.line(a.0,a.1,b.0,b.1,if r.condition>0 {0xbda77a}else{0xb87563});}}
    for s in &game.economy.settlements {let(x,y)=project(s.center);f.rect(x-2,y-2,5,5,0xf1d6a2);f.text(x+5,y,&s.name,PAPER,1);}
    for q in &game.quests.contracts {if q.status==ContractStatus::Accepted {let(x,y)=project(q.target);f.outline(x-3,y-3,7,7,0xeebd6b);}}
    let(x,y)=project(game.player.position.tile());f.rect(x-2,y-2,5,5,0xe1eff0);
    f.wrapped(88,118,"Gold: settlements and accepted goals. Red road: damaged bridge. White: you. Unvisited terrain is hidden.",27,10,PAPER);
}
fn help(f:&mut Frame,ui:&UiState) {
    f.rect(100,65,760,410,INK);f.outline(100,65,760,410,ACCENT);
    f.text(120,85,if ui.chinese{"操作手册"}else{"FIELD CONTROLS"},ACCENT,2);
    let rows=[
        ("WASD  MOVE", "WASD  移动"), ("Q  CYCLE TARGET", "Q  切换附近目标"),
        ("E  TARGET ACTIONS", "E  查看选中对象的操作"), ("CLICK  SELECT BODY / TILE", "单击  选中人物或地块"),
        ("F1  FIELD GUIDE", "F1  世界状态驱动的指引"), ("Y  TIME AND BOUNDED WAIT", "Y  时间控制与有限等待"),
        ("V  WORK ORDERS", "V  工程与托管"), ("J  GOALS AND SHIPMENTS", "J  目标、运输与到货"),
        ("I / C / T  BAG / CRAFT / TRADE", "I / C / T  背包、制作、市场"), ("G / U / K  GATHER / USE / SOW", "G / U / K  采集、使用、播种"),
        ("M  MAP AND PINNED TARGET", "M  地图与标记目标"), ("P  MANUAL PAUSE / RESUME", "P  手动暂停或恢复"),
        ("N  ONE SIMULATION TICK", "N  推进一小步并保持暂停"), ("+ / -  SIMULATION SPEED", "+ / -  模拟速度"),
        ("SPACE / SHIFT  ATTACK / DODGE", "空格 / Shift  攻击、闪避"), ("RIGHT CLICK  SHOOT ARROW", "右键  射箭"),
        ("F5 / F9  SAVE / LOAD", "F5 / F9  保存、读取"), ("F6 / F12  REPLAY / FRAME", "F6 / F12  导出回放、画面"),
        ("ESC  CLOSE MENU / CANCEL WAIT", "Esc  关闭菜单或取消等待"), ("R / L / O  REST / SURVEY / COUNCIL", "R / L / O  休息、勘查、议会"),
    ];
    for (i,(en,zh)) in rows.iter().enumerate(){let x=120+(i%2) as i32*370;let y=128+(i/2) as i32*27;f.text(x,y,if ui.chinese{zh}else{en},PAPER,1);}
    f.wrapped(120,411,if ui.chinese{"菜单默认暂停，可在 Y 中切换。选中和标记不会自动移动角色。载入后保持暂停，等待不会自动恢复。"}else{"Menus pause by default; change this in Y. Selecting or pinning never moves the character. Loading pauses and never resumes a wait automatically."},114,3,ACCENT);
}

// A small self-authored bitmap alphabet. No font assets or platform font dependency.
fn glyph(c:char)->[u8;7] {match c {
'A'=>[14,17,17,31,17,17,17],'B'=>[30,17,17,30,17,17,30],'C'=>[14,17,16,16,16,17,14],
'D'=>[30,17,17,17,17,17,30],'E'=>[31,16,16,30,16,16,31],'F'=>[31,16,16,30,16,16,16],
'G'=>[14,17,16,23,17,17,15],'H'=>[17,17,17,31,17,17,17],'I'=>[14,4,4,4,4,4,14],
'J'=>[7,2,2,2,2,18,12],'K'=>[17,18,20,24,20,18,17],'L'=>[16,16,16,16,16,16,31],
'M'=>[17,27,21,21,17,17,17],'N'=>[17,25,21,19,17,17,17],'O'=>[14,17,17,17,17,17,14],
'P'=>[30,17,17,30,16,16,16],'Q'=>[14,17,17,17,21,18,13],'R'=>[30,17,17,30,20,18,17],
'S'=>[15,16,16,14,1,1,30],'T'=>[31,4,4,4,4,4,4],'U'=>[17,17,17,17,17,17,14],
'V'=>[17,17,17,17,17,10,4],'W'=>[17,17,17,21,21,27,17],'X'=>[17,17,10,4,10,17,17],
'Y'=>[17,17,10,4,4,4,4],'Z'=>[31,1,2,4,8,16,31],
'0'=>[14,17,19,21,25,17,14],'1'=>[4,12,4,4,4,4,14],'2'=>[14,17,1,2,4,8,31],
'3'=>[30,1,1,14,1,1,30],'4'=>[2,6,10,18,31,2,2],'5'=>[31,16,16,30,1,1,30],
'6'=>[14,16,16,30,17,17,14],'7'=>[31,1,2,4,8,8,8],'8'=>[14,17,17,14,17,17,14],
'9'=>[14,17,17,15,1,1,14],'.'=>[0,0,0,0,0,12,12],','=>[0,0,0,0,0,4,8],
':'=>[0,4,4,0,4,4,0],';'=>[0,4,4,0,4,4,8],'-'=>[0,0,0,31,0,0,0],
'='=>[0,0,31,0,31,0,0],'+'=>[0,4,4,31,4,4,0],'/'=>[1,2,2,4,8,8,16],
'('=>[2,4,8,8,8,4,2],')'=>[8,4,2,2,2,4,8],'['=>[14,8,8,8,8,8,14],']'=>[14,2,2,2,2,2,14],
'!'=>[4,4,4,4,4,0,4],'?'=>[14,17,1,2,4,0,4],'|'=>[4,4,4,4,4,4,4],
'\''=>[4,4,8,0,0,0,0],'"'=>[10,10,0,0,0,0,0],'%'=>[25,25,2,4,8,19,19],
'<'=>[1,2,4,8,4,2,1],'>'=>[16,8,4,2,4,8,16],'_'=>[0,0,0,0,0,0,31],
' '=>[0;7],_=>[31,17,5,5,4,0,4],
}}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn clipping_and_text_are_bounded() {let mut f=Frame::new();f.rect(-100,-100,200,200,42);f.text(950,530,"WORLD",1,2);assert_eq!(f.pixels.len(),WIDTH*HEIGHT);assert_eq!(f.pixels[0],42);}
    #[test] fn map_projection_is_consistent() {assert_eq!(TILE,256/8);}
}

pub mod audio;
