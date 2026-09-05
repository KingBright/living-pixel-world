//! Persistent people, bounded memories, utility schedules and observed-fact dialogue.
use std::collections::BTreeMap;
use crate::{binary_enum,binary_struct,content::Catalog,economy::Economy,navigation::{local_path,walkable,PathResult},streaming::Streaming,terrain::Atlas,types::*,weather::Weather,Error,Result};

#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum Intent {Sleep,Work,Eat,Trade,Socialize,Shelter,Flee,Guard}
binary_enum!(Intent {Sleep=0,Work=1,Eat=2,Trade=3,Socialize=4,Shelter=5,Flee=6,Guard=7});
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct Memory {pub minute:u64,pub kind:String,pub subject:u64,pub value:i64,pub text:String}
binary_struct!(Memory {minute,kind,subject,value,text});
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct Npc {
    pub id:EntityId,pub name:String,pub appearance:u64,pub settlement:usize,pub household:u64,
    pub kin:Vec<EntityId>,pub occupation:String,pub position:Position,pub home:Pos,pub workplace:Pos,
    pub hp:u16,pub hunger:u16,pub fatigue:u16,pub courage:u16,pub coins:u64,pub inventory:Inventory,
    pub intent:Intent,pub destination:Pos,pub path:Vec<Pos>,pub memories:Vec<Memory>,
    pub relationships:BTreeMap<EntityId,i16>,pub player_trust:i16,pub attack_ready:u64,
}
binary_struct!(Npc {id,name,appearance,settlement,household,kin,occupation,position,home,workplace,hp,hunger,fatigue,courage,coins,inventory,intent,destination,path,memories,relationships,player_trust,attack_ready});
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct Society {pub people:Vec<Npc>,pub last_event_id:u64}
binary_struct!(Society {people,last_event_id});
impl Society {
    pub fn new(atlas:&Atlas,economy:&Economy)->Self {
        let given=["Mira","Rowan","Tessa","Bram","Iris","Orin","Nessa","Flint","Elin","Alden","Vera","Tobin","Lena","Corin","Rhea"];
        let surnames=["Vale","Reed","Ash","Wren","Stone","Brook","Pike","Moss","Hale","Fern"];
        let occupations=["farmer","woodcutter","miller","smith","weaver","healer","merchant","guard","brewer","potter"];
        let mut people=Vec::new();
        for town in 0..economy.settlements.len() {for slot in 0..30usize {
            let i=town*30+slot;let id=1_000_000+i as u64;
            let home=economy.buildings.iter().filter(|b|b.settlement==town&&b.kind=="house").nth(slot/5).map(|b|b.door).unwrap_or(economy.settlements[town].center);
            let occupation=occupations[slot%occupations.len()];
            let station=match occupation {"woodcutter"=>"sawmill","miller"=>"mill","smith"=>"forge","weaver"=>"loom","healer"=>"apothecary","brewer"=>"brewery","potter"=>"kiln",_=>"workbench"};
            let workplace=economy.buildings.iter().find(|b|b.settlement==town&&b.kind=="workshop"&&b.station==station).map(|b|b.door).unwrap_or(economy.settlements[town].center);
            let household=100_000+(town*6+slot/5) as u64;
            let kin=(0..30).filter(|&j|j/5==slot/5&&j!=slot).map(|j|1_000_000+(town*30+j) as u64).collect();
            people.push(Npc {id,name:format!("{} {}",given[i%15],surnames[i/15]),appearance:roll(atlas.seed,501,0,id,0,u64::MAX),settlement:town,household,kin,
                occupation:occupation.into(),position:Position::at(home),home,workplace,hp:100,hunger:100,fatigue:100,courage:(200+roll(atlas.seed,502,0,id,0,700)) as u16,
                coins:100,inventory:Inventory::default(),intent:Intent::Work,destination:workplace,path:Vec::new(),memories:Vec::new(),relationships:BTreeMap::new(),player_trust:0,attack_ready:0});
        }}
        for person in &mut people {for &relative in &person.kin {person.relationships.insert(relative,40);}}
        Self {people,last_event_id:0}
    }
    pub fn person(&self,id:EntityId)->Option<&Npc> {self.people.iter().find(|p|p.id==id)}
    pub fn person_mut(&mut self,id:EntityId)->Option<&mut Npc> {self.people.iter_mut().find(|p|p.id==id)}
    pub fn nearest(&self,at:Position,metres:i32)->Option<EntityId> {
        self.people.iter().filter(|p|p.hp>0&&p.position.near(at,metres)).min_by_key(|p|(p.position.tile().distance2(at.tile()),p.id)).map(|p|p.id)
    }
    pub fn remember(&mut self,at:Pos,town:Option<usize>,memory:Memory) {
        self.last_event_id=self.last_event_id.saturating_add(1);
        for p in &mut self.people {
            if p.hp==0 {continue;}
            if p.position.tile().distance2(at)<40*40||town==Some(p.settlement) {
                p.memories.push(memory.clone());if p.memories.len()>32 {p.memories.remove(0);}
            }
        }
    }
    pub fn dialogue(&self,id:EntityId)->Result<String> {
        let p=self.person(id).ok_or_else(||Error::invalid("unknown person"))?;
        if p.hp==0 {return Err(Error::invalid("this person cannot speak"));}
        let tone=if p.player_trust< -30 {"Keep your distance."}else if p.player_trust>50 {"You have earned my trust."}else{"What brings you here?"};
        let mut text=format!("{}: I work as a {}. {}",p.name,p.occupation,tone);
        for m in p.memories.iter().rev().take(3) {text.push_str(&format!("\n[Day {}, {:02}:{:02}] {}",m.minute/1440+1,m.minute%1440/60,m.minute%60,m.text));}
        if p.memories.is_empty() {text.push_str("\nI have no recent news of my own.");}
        Ok(text)
    }
    pub fn minute(&mut self,atlas:&Atlas,stream:&Streaming,economy:&mut Economy,catalog:&Catalog,weather:&Weather,minute:u64,player:Position,wanted:u16) {
        let hour=minute%1440/60;
        for p in &mut self.people {
            if p.hp==0 {continue;}
            p.hunger=(p.hunger+1).min(1000);
            if p.intent==Intent::Sleep {p.fatigue=p.fatigue.saturating_sub(5);}else{p.fatigue=(p.fatigue+1).min(1000);}
            let storm=weather.at(atlas,p.position.tile()).kind.hazardous();
            let fire=atlas.index(p.position.tile()).is_some_and(|i|atlas.cells[i].fire>100);
            let mut choices=vec![(if hour<6||hour>=22 {700+p.fatigue}else{p.fatigue/2},Intent::Sleep),
                (if (7..18).contains(&hour){600}else{100},Intent::Work),(p.hunger,Intent::Eat),(300,Intent::Socialize)];
            if storm {choices.push((900,Intent::Shelter));}
            if fire {choices.push((1100,Intent::Flee));}
            if wanted>0&&p.occupation=="guard"&&p.position.near(player,60) {choices.push((1200,Intent::Guard));}
            let intent=choices.into_iter().enumerate().max_by_key(|(i,(score,_))|(*score,std::cmp::Reverse(*i))).map(|(_,(_,intent))|intent).unwrap_or(Intent::Work);
            p.destination=match intent {
                Intent::Sleep|Intent::Shelter=>p.home,Intent::Work=>p.workplace,Intent::Guard=>player.tile(),
                Intent::Flee=>p.home.offset(0,12),_=>economy.settlements[p.settlement].center,
            };
            if p.intent!=intent {p.path.clear();}p.intent=intent;
            if intent==Intent::Eat&&p.position.tile().distance2(economy.settlements[p.settlement].center)<24*24 {
                let food=catalog.items.iter().enumerate().filter(|(_,i)|i.nutrition>0&&i.group=="food")
                    .filter(|(i,_)|economy.settlements[p.settlement].inventory.count(*i as u16)>0)
                    .min_by_key(|(i,item)|u64::from(economy.settlements[p.settlement].prices[&(*i as u16)])*100/u64::from(item.nutrition)).map(|(i,_)|i as u16);
                if let Some(item)=food {
                    if economy.buy(p.settlement,item,1,&mut p.inventory,&mut p.coins).is_ok() {
                        let _=p.inventory.remove(item,1);p.hunger=p.hunger.saturating_sub(catalog.items[item as usize].nutrition*10);
                        economy.ledger.consumed_g+=u64::from(catalog.items[item as usize].mass_g);
                    }
                }
            }
            if p.hunger>=1000&&minute%60==0 {p.hp=p.hp.saturating_sub(1);}
            if p.hunger<400&&minute%120==0 {p.hp=(p.hp+1).min(100);}
            if minute%60==0&&intent==Intent::Work {
                let town=&mut economy.settlements[p.settlement];let wage=town.treasury.min(2);town.treasury-=wage;p.coins+=wage;
            }
            if minute%1440==0 {
                let tax=p.coins*u64::from(economy.polity.tax_permille)/1000;p.coins-=tax;economy.settlements[p.settlement].treasury+=tax;
                let town=&economy.settlements[p.settlement];
                p.memories.push(Memory {minute,kind:"market".into(),subject:town.id,value:i64::from(town.prosperity),text:format!("At {} the stores are {}.",town.name,if town.inventory.stacks.values().sum::<u32>()<150 {"running low"}else{"still supplied"})});
                if p.memories.len()>32 {p.memories.remove(0);}
            }
            // Distant people retain identity and needs, but do not run fine A*.
            if !p.position.near(player,128) {
                let from=p.position.tile();let next=from.offset((p.destination.x-from.x).signum(),(p.destination.y-from.y).signum());
                if walkable(atlas,stream,next) {p.position=Position::at(next);}
            }
        }
        if minute%30==0 {self.social_contact(minute);}
        for (i,town) in economy.settlements.iter_mut().enumerate() {
            town.workers_active=self.people.iter().filter(|p|p.settlement==i&&p.hp>0&&p.intent==Intent::Work&&p.position.tile().distance2(p.workplace)<=16).count() as u16;
        }
        if minute%1440==0 {
            for (i,town) in economy.settlements.iter_mut().enumerate() {
                town.population=self.people.iter().filter(|p|p.settlement==i&&p.hp>0).count() as u32;
                let starving=self.people.iter().filter(|p|p.settlement==i&&p.hunger>800).count() as u16;
                town.unrest=(town.unrest+starving*2).saturating_sub(2).min(1000);
            }
            let unrest=economy.settlements.iter().map(|s|u32::from(s.unrest)).sum::<u32>()/5;
            economy.polity.legitimacy=(1000-unrest.min(1000)) as u16;
            if minute/1440>=economy.polity.election_day {
                if let Some(leader)=self.people.iter().filter(|p|p.hp>0).max_by_key(|p|(p.player_trust,i32::from(p.courage)-i32::from(p.hunger),std::cmp::Reverse(p.id))) {economy.polity.leader=leader.id;}
                economy.polity.election_day=minute/1440+30;
            }
        }
    }
    /// Contact updates only people actually colocated. Rumours retain their speaker.
    /// Snapshot the contacts first so iteration order cannot make news cascade in one step.
    fn social_contact(&mut self,minute:u64) {
        let mut contacts=Vec::new();
        for a in 0..self.people.len() {for b in a+1..self.people.len() {
            let x=&self.people[a];let y=&self.people[b];
            if x.hp==0||y.hp==0||x.settlement!=y.settlement||!x.position.near(y.position,6) {continue;}
            if x.intent!=Intent::Socialize&&y.intent!=Intent::Socialize&&x.household!=y.household {continue;}
            let news=|p:&Npc|p.memories.iter().rev().find(|m|m.kind!="rumour"&&minute.saturating_sub(m.minute)<1440).cloned();
            contacts.push((a,b,news(x),news(y)));
        }}
        for (a,b,news_a,news_b) in contacts {
            let aid=self.people[a].id;let bid=self.people[b].id;
            let aname=self.people[a].name.clone();let bname=self.people[b].name.clone();
            for (index,other,speaker,news) in [(a,bid,bname,news_b),(b,aid,aname,news_a)] {
                let person=&mut self.people[index];
                let relation=person.relationships.entry(other).or_insert(0);*relation=(*relation+1).min(100);
                if let Some(m)=news {
                    if !person.memories.iter().any(|known|known.subject==m.subject&&known.minute==m.minute) {
                        person.memories.push(Memory{minute:m.minute,kind:"rumour".into(),subject:m.subject,value:m.value,text:format!("{} told me: {}",speaker,m.text)});
                        if person.memories.len()>32 {person.memories.remove(0);}
                    }
                }
            }
        }
    }
    pub fn motion(&mut self,atlas:&Atlas,stream:&Streaming,player:Position,tick:u64) {
        for p in &mut self.people {
            if p.hp==0||!p.position.near(player,128)||matches!(p.intent,Intent::Sleep|Intent::Shelter)&&p.position.tile()==p.home {continue;}
            if p.path.is_empty()&&p.position.tile()!=p.destination&&tick%60==p.id%60 {
                if let PathResult::Found(path)=local_path(atlas,stream,p.position.tile(),p.destination,2048) {p.path=path;}
            }
            let Some(&next)=p.path.first() else {continue;};
            if !walkable(atlas,stream,next) {p.path.clear();continue;}
            let target=Position::at(next);let dx=target.x-p.position.x;let dy=target.y-p.position.y;
            let speed=if p.intent==Intent::Flee||p.intent==Intent::Guard {18}else{10};
            p.position.x+=dx.clamp(-speed,speed);p.position.y+=dy.clamp(-speed,speed);
            if p.position==target {p.path.remove(0);}
        }
    }
    pub fn coin_total(&self)->u64 {self.people.iter().map(|p|p.coins).sum()}
    pub fn validate(&self,atlas:&Atlas,economy:&Economy,catalog:&Catalog)->Result<()> {
        if self.people.len()!=150 {return Err(Error::invalid("expected 150 persistent NPCs"));}
        let ids:std::collections::BTreeSet<_>=self.people.iter().map(|p|p.id).collect();
        if ids.len()!=self.people.len() {return Err(Error::invalid("duplicate NPC identity"));}
        for p in &self.people {
            if p.settlement>=economy.settlements.len()||atlas.index(p.position.tile()).is_none()||p.hp>100||p.hunger>1000||p.fatigue>1000||p.memories.len()>32||p.relationships.len()>150||p.relationships.iter().any(|(id,value)|!ids.contains(id)||!(-100..=100).contains(value))||p.path.len()>10000||p.kin.iter().any(|id|!ids.contains(id)) {return Err(Error::invalid("invalid NPC state"));}
            p.inventory.validate(catalog)?;
        }
        Ok(())
    }
}
