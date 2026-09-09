//! Local citizenship, bounded faction politics and policies with economic consequences.
use std::collections::BTreeMap;
use crate::{binary_enum,binary_struct,game::{Game,Player},society::Society,types::*,Error,Result};

pub const PLAYER_CANDIDATE:u64=0;
pub const NO_LEADER:u64=u64::MAX;
pub const FACTIONS:[&str;3]=["River Commons","Craft Guild","Valley Wardens"];
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum Topic { Greeting, News, Work, Family, Politics, Promises }
binary_enum!(Topic {Greeting=0,News=1,Work=2,Family=3,Politics=4,Promises=5});
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum Policy { PublicRelief, ForestProtection }
binary_enum!(Policy {PublicRelief=0,ForestProtection=1});
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct Council {
    pub citizenship:Option<usize>,pub player_faction:Option<u8>,pub standing:bool,
    pub ballot:Option<u64>,pub term:u64,pub public_relief:bool,pub forest_protection:bool,
    pub last_results:BTreeMap<u64,u32>,pub nominees:Vec<u64>,pub relief_units:u64,pub donated_coins:u64,
    pub last_daily:u64,
}
binary_struct!(Council {citizenship,player_faction,standing,ballot,term,public_relief,
    forest_protection,last_results,nominees,relief_units,donated_coins,last_daily});
impl Default for Council {
    fn default()->Self {Self{citizenship:None,player_faction:None,standing:false,ballot:None,
        term:0,public_relief:false,forest_protection:false,last_results:BTreeMap::new(),nominees:Vec::new(),
        relief_units:0,donated_coins:0,last_daily:0}}
}
impl Council {
    pub fn new(society:&Society,day:u64)->Self {Self{nominees:Self::nominate(society,day),..Self::default()}}
    fn nominate(society:&Society,day:u64)->Vec<u64> {
        let mut result=Vec::new();
        for faction in 0..3 {
            if let Some(p)=society.people.iter().filter(|p|p.hp>0&&p.adult(day)&&p.faction==faction)
                .max_by_key(|p|(p.courage,std::cmp::Reverse(p.id))) {
                result.push(p.id);
            }
        }
        result.sort();result.dedup();result
    }
    pub fn candidates(&self,society:&Society,player:&Player,day:u64)->Vec<u64> {
        // A registered slate is stable during a term. Only death removes a nominee.
        let mut result:Vec<_>=self.nominees.iter().copied().filter(|&id|society.person(id).is_some_and(|p|p.hp>0&&p.adult(day))).collect();
        if self.standing&&self.citizenship.is_some()&&player.hp>0&&player.wanted==0 {result.push(PLAYER_CANDIDATE);}
        result.sort();result.dedup();result
    }
    pub fn validate(&self,game:&Game)->Result<()> {
        if self.citizenship.is_some_and(|i|i>=game.economy.settlements.len())
            ||self.player_faction.is_some_and(|i|i>=3)
            ||self.player_faction.is_some()&&self.citizenship.is_none()
            ||self.standing&&self.citizenship.is_none()
            ||self.last_results.len()>4||self.nominees.len()>3||self.nominees.windows(2).any(|p|p[0]>=p[1])||self.last_daily>game.minute()/1440
            ||game.economy.polity.tax_permille>200 {
            return Err(Error::invalid("invalid council state"));
        }
        for id in self.ballot.iter().chain(self.last_results.keys()).chain(self.nominees.iter()) {
            if *id!=PLAYER_CANDIDATE&&game.society.person(*id).is_none() {
                return Err(Error::invalid("council references an unknown person"));
            }
        }
        Ok(())
    }
}
impl Game {
    pub(crate) fn register_citizen(&mut self,town:usize)->Result<String> {
        self.require_town(town)?;
        if self.council.citizenship.is_some()||self.player.wanted>0||self.player.coins<10 {
            return Err(Error::invalid("citizenship requires no existing registration, no warrant and 10 copper"));
        }
        let treasury=self.economy.settlements[town].treasury.checked_add(10)
            .ok_or_else(||Error::invalid("treasury overflow"))?;
        self.player.coins-=10;self.economy.settlements[town].treasury=treasury;
        self.council.citizenship=Some(town);
        Ok(format!("Registered as a citizen of {}. One person, one vote.",self.economy.settlements[town].name))
    }
    pub(crate) fn join_faction(&mut self,faction:u8)->Result<String> {
        if faction>=3||self.council.citizenship.is_none()||self.player.wanted>0 {
            return Err(Error::invalid("join requires citizenship, no warrant and faction 0..=2"));
        }
        if self.council.player_faction==Some(faction) {return Err(Error::invalid("already a member"));}
        self.council.player_faction=Some(faction);
        Ok(format!("Joined {}. Membership influences, but does not guarantee, votes.",FACTIONS[faction as usize]))
    }
    pub(crate) fn stand_for_election(&mut self)->Result<String> {
        self.require_town(0)?;
        if self.council.citizenship.is_none()||self.council.standing||self.player.wanted>0||self.player.reputation<20 {
            return Err(Error::invalid("candidacy requires citizenship, reputation >=20, no warrant and no existing candidacy"));
        }
        self.council.standing=true;Ok("Candidacy registered for the next council election.".into())
    }
    pub(crate) fn vote(&mut self,candidate:u64)->Result<String> {
        self.require_town(self.council.citizenship.ok_or_else(||Error::invalid("citizenship is required"))?)?;
        if self.council.ballot.is_some()||self.player.wanted>0
            ||!self.council.candidates(&self.society,&self.player,self.minute()/1440).contains(&candidate) {
            return Err(Error::invalid("already voted, wanted, or candidate is not on the current slate"));
        }
        self.council.ballot=Some(candidate);Ok("Your ballot is recorded for this term.".into())
    }
    fn require_office(&self)->Result<()> {
        self.require_town(0)?;
        if self.economy.polity.leader!=PLAYER_CANDIDATE||self.council.citizenship.is_none()||self.player.wanted>0 {
            return Err(Error::invalid("only the serving player councillor may enact policy"));
        }
        Ok(())
    }
    pub(crate) fn set_tax(&mut self,permille:u16)->Result<String> {
        self.require_office()?;
        if permille>200||permille==self.economy.polity.tax_permille {return Err(Error::invalid("tax must change and remain in 0..=200 permille"));}
        self.economy.polity.tax_permille=permille;
        self.emit("tax",&format!("The council set the daily wealth levy to {permille} per thousand."),self.player.position.tile(),Some(0));
        Ok("Tax policy enacted. The next daily collection uses it.".into())
    }
    pub(crate) fn set_policy(&mut self,policy:Policy,enabled:bool)->Result<String> {
        self.require_office()?;
        let slot=match policy {Policy::PublicRelief=>&mut self.council.public_relief,Policy::ForestProtection=>&mut self.council.forest_protection};
        if *slot==enabled {return Err(Error::invalid("policy already has that value"));}
        *slot=enabled;
        self.emit("policy",&format!("{policy:?}: {}.",if enabled{"enacted"}else{"repealed"}),self.player.position.tile(),Some(0));
        Ok("Policy recorded in the authoritative world.".into())
    }
    pub(crate) fn donate(&mut self,town:usize,coins:u64)->Result<String> {
        self.require_town(town)?;
        if coins==0||coins>10_000||coins>self.player.coins {return Err(Error::invalid("donation must be affordable and in 1..=10000 copper"));}
        let treasury=self.economy.settlements[town].treasury.checked_add(coins).ok_or_else(||Error::invalid("treasury overflow"))?;
        let before=self.council.donated_coins;
        let after=before.checked_add(coins).ok_or_else(||Error::invalid("donation counter overflow"))?;
        self.player.coins-=coins;self.economy.settlements[town].treasury=treasury;self.council.donated_coins=after;
        // Threshold differences make one donation and many smaller ones award the same total.
        let earned=(after.min(1000)/50)-(before.min(1000)/50);
        self.player.reputation=self.player.reputation.saturating_add(earned as i16).min(1000);
        Ok(format!("Transferred {coins} copper to the settlement treasury."))
    }
    pub(crate) fn converse(&mut self,id:u64,topic:Topic)->Result<String> {
        if topic==Topic::Promises {return self.promise_dialogue(id);}
        let p=self.society.person(id).ok_or_else(||Error::invalid("unknown person"))?;
        self.require_near(p.position.tile(),4)?;
        if p.hp==0 {return Err(Error::invalid("this person cannot speak"));}
        let text=match topic {
            Topic::Promises=>self.promise_dialogue(id)?,
            Topic::Greeting|Topic::News=>self.society.dialogue(id)?,
            Topic::Work=>format!("{}: I am a {} at {},{}. My current intention is {:?}.",p.name,p.occupation,p.workplace.x,p.workplace.y,p.intent),
            Topic::Family=>{
                let relatives=p.kin.iter().filter_map(|&id|self.society.person(id)).map(|p|format!("{}{}",p.name,if p.hp==0{" (deceased)"}else{""})).collect::<Vec<_>>().join(", ");
                format!("{}: I am {} years old. My household is {}. Family: {}.",p.name,p.age_days(self.minute()/1440)/DAYS_PER_YEAR,p.household,relatives)
            }
            Topic::Politics=>format!("{}: I support {}. The next election is on day {}. The current levy is {} per thousand.",p.name,FACTIONS[p.faction as usize],self.economy.polity.election_day+1,self.economy.polity.tax_permille),
        };
        let day=self.minute()/1440;
        let person=self.society.person_mut(id).expect("known speaker");
        if person.last_contact_day!=Some(day) {
            person.player_trust=person.player_trust.saturating_add(1).min(1000);person.last_contact_day=Some(day);
        }
        Ok(text)
    }
    pub(crate) fn give_item(&mut self,id:u64,item:ItemId,quantity:u32)->Result<String> {
        let person=self.society.person(id).ok_or_else(||Error::invalid("unknown recipient"))?;
        self.require_near(person.position.tile(),4)?;
        if person.hp==0||quantity==0||quantity>100 {return Err(Error::invalid("gift recipient or quantity is invalid"));}
        let definition=self.catalog.items.get(item as usize).ok_or_else(||Error::invalid("unknown item"))?;
        if self.player.inventory.count(item)<quantity||!person.inventory.can_add(item,quantity) {return Err(Error::invalid("gift cannot be transferred"));}
        let value=u64::from(definition.base_price)*u64::from(quantity);let day=self.minute()/1440;
        self.player.inventory.remove(item,quantity)?;
        let person=self.society.person_mut(id).expect("known recipient");person.inventory.add(item,quantity)?;
        if person.last_contact_day!=Some(day) {
            person.player_trust=person.player_trust.saturating_add((value/10).clamp(1,5) as i16).min(1000);
            person.last_contact_day=Some(day);
        }
        Ok("Gift transferred from your backpack to the recipient's inventory.".into())
    }
    pub(crate) fn civic_day(&mut self,day:u64)->Result<()> {
        if day<=self.council.last_daily {return Ok(());}
        if self.council.public_relief {
            for p in &mut self.society.people {
                if p.hp==0||p.hunger<600 {continue;}
                let town=&mut self.economy.settlements[p.settlement];
                let food=self.catalog.items.iter().enumerate().filter(|(id,d)|d.nutrition>0&&d.group=="food"&&town.inventory.count(*id as u16)>0)
                    .min_by_key(|(id,d)|(u64::from(d.base_price)*100/u64::from(d.nutrition),*id)).map(|(id,_)|id);
                if let Some(item)=food {
                    town.inventory.remove(item as u16,1)?;
                    p.hunger=p.hunger.saturating_sub(self.catalog.items[item].nutrition.saturating_mul(10));
                    self.economy.ledger.consumed_g+=u64::from(self.catalog.items[item].mass_g);
                    self.council.relief_units+=1;town.unrest=town.unrest.saturating_sub(1);
                }
            }
        }
        let vacant=self.economy.polity.leader!=PLAYER_CANDIDATE
            &&self.economy.polity.leader!=NO_LEADER
            &&self.society.person(self.economy.polity.leader).is_none_or(|p|p.hp==0);
        if day>=self.economy.polity.election_day||vacant {
            let slate=self.council.candidates(&self.society,&self.player,day);
            let mut votes:BTreeMap<_,u32>=slate.iter().map(|&id|(id,0)).collect();
            for voter in self.society.people.iter().filter(|p|p.hp>0&&p.adult(day)) {
                let choice=slate.iter().copied().max_by_key(|&id| {
                    let score=if id==PLAYER_CANDIDATE {
                        i64::from(self.player.reputation)*2+i64::from(voter.player_trust)*3
                            +if self.council.player_faction==Some(voter.faction){250}else{0}
                    }else{
                        let candidate=self.society.person(id).expect("slate contains people");
                        i64::from(candidate.courage)/3+i64::from(voter.relationships.get(&id).copied().unwrap_or(0))*2
                            +if candidate.faction==voter.faction{250}else{0}
                            +if candidate.settlement==voter.settlement{60}else{0}
                    };
                    (score,std::cmp::Reverse(id))
                });
                if let Some(id)=choice {*votes.get_mut(&id).expect("known candidate")+=1;}
            }
            if let Some(id)=self.council.ballot {if self.council.citizenship.is_some()&&self.player.hp>0&&self.player.wanted==0 {
                if let Some(n)=votes.get_mut(&id) {*n+=1;}
            }}
            let winner=votes.iter().max_by_key(|(id,n)|(**n,std::cmp::Reverse(**id))).map(|(&id,_)|id).unwrap_or(NO_LEADER);
            self.economy.polity.leader=winner;self.economy.polity.election_day=day+30;
            self.council.last_results=votes;self.council.nominees=Council::nominate(&self.society,day);self.council.ballot=None;self.council.standing=false;self.council.term+=1;
            let name=if winner==PLAYER_CANDIDATE{"the player".into()}else if winner==NO_LEADER{"no eligible candidate".into()}else{self.society.person(winner).expect("winner checked").name.clone()};
            self.emit("election",&format!("The council elected {name}."),self.economy.settlements[0].center,Some(0));
        }
        self.council.last_daily=day;Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Action,Settings};
    fn world()->Game {Game::new(Settings{seed:42,size_m:1024,active_radius:0,sandbox:false}).unwrap()}
    #[test]
    fn eligible_adults_vote_once_and_the_player_can_win() {
        let mut g=world();g.command(Action::Register{town:0}).unwrap();g.player.reputation=1000;
        g.command(Action::StandForElection).unwrap();g.command(Action::Vote{candidate:0}).unwrap();
        let day=30;g.tick=day*1440*TICKS_PER_MINUTE;
        let adults=g.society.people.iter().filter(|p|p.hp>0&&p.adult(day)).count() as u32;
        let before=g.coin_total();g.civic_day(day).unwrap();
        assert_eq!(g.economy.polity.leader,PLAYER_CANDIDATE);
        assert_eq!(g.council.last_results.values().sum::<u32>(),adults+1);
        assert_eq!(g.coin_total(),before);assert_eq!(g.council.term,1);assert!(g.council.ballot.is_none());
        let hash=g.checksum();g.civic_day(day).unwrap();assert_eq!(g.checksum(),hash);
        g.command(Action::SetPolicy{policy:Policy::ForestProtection,enabled:true}).unwrap();g.validate().unwrap();
    }
    #[test]
    fn daily_relief_debits_actual_food_and_has_no_currency_faucet() {
        let mut g=world();g.tick=1440*TICKS_PER_MINUTE;g.council.public_relief=true;
        g.society.people[0].hunger=900;
        let stock:u64=g.economy.settlements.iter().map(|s|g.catalog.inventory_mass(&s.inventory)).sum();
        let consumed=g.economy.ledger.consumed_g;let money=g.coin_total();g.civic_day(1).unwrap();
        let after:u64=g.economy.settlements.iter().map(|s|g.catalog.inventory_mass(&s.inventory)).sum();
        assert_eq!(stock-after,g.economy.ledger.consumed_g-consumed);assert_eq!(g.council.relief_units,1);
        assert!(g.society.people[0].hunger<900);assert_eq!(g.coin_total(),money);
        let hash=g.checksum();g.civic_day(1).unwrap();assert_eq!(g.checksum(),hash);
    }
    #[test]
    fn dead_nominees_cannot_collect_votes() {
        let mut g=world();let id=g.council.nominees[0];g.society.person_mut(id).unwrap().hp=0;
        assert!(!g.council.candidates(&g.society,&g.player,0).contains(&id));
    }
    #[test]
    fn empty_treasury_inventory_cannot_feed_relief_recipients() {
        let mut g=world();g.tick=1440*TICKS_PER_MINUTE;g.council.public_relief=true;
        for p in &mut g.society.people {p.hunger=900;}
        for town in &mut g.economy.settlements {town.inventory=Inventory::default();}
        g.civic_day(1).unwrap();assert_eq!(g.council.relief_units,0);
        assert!(g.society.people.iter().all(|p|p.hunger==900));
    }
}
