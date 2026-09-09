//! Exact runtime-6/7 QuestBook fields. Kept separate from current serialization.
use std::collections::BTreeSet;
use crate::{codec::{Binary, Reader}, quests::{Contract, ContractStatus, Goal, QuestBook},
    promises::{ContractTerms, LocalLife}, types::*, Error, Result};
#[derive(Debug)]
struct LegacyContract {
    id:u64,title:String,description:String,goal:Goal,town:usize,target:Pos,target_id:u64,
    item:ItemId,quantity:u32,reward:u64,escrow:u64,status:ContractStatus,
    prerequisite:Option<u64>,deadline_minute:Option<u64>,authored:bool,
}
crate::binary_struct!(LegacyContract {id,title,description,goal,town,target,target_id,item,quantity,reward,escrow,status,prerequisite,deadline_minute,authored});
impl LegacyContract {
    fn current(self)->Result<Contract> {
        if matches!(self.status,ContractStatus::Cancelled|ContractStatus::Withdrawn) {
            return Err(Error::invalid("legacy contract contains a post-v7 status"));
        }
        let complete=self.status==ContractStatus::Completed;
        let terms=ContractTerms{delivered:if complete&&matches!(self.goal,Goal::Deliver|Goal::Network){self.quantity}else{0},
            paid:if complete{self.reward}else{0},legacy:true,..Default::default()};
        Ok(Contract{id:self.id,title:self.title,description:self.description,goal:self.goal,town:self.town,target:self.target,target_id:self.target_id,
            item:self.item,quantity:self.quantity,reward:self.reward,escrow:self.escrow,status:self.status,
            prerequisite:self.prerequisite,deadline_minute:self.deadline_minute,authored:self.authored,terms})
    }
}
pub(crate) fn decode(r:&mut Reader<'_>)->Result<QuestBook> {
    let old=Vec::<LegacyContract>::decode(r)?;
    if old.len()>64 {return Err(Error::invalid("legacy contract budget exceeded"));}
    let contracts=old.into_iter().map(LegacyContract::current).collect::<Result<Vec<_>>>()?;
    Ok(QuestBook{contracts,next_id:u64::decode(r)?,discovered:BTreeSet::decode(r)?,life:LocalLife::default()})
}

#[derive(Debug)]
struct LegacyScenario {
    key:String,title:String,briefing:String,source:String,
    objective:crate::work::WorkSpec,focus:Pos,supplier:usize,
}
crate::binary_struct!(LegacyScenario {key,title,briefing,source,objective,focus,supplier});
pub(crate) fn decode_scenario(r:&mut Reader<'_>)->Result<Option<crate::scenarios::ScenarioState>> {
    Ok(Option::<LegacyScenario>::decode(r)?.map(|s|crate::scenarios::ScenarioState{
        key:s.key,title:s.title,briefing:s.briefing,source:s.source,objective:Some(s.objective),focus:s.focus,supplier:s.supplier,
    }))
}
