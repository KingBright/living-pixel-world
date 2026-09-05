//! Contracts bind authored anchors and market shortages to real state. Rewards are escrowed.
use std::collections::BTreeSet;
use crate::{binary_enum,binary_struct,content::Catalog,economy::Economy,terrain::Atlas,types::*,Error,Result};

#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum Goal {Deliver,Repair,Visit,Clean,Hunt,Relationship,Network}
binary_enum!(Goal {Deliver=0,Repair=1,Visit=2,Clean=3,Hunt=4,Relationship=5,Network=6});
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum ContractStatus {Locked,Available,Accepted,Completed,Expired}
binary_enum!(ContractStatus {Locked=0,Available=1,Accepted=2,Completed=3,Expired=4});
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct Contract {
    pub id:u64,pub title:String,pub description:String,pub goal:Goal,pub town:usize,pub target:Pos,
    pub target_id:u64,pub item:ItemId,pub quantity:u32,pub reward:u64,pub escrow:u64,pub status:ContractStatus,
    pub prerequisite:Option<u64>,pub deadline_minute:Option<u64>,pub authored:bool,
}
binary_struct!(Contract {id,title,description,goal,town,target,target_id,item,quantity,reward,escrow,status,prerequisite,deadline_minute,authored});
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct QuestBook {pub contracts:Vec<Contract>,pub next_id:u64,pub discovered:BTreeSet<usize>}
binary_struct!(QuestBook {contracts,next_id,discovered});
impl QuestBook {
    pub fn new(atlas:&Atlas,economy:&Economy,catalog:&Catalog)->Result<Self> {
        let mut contracts=Vec::new();
        for (i,anchor) in catalog.anchors.iter().enumerate() {
            let goal=match anchor.objective.as_str() {"deliver"=>Goal::Deliver,"repair"=>Goal::Repair,"visit"=>Goal::Visit,"clean"=>Goal::Clean,"hunt"=>Goal::Hunt,"relationship"=>Goal::Relationship,"network"=>Goal::Network,_=>return Err(Error::invalid("unknown objective"))};
            let town=if i==6 {1}else{0};let mut target=economy.settlements[town].center;let mut target_id=0;
            match goal {
                Goal::Repair=>{if let Some(cell)=economy.roads[0].bridge_cell {target=atlas.centre(cell);}target_id=0;}
                Goal::Visit=>{
                    let i=atlas.cells.iter().enumerate().filter(|(_,c)|c.habitat!=Habitat::Ocean&&c.accumulation>100).max_by_key(|(i,c)|(c.elevation_dm,std::cmp::Reverse(*i))).map(|(i,_)|i).unwrap_or(economy.settlements[0].cell);
                    target=atlas.centre(i);
                }
                Goal::Clean=>{if let Some(i)=economy.roads[0].bridge_cell {target=atlas.centre(i);}}
                Goal::Relationship=>{target_id=1_000_000;}
                _=>{}
            }
            contracts.push(Contract {id:1000+i as u64,title:anchor.title.clone(),description:anchor.description.clone(),goal,town,target,target_id,
                item:anchor.item,quantity:anchor.quantity,reward:u64::from(anchor.reward),escrow:0,status:if i==0 {ContractStatus::Available}else{ContractStatus::Locked},
                prerequisite:if anchor.prerequisite==0 {None}else{Some(999+u64::from(anchor.prerequisite))},deadline_minute:None,authored:true});
        }
        Ok(Self {contracts,next_id:10_000,discovered:BTreeSet::new()})
    }
    pub fn find(&self,id:u64)->Option<&Contract> {self.contracts.iter().find(|c|c.id==id)}
    pub fn find_mut(&mut self,id:u64)->Option<&mut Contract> {self.contracts.iter_mut().find(|c|c.id==id)}
    pub fn accept(&mut self,id:u64,economy:&mut Economy,minute:u64)->Result<()> {
        let c=self.find_mut(id).ok_or_else(||Error::invalid("unknown contract"))?;
        if c.status!=ContractStatus::Available||c.deadline_minute.is_some_and(|d|minute>d) {return Err(Error::invalid("contract is not available"));}
        let treasury=&mut economy.settlements[c.town].treasury;
        if *treasury<c.reward {return Err(Error::invalid("issuer cannot fund the reward"));}
        *treasury-=c.reward;c.escrow=c.reward;c.status=ContractStatus::Accepted;Ok(())
    }
    pub fn abandon(&mut self,id:u64,economy:&mut Economy)->Result<()> {
        let c=self.find_mut(id).ok_or_else(||Error::invalid("unknown contract"))?;
        if c.status!=ContractStatus::Accepted {return Err(Error::invalid("contract has not been accepted"));}
        let treasury=&mut economy.settlements[c.town].treasury;
        *treasury=treasury.checked_add(c.escrow).ok_or_else(||Error::invalid("treasury overflow"))?;
        c.escrow=0;c.status=ContractStatus::Available;Ok(())
    }
    pub fn update(&mut self,economy:&mut Economy,catalog:&Catalog,minute:u64) {
        let complete:BTreeSet<_>=self.contracts.iter().filter(|c|c.status==ContractStatus::Completed).map(|c|c.id).collect();
        for c in &mut self.contracts {
            if c.status==ContractStatus::Locked&&c.prerequisite.is_none_or(|id|complete.contains(&id)) {c.status=ContractStatus::Available;}
            if matches!(c.status,ContractStatus::Available|ContractStatus::Accepted)&&c.deadline_minute.is_some_and(|d|minute>d) {
                economy.settlements[c.town].treasury+=c.escrow;c.escrow=0;c.status=ContractStatus::Expired;
            }
        }
        if minute%1440!=0 {return;}
        // Retain every authored anchor; bound renewable notices, not persistent story state.
        self.contracts.retain(|c|c.authored||!matches!(c.status,ContractStatus::Completed|ContractStatus::Expired));
        for (town,s) in economy.settlements.iter().enumerate() {
            if self.contracts.len()>=64 {break;}
            let item=catalog.items.iter().enumerate().filter(|(_,i)|i.nutrition>20).min_by_key(|(i,_)|s.inventory.count(*i as u16)).map(|(i,_)|i as u16);
            let Some(item)=item else {continue;};
            if s.inventory.count(item)>10||self.contracts.iter().any(|c|!c.authored&&c.town==town&&c.item==item) {continue;}
            let quantity=6;let reward=u64::from(s.prices[&item])*u64::from(quantity)*2;
            self.contracts.push(Contract {id:self.next_id,title:format!("{} needs {}",s.name,catalog.items[item as usize].name),description:"Deliver goods into the issuers actual inventory.".into(),
                goal:Goal::Deliver,town,target:s.center,target_id:0,item,quantity,reward,escrow:0,status:ContractStatus::Available,prerequisite:None,deadline_minute:Some(minute+3*1440),authored:false});
            self.next_id+=1;
        }
    }
    pub fn coin_total(&self)->u64 {self.contracts.iter().map(|c|c.escrow).sum()}
    pub fn validate(&self,atlas:&Atlas,economy:&Economy,catalog:&Catalog)->Result<()> {
        if self.contracts.len()>64 {return Err(Error::invalid("too many contracts"));}
        let ids:BTreeSet<_>=self.contracts.iter().map(|c|c.id).collect();
        if ids.len()!=self.contracts.len() {return Err(Error::invalid("duplicate contract"));}
        for c in &self.contracts {
            if c.town>=economy.settlements.len()||c.item as usize>=catalog.items.len()||atlas.index(c.target).is_none()||c.quantity==0||c.prerequisite.is_some_and(|i|!ids.contains(&i)) {return Err(Error::invalid("invalid contract target or reference"));}
            if c.status==ContractStatus::Accepted&&c.escrow!=c.reward||c.status!=ContractStatus::Accepted&&c.escrow!=0 {return Err(Error::invalid("invalid reward escrow"));}
        }
        Ok(())
    }
}
