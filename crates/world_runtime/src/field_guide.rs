//! A reusable, read-only guide driven by work/arrival/water/contract facts, never scenario names.
//! Onboarding hints can be hidden. They neither gate normal play nor manufacture completion.
use crate::{Action, Game, objectives::Condition, targets::TargetRef, work::{BlockCode, WorkSpec, WorkStatus}};
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum GuideStage { Explore, Supplies, Approach, Ready, Labor, Paused, Blocked, Transport, Water, Contract, Debrief }
impl GuideStage {
    pub fn key(self)->&'static str{match self{Self::Explore=>"explore",Self::Supplies=>"supplies",Self::Approach=>"approach",Self::Ready=>"ready",Self::Labor=>"labor",Self::Paused=>"paused",Self::Blocked=>"blocked",Self::Transport=>"transport",Self::Water=>"water",Self::Contract=>"contract",Self::Debrief=>"debrief"}}
}
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct GuideContact {pub person:u64,pub name:String,pub occupation:String,pub at:crate::Pos}
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct GuideCue {
    pub stage:GuideStage,pub title:String,pub advice:String,pub observations:Vec<String>,
    pub anchor:Option<TargetRef>,pub suggested_action:Option<Action>,pub objective:Option<String>,
    pub contacts:Vec<GuideContact>,
}
fn wording(stage:GuideStage,zh:bool)->(String,String){
    for line in include_str!("../../../assets/guides/field-guide.tsv").lines(){
        if line.starts_with('#'){continue;}
        let fields:Vec<_>=line.split('\t').collect();
        if fields.len()==5&&fields[0]==stage.key(){return (fields[if zh{2}else{1}].into(),fields[if zh{4}else{3}].into());}
    }
    (stage.key().into(),"Inspect current world facts.".into())
}
impl Game {
    pub fn field_guide(&self,chinese:bool)->GuideCue {
        let mut cue=GuideCue{stage:GuideStage::Explore,title:String::new(),advice:String::new(),observations:Vec::new(),anchor:None,suggested_action:None,objective:None,contacts:Vec::new()};
        if let Some(o)=self.objectives.entries.iter().find(|o|o.completed_tick.is_none()) {
            cue.objective=Some(o.key.clone());
            cue.observations.push(format!("{}: {}/{}",o.title,o.progress,o.condition.target()));
            match o.condition {
                Condition::Work{spec}=>{
                    if let Some(j)=self.work.orders.values().rev().find(|j|j.spec==spec&&!j.status.terminal()) {
                        cue.anchor=Some(TargetRef::Work(j.id));
                        cue.observations.push(format!("{} {}/{} | wages reserved {} | paid {}",j.title,j.progress_ticks,j.labor_ticks,j.wage_escrow,j.wage_paid));
                        if j.status==WorkStatus::Paused {cue.stage=GuideStage::Paused;cue.suggested_action=Some(Action::ResumeWork{id:j.id});}
                        else if let Some(issue)=self.work_block(j.id){cue.stage=GuideStage::Blocked;cue.observations.push(issue.message);}
                        else{cue.stage=GuideStage::Labor;}
                    }else{
                        let preview=self.work_preview(spec);
                        cue.anchor=Some(match spec{WorkSpec::RepairRoad{road}=>TargetRef::Road(road),_=>TargetRef::Tile(preview.at)});
                        let missing:Vec<_>=preview.issues.iter().filter(|i|i.code==BlockCode::MissingMaterial).collect();
                        if !missing.is_empty(){
                            cue.stage=GuideStage::Supplies;
                            for i in &missing {if let Some(item)=i.item {cue.observations.push(format!("{}: {} {}",if chinese{"缺少"}else{"Missing"},i.missing,self.catalog.items[item as usize].name));}}
                            let market=self.economy.settlements.iter().filter(|s|missing.iter().any(|i|i.item.is_some_and(|id|s.inventory.count(id)>0)))
                                .min_by_key(|s|(s.center.distance2(self.player.position.tile()),s.id));
                            if let Some(s)=market {cue.anchor=Some(TargetRef::Market(s.id));cue.observations.push(format!("{}: {}",if chinese{"可查看库存"}else{"Inspect available stock"},s.name));}
                            else{cue.observations.push(if chinese{"没有查到有货的市场；需要采集、制作或等待真实补货。"}else{"No stocked market found. Gather, craft or await real replenishment."}.into());}
                        }else if preview.issues.iter().any(|i|i.code==BlockCode::OutOfReach){cue.stage=GuideStage::Approach;}
                        else if !preview.allowed(){cue.stage=GuideStage::Blocked;cue.observations.extend(preview.issues.into_iter().map(|i|i.message));}
                        else{cue.stage=GuideStage::Ready;cue.suggested_action=Some(Action::StartWork{spec});}
                    }
                }
                Condition::Delivery{road,to,item,..}=>{
                    cue.stage=GuideStage::Transport;
                    cue.anchor=self.economy.settlements.get(to).map(|s|TargetRef::Market(s.id));
                    if let Some(r)=self.economy.roads.iter().find(|r|r.id==road){if r.condition==0{cue.anchor=Some(TargetRef::Road(road));}}
                    let matching:Vec<_>=self.economy.caravans.iter().filter(|c|c.to==to&&c.item==item&&self.economy.roads.get(c.road).is_some_and(|r|r.id==road)).collect();
                    for c in matching.iter().take(3){cue.observations.push(format!("Shipment #{}: {} {} | {} min | {}",c.id,c.quantity,self.catalog.items[item as usize].name,c.remaining_minutes,if c.waiting{"blocked"}else{"in transit"}));}
                    if matching.is_empty(){cue.observations.push(if chinese{"当前没有匹配的在途货物；库存、需求、资金和道路会影响发货。"}else{"No matching cargo in transit. Stock, demand, funds and routes influence dispatch."}.into());}
                }
                Condition::Irrigation{at,..}=>{
                    cue.stage=GuideStage::Water;
                    if let Some(c)=self.waterworks.at_cell(&self.atlas,at){cue.anchor=Some(TargetRef::Irrigation(c.id));
                        cue.observations.push(format!("{} L transferred | last {} L | {}",c.transferred_l,c.last_transfer_l,if c.enabled{"ON"}else{"OFF"}));
                        if !c.enabled{cue.suggested_action=Some(Action::ToggleIrrigation{id:c.id});}
                    }else{cue.anchor=Some(TargetRef::Tile(at));}
                }
                Condition::Contract{id}=>{
                    cue.stage=GuideStage::Contract;
                    if let Some(card)=self.local_story(id,chinese) {cue.observations.push(card.body);}
                    cue.observations.push(if chinese{"F3 查看分批交付、缩减接单量与延期条件。"}else{"F3 shows partial deliveries, smaller commitments and extension conditions."}.into());
                    if let Some(q)=self.quests.contracts.iter().find(|q|q.id==id){cue.anchor=self.economy.settlements.get(q.town).map(|s|TargetRef::Market(s.id));}
                }
            }
            cue.observations.push(crate::interaction_protocol::goal_hint(self,o,chinese));
        }else if !self.objectives.entries.is_empty(){
            cue.stage=GuideStage::Debrief;
            for o in &self.objectives.entries{cue.observations.push(format!("{}: {}/{} | tick {:?} | {:?}",o.title,o.progress,o.condition.target(),o.completed_tick,o.evidence));}
            cue.anchor=self.objectives.entries.iter().find_map(|o|if let Condition::Delivery{to,..}=o.condition{self.economy.settlements.get(to).map(|s|TargetRef::Market(s.id))}else{None});
        }
        let town=self.scenario.as_ref().map(|s|s.supplier).or_else(||self.economy.nearest(self.player.position.tile(),256)).unwrap_or(0);
        let mut people:Vec<_>=self.society.people.iter().filter(|p|p.settlement==town&&p.hp>0&&p.adult(self.minute()/1440)).collect();
        people.sort_by_key(|p|(!["woodcutter","miller","farmer"].contains(&p.occupation.as_str()),p.position.tile().distance2(self.player.position.tile()),p.id));
        cue.contacts=people.into_iter().take(3).map(|p|GuideContact{person:p.id,name:p.name.clone(),occupation:p.occupation.clone(),at:p.position.tile()}).collect();
        (cue.title,cue.advice)=wording(cue.stage,chinese);
        cue
    }
}
