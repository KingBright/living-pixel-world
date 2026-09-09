//! Contracts bind authored anchors and market shortages to real state. Rewards are escrowed.
use std::collections::{BTreeMap, BTreeSet};
use crate::promises::*;
use crate::{binary_enum,binary_struct,content::Catalog,economy::Economy,terrain::Atlas,types::*,Error,Result};

#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum Goal {Deliver,Repair,Visit,Clean,Hunt,Relationship,Network}
binary_enum!(Goal {Deliver=0,Repair=1,Visit=2,Clean=3,Hunt=4,Relationship=5,Network=6});
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum ContractStatus {Locked,Available,Accepted,Completed,Expired,Cancelled,Withdrawn}
binary_enum!(ContractStatus {Locked=0,Available=1,Accepted=2,Completed=3,Expired=4,Cancelled=5,Withdrawn=6});
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct Contract {
    pub id:u64,pub title:String,pub description:String,pub goal:Goal,pub town:usize,pub target:Pos,
    pub target_id:u64,pub item:ItemId,pub quantity:u32,pub reward:u64,pub escrow:u64,pub status:ContractStatus,
    pub prerequisite:Option<u64>,pub deadline_minute:Option<u64>,pub authored:bool,
    pub terms:ContractTerms,
}
binary_struct!(Contract {id,title,description,goal,town,target,target_id,item,quantity,reward,escrow,status,prerequisite,deadline_minute,authored,terms});
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct QuestBook {pub contracts:Vec<Contract>,pub next_id:u64,pub discovered:BTreeSet<usize>,pub life:LocalLife}
binary_struct!(QuestBook {contracts,next_id,discovered,life});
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
                prerequisite:if anchor.prerequisite==0 {None}else{Some(999+u64::from(anchor.prerequisite))},deadline_minute:None,authored:true,terms:ContractTerms::default()});
        }
        Ok(Self {contracts,next_id:10_000,discovered:BTreeSet::new(),life:LocalLife::new(catalog)?})
    }
    pub fn find(&self,id:u64)->Option<&Contract> {self.contracts.iter().find(|c|c.id==id)}
    pub fn find_mut(&mut self,id:u64)->Option<&mut Contract> {self.contracts.iter_mut().find(|c|c.id==id)}
    /// A live plan, not a reservation. The authoritative adapter calls this again on submission.
    pub fn acceptance_plan(&self,id:u64,amount:Option<u32>,economy:&Economy,minute:u64)->Result<Contract> {
        let mut c=self.find(id).ok_or_else(||Error::invalid("unknown contract"))?.clone();
        if c.status!=ContractStatus::Available && !(c.authored&&c.status==ContractStatus::Cancelled) {
            return Err(Error::invalid("contract is not available"));
        }
        if c.deadline_minute.is_some_and(|d|minute>d) {return Err(Error::invalid("notice has expired"));}
        if let Some(n)=amount {
            if c.authored||c.goal!=Goal::Deliver||c.terms.accepted_at.is_some()||n==0||n>c.quantity {
                return Err(Error::invalid("reduced commitment needs a new procurement notice and 1..=offered units"));
            }
            c.reward=cumulative_payment(c.reward,c.quantity,n)?;c.quantity=n;
        }
        let funding=c.reward.checked_sub(c.terms.paid).ok_or_else(||Error::invalid("invalid contract payments"))?;
        let town=economy.settlements.get(c.town).ok_or_else(||Error::invalid("issuer settlement missing"))?;
        if funding==0||town.treasury<funding {return Err(Error::invalid("issuer cannot fund the remaining reward"));}
        if let Some(duration)=c.terms.duration_minutes {
            c.deadline_minute=Some(minute.checked_add(duration).ok_or_else(||Error::invalid("contract deadline overflow"))?);
        }
        c.terms.accepted_at=Some(minute);c.terms.ended_at=None;
        c.escrow=funding;c.status=ContractStatus::Accepted;
        self.life.can_record(1)?;
        Ok(c)
    }
    /// Expiries settle only unspent escrow. Completed delivery and payment are never undone.
    pub fn update(&mut self,economy:&mut Economy,catalog:&Catalog,minute:u64)->Result<Vec<Contract>> {
        let complete:BTreeSet<_>=self.contracts.iter().filter(|c|c.status==ContractStatus::Completed).map(|c|c.id).collect();
        let mut refunds=BTreeMap::<usize,u128>::new();
        let expiring:Vec<_>=self.contracts.iter().filter(|c|matches!(c.status,ContractStatus::Available|ContractStatus::Accepted)
            &&c.deadline_minute.is_some_and(|d|minute>d)).map(|c|c.id).collect();
        let active_count=expiring.iter().filter(|&&id|self.find(id).is_some_and(|c|c.status==ContractStatus::Accepted)).count();
        self.life.can_record(active_count)?;
        for &id in &expiring {let c=self.find(id).expect("known expiry");*refunds.entry(c.town).or_default()+=u128::from(c.escrow);}
        for (&town,&sum) in &refunds {
            if u128::from(economy.settlements[town].treasury)+sum>u128::from(u64::MAX) {return Err(Error::invalid("expiry refund treasury overflow"));}
        }
        for (town,sum) in refunds {economy.settlements[town].treasury+=sum as u64;}
        let mut missed=Vec::new();
        for c in &mut self.contracts {
            if c.status==ContractStatus::Locked&&c.prerequisite.is_none_or(|id|complete.contains(&id)) {c.status=ContractStatus::Available;}
            if expiring.contains(&c.id) {
                let promised=c.status==ContractStatus::Accepted;
                c.escrow=0;c.status=ContractStatus::Expired;c.terms.ended_at=Some(minute);
                if promised {missed.push(c.clone());}
            }
        }
        self.refresh_demands(economy,catalog,minute)?;
        Ok(missed)
    }
    /// Observation uses owned stock and physically dispatched, unblocked inbound shipments.
    /// Accepted commitments are separate from stock and never pay themselves on external arrival.
    pub fn refresh_demands(&mut self,economy:&Economy,catalog:&Catalog,minute:u64)->Result<()> {
        if self.life.last_refresh==Some(minute) {return Ok(());}
        let rules=self.life.rules.clone();
        for (town,s) in economy.settlements.iter().enumerate() {
            for rule in &rules {
                let id=s.id.checked_mul(65536).and_then(|n|n.checked_add(u64::from(rule.item)))
                    .ok_or_else(||Error::invalid("demand identity overflow"))?;
                if !self.life.demands.contains_key(&id)&&self.life.demands.len()>=MAX_DEMANDS {return Err(Error::invalid("demand capacity exhausted"));}
                let desired=(u64::from(rule.base_stock)+(u64::from(s.population)*u64::from(rule.per_person_permille)).div_ceil(1000)).min(10000) as u32;
                let stock=s.inventory.count(rule.item);
                let inbound=economy.caravans.iter().filter(|c|c.to==town&&c.item==rule.item&&!c.waiting&&u64::from(c.remaining_minutes)<=rule.duration_minutes)
                    .map(|c|u64::from(c.quantity)).sum::<u64>().min(u64::from(u32::MAX)) as u32;
                let promised=self.contracts.iter().filter(|c|c.terms.demand==Some(id)&&c.status==ContractStatus::Accepted)
                    .map(|c|u64::from(c.remaining())).sum::<u64>().min(u64::from(u32::MAX)) as u32;
                let uncovered=desired.saturating_sub(stock).saturating_sub(inbound).saturating_sub(promised);
                let next=self.life.demands.get(&id).map_or(0,|d|d.next_notice_minute);
                // Only unsigned notices may be withdrawn when outside supply solves a shortage.
                if desired.saturating_sub(stock).saturating_sub(inbound)==0 {
                    for c in self.contracts.iter_mut().filter(|c|c.terms.demand==Some(id)&&c.status==ContractStatus::Available) {
                        c.status=ContractStatus::Withdrawn;c.terms.ended_at=Some(minute);
                    }
                }
                let busy=self.contracts.iter().any(|c|c.terms.demand==Some(id)&&matches!(c.status,ContractStatus::Available|ContractStatus::Accepted));
                let mut demand=Demand{id,town,item:rule.item,kind:rule.kind,desired,stock,inbound,promised,uncovered,observed_minute:minute,next_notice_minute:next};
                if uncovered>0&&!busy&&minute>=next&&self.contracts.len()<MAX_CONTRACTS {
                    let quantity=uncovered.min(rule.max_order);
                    let market=*s.prices.get(&rule.item).ok_or_else(||Error::invalid("missing procurement price"))?;
                    let unit=(u64::from(market)*u64::from(rule.premium_permille)).div_ceil(1000).max(1);
                    let reward=unit.checked_mul(u64::from(quantity)).ok_or_else(||Error::invalid("procurement quote overflow"))?;
                    if s.treasury>=reward {
                        let next_id=self.next_id.checked_add(1).ok_or_else(||Error::invalid("contract identity exhausted"))?;
                        let deadline=minute.checked_add(MINUTES_PER_DAY).ok_or_else(||Error::invalid("notice expiry overflow"))?;
                        self.contracts.push(Contract{id:self.next_id,title:format!("{}: {}",s.name,rule.title),
                            description:format!("{} units of {}. Buy, produce or hire production. Payment is fixed when accepted; deliveries may be split. The settlement is the buyer.",quantity,catalog.items[rule.item as usize].name),
                            goal:Goal::Deliver,town,target:s.center,target_id:0,item:rule.item,quantity,reward,escrow:0,status:ContractStatus::Available,
                            prerequisite:None,deadline_minute:Some(deadline),authored:false,
                            terms:ContractTerms{demand:Some(id),duration_minutes:Some(rule.duration_minutes),..Default::default()}});
                        self.next_id=next_id;demand.next_notice_minute=deadline;
                    }
                }
                self.life.demands.insert(id,demand);
            }
        }
        self.life.last_refresh=Some(minute);Ok(())
    }
    pub fn coin_total(&self)->u64 {self.contracts.iter().map(|c|c.escrow).sum()}
    pub fn validate(&self,atlas:&Atlas,economy:&Economy,catalog:&Catalog)->Result<()> {
        if self.contracts.len()>MAX_CONTRACTS||self.life.demands.len()>MAX_DEMANDS
            ||self.life.receipts.len()>MAX_PROMISE_RECEIPTS||self.life.notes.len()>MAX_MARKET_NOTES {return Err(Error::invalid("local life budget exceeded"));}
        DemandRule::validate_all(&self.life.rules,catalog)?;
        let ids:BTreeSet<_>=self.contracts.iter().map(|c|c.id).collect();
        if ids.len()!=self.contracts.len() {return Err(Error::invalid("duplicate contract"));}
        for c in &self.contracts {
            if c.town>=economy.settlements.len()||c.item as usize>=catalog.items.len()||atlas.index(c.target).is_none()||c.quantity==0
                ||c.prerequisite.is_some_and(|i|!ids.contains(&i))||c.id>=self.next_id||c.terms.delivered>c.quantity||c.terms.paid>c.reward
                ||c.terms.duration_minutes.is_some_and(|d|d==0||d>7*MINUTES_PER_DAY)
                ||c.terms.demand.is_some_and(|id|!self.life.demands.get(&id).is_some_and(|d|d.item==c.item&&d.town==c.town)) {
                return Err(Error::invalid("invalid contract target, terms or reference"));
            }
            if c.reward==0||c.terms.extended&&c.deadline_minute.is_none()
                ||!c.terms.legacy&&c.status==ContractStatus::Accepted&&c.terms.accepted_at.is_none()
                ||!c.terms.legacy&&matches!(c.status,ContractStatus::Completed|ContractStatus::Cancelled|ContractStatus::Expired|ContractStatus::Withdrawn)&&c.terms.ended_at.is_none()
                ||matches!(c.status,ContractStatus::Locked|ContractStatus::Available|ContractStatus::Withdrawn)&&(!c.terms.legacy&&c.terms.accepted_at.is_some()||c.terms.delivered>0||c.terms.paid>0) {
                return Err(Error::invalid("contract lifecycle and settlement fields disagree"));
            }
            if c.goal==Goal::Deliver && c.terms.paid!=cumulative_payment(c.reward,c.quantity,c.terms.delivered)? {
                return Err(Error::invalid("partial delivery payment differs from fixed cumulative quote"));
            }
            if c.status==ContractStatus::Accepted&&c.escrow!=c.reward-c.terms.paid||c.status!=ContractStatus::Accepted&&c.escrow!=0 {
                return Err(Error::invalid("invalid remaining reward escrow"));
            }
            if c.status==ContractStatus::Completed&&(c.terms.paid!=c.reward||c.goal==Goal::Deliver&&c.terms.delivered!=c.quantity) {
                return Err(Error::invalid("completed contract lacks full settlement"));
            }
        }
        for (&id,d) in &self.life.demands {
            if id!=d.id||d.town>=economy.settlements.len()||d.item as usize>=catalog.items.len()
                ||d.uncovered!=d.desired.saturating_sub(d.stock).saturating_sub(d.inbound).saturating_sub(d.promised) {
                return Err(Error::invalid("invalid demand observation"));
            }
        }
        for (&town,s) in &self.life.standing {
            if town>=economy.settlements.len()||!(-100..=100).contains(&s.reliability)||s.reward_today>16 {return Err(Error::invalid("invalid local standing"));}
        }
        for (i,r) in self.life.receipts.iter().enumerate() {
            if r.sequence>=self.life.next_receipt||r.town>=economy.settlements.len()||r.item as usize>=catalog.items.len()
                ||r.quantity==0||r.delivered>r.quantity||r.title.len()>512||i>0&&self.life.receipts[i-1].sequence>=r.sequence {
                return Err(Error::invalid("invalid promise receipt"));
            }
        }
        let mut note_keys=BTreeSet::new();
        for n in &self.life.notes {
            if n.town>=economy.settlements.len()||n.item as usize>=catalog.items.len()||!note_keys.insert((n.town,n.item)) {
                return Err(Error::invalid("invalid market knowledge"));
            }
        }
        Ok(())
    }
}
impl Contract {
    pub fn remaining(&self)->u32 {self.quantity.saturating_sub(self.terms.delivered)}
    pub fn overdue(&self,minute:u64)->bool {self.deadline_minute.is_some_and(|d|minute>d)}
    pub fn can_accept(&self)->bool {self.status==ContractStatus::Available||self.authored&&self.status==ContractStatus::Cancelled}
}
