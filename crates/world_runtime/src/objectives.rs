//! Persistent observations of domain facts. Objectives never create goods, rain or rewards.
use std::collections::BTreeSet;
use crate::{codec::{Binary,Reader}, economy::DeliveryReceipt, work::WorkSpec, types::*, Game, Error, Result};
pub const MAX_OBJECTIVES:usize=128;

#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum Condition {
    Work{spec:WorkSpec}, Delivery{road:u64,to:usize,item:ItemId,quantity:u64},
    Irrigation{at:Pos,litres:u64}, Contract{id:u64},
}
impl Condition {
    pub fn target(self)->u64 {match self {Self::Delivery{quantity,..}=>quantity,Self::Irrigation{litres,..}=>litres,_=>1}}
    pub fn kind(self)->&'static str {match self {Self::Work{..}=>"work",Self::Delivery{..}=>"delivery",Self::Irrigation{..}=>"irrigation",Self::Contract{..}=>"contract"}}
}
impl Binary for Condition {
    fn encode(&self,o:&mut Vec<u8>) {match self {
        Self::Work{spec}=>{0u8.encode(o);spec.encode(o);}
        Self::Delivery{road,to,item,quantity}=>{1u8.encode(o);road.encode(o);to.encode(o);item.encode(o);quantity.encode(o);}
        Self::Irrigation{at,litres}=>{2u8.encode(o);at.encode(o);litres.encode(o);}
        Self::Contract{id}=>{3u8.encode(o);id.encode(o);}
    }}
    fn decode(r:&mut Reader<'_>)->Result<Self> {Ok(match u8::decode(r)? {
        0=>Self::Work{spec:WorkSpec::decode(r)?},
        1=>Self::Delivery{road:u64::decode(r)?,to:usize::decode(r)?,item:u16::decode(r)?,quantity:u64::decode(r)?},
        2=>Self::Irrigation{at:Pos::decode(r)?,litres:u64::decode(r)?},
        3=>Self::Contract{id:u64::decode(r)?},_=>return Err(Error::invalid("unknown objective condition")),
    })}
}
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum Evidence {
    Work{job:u64,result:u64}, Delivery{sequence:u64,caravan:u64}, Irrigation{channel:u64,total_l:u64}, Contract{id:u64},
}
impl Binary for Evidence {
    fn encode(&self,o:&mut Vec<u8>) {match self {
        Self::Work{job,result}=>{0u8.encode(o);job.encode(o);result.encode(o);}
        Self::Delivery{sequence,caravan}=>{1u8.encode(o);sequence.encode(o);caravan.encode(o);}
        Self::Irrigation{channel,total_l}=>{2u8.encode(o);channel.encode(o);total_l.encode(o);}
        Self::Contract{id}=>{3u8.encode(o);id.encode(o);}
    }}
    fn decode(r:&mut Reader<'_>)->Result<Self> {Ok(match u8::decode(r)? {
        0=>Self::Work{job:u64::decode(r)?,result:u64::decode(r)?},1=>Self::Delivery{sequence:u64::decode(r)?,caravan:u64::decode(r)?},
        2=>Self::Irrigation{channel:u64::decode(r)?,total_l:u64::decode(r)?},3=>Self::Contract{id:u64::decode(r)?},
        _=>return Err(Error::invalid("unknown objective evidence")),
    })}
}
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct Objective {
    pub key:String,pub title:String,pub condition:Condition,pub created_tick:u64,
    pub baseline:u64,pub progress:u64,pub completed_tick:Option<u64>,pub evidence:Option<Evidence>,
}
crate::binary_struct!(Objective{key,title,condition,created_tick,baseline,progress,completed_tick,evidence});
impl Objective {
    fn observe(&mut self,progress:u64,evidence:Evidence,tick:u64) {
        if self.completed_tick.is_some()||tick<self.created_tick||progress<=self.progress {return;}
        self.progress=progress.min(self.condition.target());self.evidence=Some(evidence);
        if self.progress==self.condition.target() {self.completed_tick=Some(tick);}
    }
}
#[derive(Debug,Clone,Default,PartialEq,Eq)]
pub struct ObjectiveBook {pub entries:Vec<Objective>,pub delivery_cursor:u64}
crate::binary_struct!(ObjectiveBook{entries,delivery_cursor});
impl ObjectiveBook {
    pub fn all_complete(&self)->bool {!self.entries.is_empty()&&self.entries.iter().all(|o|o.completed_tick.is_some())}
    /// Registration belongs to fresh world/content setup, not a player reward-generating command.
    pub fn add(&mut self,key:&str,title:&str,condition:Condition,tick:u64,baseline:u64)->Result<()> {
        if self.entries.len()>=MAX_OBJECTIVES||key.is_empty()||key.len()>64||title.is_empty()||title.len()>256
            ||!key.chars().all(|c|c.is_ascii_lowercase()||c.is_ascii_digit()||c=='-')
            ||self.entries.iter().any(|o|o.key==key)||condition.target()==0||condition.target()>1_000_000_000 {
            return Err(Error::invalid("invalid or duplicate objective definition"));
        }
        self.entries.push(Objective{key:key.into(),title:title.into(),condition,created_tick:tick,baseline,progress:0,completed_tick:None,evidence:None});Ok(())
    }
    pub(crate) fn work_completed(&mut self,spec:WorkSpec,job:u64,result:u64,tick:u64) {
        for o in &mut self.entries {if o.condition==(Condition::Work{spec}) {o.observe(1,Evidence::Work{job,result},tick);}}
    }
    pub(crate) fn contract_completed(&mut self,id:u64,tick:u64) {
        for o in &mut self.entries {if o.condition==(Condition::Contract{id}) {o.observe(1,Evidence::Contract{id},tick);}}
    }
    /// Called with newly committed arrivals before any bounded display-history eviction matters.
    /// Sequence is assigned at arrival, not dispatch, so travel times cannot reorder this stream.
    pub(crate) fn delivered(&mut self,d:&DeliveryReceipt,tick:u64) {
        if d.sequence<self.delivery_cursor {return;}
        self.delivery_cursor=d.sequence.saturating_add(1);
        for o in &mut self.entries {
            if let Condition::Delivery{road,to,item,..}=o.condition {
                if road==d.road_id&&to==d.to&&item==d.item {
                    o.observe(o.progress.saturating_add(u64::from(d.quantity)),Evidence::Delivery{sequence:d.sequence,caravan:d.caravan},tick);
                }
            }
        }
    }
    pub(crate) fn irrigated(&mut self,channels:&crate::waterworks::Waterworks,atlas:&crate::terrain::Atlas,tick:u64) {
        for o in &mut self.entries {
            if let Condition::Irrigation{at,..}=o.condition {
                if let Some(c)=channels.at_cell(atlas,at) {
                    o.observe(c.transferred_l.saturating_sub(o.baseline),Evidence::Irrigation{channel:c.id,total_l:c.transferred_l},tick);
                }
            }
        }
    }
    pub fn validate(&self,g:&Game)->Result<()> {
        if self.entries.len()>MAX_OBJECTIVES||self.delivery_cursor>g.economy.next_delivery {return Err(Error::invalid("objective budget or cursor invalid"));}
        let mut keys=BTreeSet::new();
        for o in &self.entries {
            if o.key.is_empty()||o.key.len()>64||!o.key.chars().all(|c|c.is_ascii_lowercase()||c.is_ascii_digit()||c=='-')||!keys.insert(&o.key)
                ||o.title.is_empty()||o.title.len()>256||o.created_tick>g.tick||o.condition.target()==0||o.condition.target()>1_000_000_000
                ||(!matches!(o.condition,Condition::Irrigation{..})&&o.baseline!=0)||o.progress>o.condition.target()||o.completed_tick.is_some_and(|t|t<o.created_tick||t>g.tick)
                ||(o.completed_tick.is_some()!=(o.progress==o.condition.target()))||(o.evidence.is_some()!=(o.progress>0)) {
                return Err(Error::invalid("invalid persistent objective state"));
            }
            match o.condition {
                Condition::Work{spec}=>match spec {
                    WorkSpec::RepairRoad{road} if !g.economy.roads.iter().any(|r|r.id==road)=>return Err(Error::invalid("objective road missing")),
                    WorkSpec::Construct{at,..}|WorkSpec::Irrigation{at} if g.atlas.index(at).is_none()=>return Err(Error::invalid("objective outside world")),_=>{},
                },
                Condition::Delivery{road,to,item,..}=>{
                    if to>=g.economy.settlements.len()||item as usize>=g.catalog.items.len()||!g.economy.roads.iter().any(|r|r.id==road&&(r.to==to||r.from==to)) {return Err(Error::invalid("invalid delivery objective"));}
                }
                Condition::Irrigation{at,..} if g.atlas.index(at).is_none()=>return Err(Error::invalid("irrigation objective outside world")),
                Condition::Contract{id} if g.quests.find(id).is_none()=>return Err(Error::invalid("contract objective missing")),_=>{},
            }
            if let Some(e)=o.evidence {
                let valid=match (o.condition,e) {
                    (Condition::Work{spec},Evidence::Work{job,result})=>g.work.orders.get(&job).is_some_and(|j|j.spec==spec&&j.status==crate::work::WorkStatus::Completed&&j.result_id==Some(result)),
                    (Condition::Delivery{..},Evidence::Delivery{sequence,caravan})=>sequence<self.delivery_cursor&&caravan<g.economy.next_caravan,
                    (Condition::Irrigation{at,..},Evidence::Irrigation{channel,total_l})=>g.waterworks.channels.get(&channel).is_some_and(|c|g.atlas.index(c.at)==g.atlas.index(at)&&c.transferred_l>=total_l&&total_l.saturating_sub(o.baseline)>=o.progress),
                    (Condition::Contract{id},Evidence::Contract{id:other})=>id==other&&g.quests.find(id).is_some_and(|q|q.status==crate::quests::ContractStatus::Completed),_=>false,
                };
                if !valid {return Err(Error::invalid("objective evidence does not match its domain fact"));}
            }
        }Ok(())
    }
}

#[cfg(test)] mod tests {
    use super::*;
    fn book()->ObjectiveBook {let mut b=ObjectiveBook::default();b.add("arrival","Receive goods",Condition::Delivery{road:7,to:1,item:2,quantity:3},100,0).unwrap();b}
    fn receipt(sequence:u64,quantity:u32)->DeliveryReceipt {DeliveryReceipt{sequence,caravan:sequence+1,minute:1,road_id:7,from:0,to:1,item:2,quantity,payment:quantity as u64}}
    #[test] fn duplicate_delivery_does_not_double_count() {let mut b=book();let d=receipt(0,1);b.delivered(&d,120);b.delivered(&d,120);assert_eq!(b.entries[0].progress,1);}
    #[test] fn destination_item_and_road_must_all_match() {let mut b=book();for i in 0..3 {let mut d=receipt(i,1);match i{0=>d.to=0,1=>d.item=3,_=>d.road_id=8}b.delivered(&d,120);}assert_eq!(b.entries[0].progress,0);assert_eq!(b.delivery_cursor,3);}
    #[test] fn completion_is_monotonic_and_target_is_capped() {let mut b=book();b.delivered(&receipt(0,9),120);b.delivered(&receipt(1,1),240);assert_eq!(b.entries[0].progress,3);assert_eq!(b.entries[0].completed_tick,Some(120));assert_eq!(b.entries[0].evidence,Some(Evidence::Delivery{sequence:0,caravan:1}));}
    #[test] fn pre_registration_fact_is_not_counted() {let mut b=book();b.delivered(&receipt(0,1),99);assert_eq!(b.entries[0].progress,0);}
    #[test] fn condition_and_evidence_tags_roundtrip() {
        let values=[Condition::Work{spec:WorkSpec::Irrigation{at:Pos::new(1,2)}},Condition::Delivery{road:7,to:1,item:2,quantity:3},Condition::Irrigation{at:Pos::new(1,2),litres:55},Condition::Contract{id:88}];
        for value in values {let mut bytes=Vec::new();value.encode(&mut bytes);let mut r=Reader::new(&bytes).unwrap();assert_eq!(value,Condition::decode(&mut r).unwrap());r.finish().unwrap();}
        for value in [Evidence::Work{job:1,result:2},Evidence::Delivery{sequence:2,caravan:3},Evidence::Irrigation{channel:3,total_l:99},Evidence::Contract{id:8}] {let mut bytes=Vec::new();value.encode(&mut bytes);let mut r=Reader::new(&bytes).unwrap();assert_eq!(value,Evidence::decode(&mut r).unwrap());r.finish().unwrap();}
    }
}
