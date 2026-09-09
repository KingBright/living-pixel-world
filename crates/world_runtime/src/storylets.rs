//! Bounded, read-only narrative cards. Text selects no rewards and cannot execute game code.
use std::collections::BTreeSet;
use crate::{Game, Result, Error, quests::{Contract, ContractStatus}, promises::NeedKind};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoryStage { Offer, Promised, Partial, Fulfilled, Cancelled, Missed, Closed }
impl StoryStage {
    pub fn key(self)->&'static str {match self {
        Self::Offer=>"offer",Self::Promised=>"promised",Self::Partial=>"partial",Self::Fulfilled=>"fulfilled",
        Self::Cancelled=>"cancelled",Self::Missed=>"missed",Self::Closed=>"closed",
    }}
    pub fn for_contract(c:&Contract)->Self {match c.status {
        ContractStatus::Available|ContractStatus::Locked=>Self::Offer,
        ContractStatus::Accepted if c.terms.delivered>0=>Self::Partial,
        ContractStatus::Accepted=>Self::Promised,
        ContractStatus::Completed=>Self::Fulfilled,
        ContractStatus::Cancelled=>Self::Cancelled,
        ContractStatus::Expired if c.terms.accepted_at.is_some()||c.terms.legacy&&c.terms.paid>0=>Self::Missed,
        _=>Self::Closed,
    }}
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoryCard {pub contract:u64,pub stage:StoryStage,pub title:String,pub body:String}
const WORDS:&str=include_str!("../../../assets/stories/local-life.tsv");
const FIELDS:[&str;7]=["buyer","item","quantity","delivered","remaining","paid","deadline"];
pub fn validate_templates(source:&str)->Result<()> {
    if source.len()>65536{return Err(Error::invalid("story text budget exceeded"));}
    let mut seen=BTreeSet::new();
    for line in source.lines().filter(|l|!l.is_empty()&&!l.starts_with('#')) {
        let r:Vec<_>=line.split('\t').collect();
        if r.len()!=6||!["provision","material"].contains(&r[0])
            ||!["offer","promised","partial","fulfilled","cancelled","missed","closed"].contains(&r[1])
            ||!seen.insert((r[0],r[1]))||r[2..].iter().any(|s|s.is_empty()||s.len()>2048) {
            return Err(Error::invalid("invalid/duplicate story text row"));
        }
        for text in &r[2..] {
            let mut remaining=*text;
            while let Some(start)=remaining.find('{') {
                if remaining[..start].contains('}') {return Err(Error::invalid("unmatched story placeholder"));}
                let end=remaining[start..].find('}').ok_or_else(||Error::invalid("unclosed story placeholder"))?+start;
                if !FIELDS.contains(&&remaining[start+1..end]) {return Err(Error::invalid("unknown story placeholder"));}
                remaining=&remaining[end+1..];
            }
            if remaining.contains('}') {return Err(Error::invalid("unmatched story placeholder"));}
        }
    }
    if seen.len()!=14 {return Err(Error::invalid("local story text needs two kinds and seven stages"));}
    Ok(())
}
pub fn validate_builtin()->Result<()> {validate_templates(WORDS)}
impl Game {
    pub fn local_story(&self,id:u64,zh:bool)->Option<StoryCard> {
        let c=self.quests.find(id)?;
        let demand=c.terms.demand.and_then(|id|self.quests.life.demands.get(&id))?;
        let stage=StoryStage::for_contract(c);
        let row=WORDS.lines().filter(|l|!l.starts_with('#')).map(|l|l.split('\t').collect::<Vec<_>>())
            .find(|r|r.len()==6&&r[0]==demand.kind.key()&&r[1]==stage.key())?;
        let vals=[self.economy.settlements[c.town].name.clone(),self.catalog.items[c.item as usize].name.clone(),
            c.quantity.to_string(),c.terms.delivered.to_string(),c.remaining().to_string(),c.terms.paid.to_string(),
            c.deadline_minute.map_or(if zh{"无截止时间"}else{"none"}.into(),|m|format!("D{} {:02}:{:02}",m/1440+1,m%1440/60,m%60))];
        let fill=|text:&str|{let mut result=text.to_owned();for (key,value) in FIELDS.iter().zip(&vals){result=result.replace(&format!("{{{key}}}"),value);}result};
        Some(StoryCard{contract:id,stage,title:fill(row[if zh{3}else{2}]),body:fill(row[if zh{5}else{4}])
            +" "+&self.contract_contact_description(c,zh)})
    }
    pub fn contract_progress_text(&self,id:u64,zh:bool)->Result<String> {
        let c=self.quests.find(id).ok_or_else(||Error::invalid("unknown contract"))?;
        let item=&self.catalog.items[c.item as usize];
        let deadline=c.deadline_minute.map_or(if zh{"无"}else{"none"}.into(),|m|format!("D{} {:02}:{:02}",m/1440+1,m%1440/60,m%60));
        let mut text=if zh {format!("{} | 已交 {}/{}，剩余 {} | 已付款 {}，托管 {}，约定总价 {} | 截止 {} | 背包 {}。",item.name,c.terms.delivered,c.quantity,c.remaining(),c.terms.paid,c.escrow,c.reward,deadline,self.player.inventory.count(c.item))}
            else{format!("{} | delivered {}/{}, remaining {} | paid {}, escrow {}, agreed total {} | due {} | backpack {}.",item.name,c.terms.delivered,c.quantity,c.remaining(),c.terms.paid,c.escrow,c.reward,deadline,self.player.inventory.count(c.item))};
        for shop in self.ateliers.workshops.values().filter(|s|s.input.count(c.item)>0||s.output.count(c.item)>0).take(4) {
            text.push_str(&format!(" {} #{}: {} {}, {} {}.",if zh{"我的作坊"}else{"Owned workshop"},shop.building,
                if zh{"输入"}else{"input"},shop.input.count(c.item),if zh{"输出"}else{"output"},shop.output.count(c.item)));
        }
        for j in self.ateliers.orders.values().filter(|j|!j.stage.terminal()&&self.catalog.recipes[j.recipe as usize].outputs.iter().any(|&(i,_)|i==c.item)).take(4) {
            text.push_str(&format!(" {} #{} {} {}/{} {}.",if zh{"相关生产，尚未为此契约预留"}else{"Related production, NOT reserved for this contract"},j.id,j.stage.key(),j.completed_batches,j.batches,j.blocked));
        }
        if let Some(note)=self.quests.life.notes.iter().find(|n|n.town==c.town&&n.item==c.item) {
            text.push_str(&format!(" {} {}: {} {}, {} {} ({})。",if zh{"旧市场记录，分钟"}else{"Market report at minute"},note.minute,
                if zh{"数量"}else{"stock"},note.stock,if zh{"单价"}else{"price"},note.price,if zh{"不是实时库存，也不预留货物"}else{"not live or reserved"}));
        }
        Ok(text)
    }
    pub fn local_story_kind(&self,id:u64)->Option<NeedKind> {self.quests.find(id)?.terms.demand.and_then(|id|self.quests.life.demands.get(&id)).map(|d|d.kind)}
}
