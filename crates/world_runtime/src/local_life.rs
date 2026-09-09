//! Contract transactions and their social consequences. No alternate economy or task executor.
use crate::{Action, Game, Error, Result, types::*, promises::*, quests::{Contract, ContractStatus, Goal},
    affordances::{InteractionPreview, RuleIssue, ReasonCode}};

struct SettlementPlan {
    next: Contract, bag: Inventory, stock: Inventory, coins: u64, treasury: u64,
    event: PromiseEvent, payment: u64, transferred: u32,
}
impl Game {
    fn contract_id(action: Action) -> Option<u64> {
        match action {
            Action::Accept{contract}|Action::Claim{contract}|Action::Abandon{contract}
            |Action::AcceptQuantity{contract,..}|Action::DeliverContract{contract,..}
            |Action::ExtendContract{contract} => Some(contract), _ => None,
        }
    }
    fn contract_contact(&self, c: &Contract) -> Option<u64> {
        c.terms.contact.filter(|&id| self.society.person(id).is_some_and(|p|p.hp>0&&p.settlement==c.town))
            .or_else(|| self.society.people.iter().filter(|p|p.hp>0&&p.settlement==c.town&&p.adult(self.minute()/1440))
                .min_by_key(|p|p.id).map(|p|p.id))
    }
    fn contract_plan(&self, action: Action) -> Result<SettlementPlan> {
        if self.player.hp==0 {return Err(Error::invalid("you cannot settle a contract while incapacitated"));}
        let id=Self::contract_id(action).ok_or_else(||Error::invalid("not a contract operation"))?;
        let c=self.quests.find(id).ok_or_else(||Error::invalid("unknown contract"))?;
        let town=self.economy.settlements.get(c.town).ok_or_else(||Error::invalid("buyer settlement missing"))?;
        // Cancellation is a notification, not a physical return of already delivered goods.
        if !matches!(action,Action::Abandon{..}) {self.require_town(c.town)?;}
        self.quests.life.can_record(1)?;
        let minute=self.minute();
        let mut p=SettlementPlan{next:c.clone(),bag:self.player.inventory.clone(),stock:town.inventory.clone(),
            coins:self.player.coins,treasury:town.treasury,event:PromiseEvent::Accepted,payment:0,transferred:0};
        match action {
            Action::Accept{..}|Action::AcceptQuantity{..} => {
                let amount=if let Action::AcceptQuantity{quantity,..}=action {Some(quantity)}else{None};
                p.next=self.quests.acceptance_plan(id,amount,&self.economy,minute)?;
                p.next.terms.contact=self.contract_contact(c);
                p.treasury-=p.next.escrow;
            }
            Action::DeliverContract{..}|Action::Claim{..} => {
                if c.status!=ContractStatus::Accepted||c.overdue(minute) {return Err(Error::invalid("contract is not active or its deadline has passed"));}
                if c.goal==Goal::Deliver {
                    let n=if let Action::DeliverContract{quantity,..}=action {quantity}else{c.remaining()};
                    if n==0||n>c.remaining() {return Err(Error::invalid("delivery must be 1..=remaining contracted units"));}
                    p.bag.transfer(&mut p.stock,c.item,n)?;
                    let delivered=c.terms.delivered+n;
                    let paid=cumulative_payment(c.reward,c.quantity,delivered)?;
                    p.payment=paid.checked_sub(c.terms.paid).ok_or_else(||Error::invalid("payment would regress"))?;
                    p.next.escrow=c.escrow.checked_sub(p.payment).ok_or_else(||Error::invalid("contract escrow cannot fund this delivery"))?;
                    p.coins=p.coins.checked_add(p.payment).ok_or_else(||Error::invalid("recipient wallet overflow"))?;
                    p.next.terms.delivered=delivered;p.next.terms.paid=paid;p.transferred=n;
                    p.event=if delivered==c.quantity {PromiseEvent::Completed}else{PromiseEvent::Delivery};
                } else {
                    if matches!(action,Action::DeliverContract{..}) {return Err(Error::invalid("this contract pays for a result, not partial material delivery"));}
                    let cell=self.atlas.index(c.target).ok_or_else(||Error::invalid("contract target outside world"))?;
                    let done=match c.goal {
                        Goal::Repair=>self.economy.roads.get(c.target_id as usize).is_some_and(|r|r.condition==1000),
                        Goal::Visit=>self.player.visited.contains(&cell),
                        Goal::Clean=>self.atlas.cells[cell].pollutant_g<=1000,
                        Goal::Hunt=>self.player.defeated.contains(&c.target_id)||(self.player.visited.contains(&cell)&&!self.ecology.herds.iter().any(|h|h.members.contains(&c.target_id))),
                        Goal::Relationship=>self.player.reputation>=60,
                        Goal::Network=>self.economy.roads.iter().all(|r|r.condition>0)&&p.bag.count(c.item)>=c.quantity,
                        Goal::Deliver=>false,
                    };
                    if !done {return Err(Error::invalid("the actual contract result has not been achieved"));}
                    if c.goal==Goal::Network {p.bag.transfer(&mut p.stock,c.item,c.quantity)?;p.transferred=c.quantity;p.next.terms.delivered=c.quantity;}
                    p.payment=c.escrow;p.coins=p.coins.checked_add(c.escrow).ok_or_else(||Error::invalid("recipient wallet overflow"))?;
                    p.next.terms.paid=c.reward;p.next.escrow=0;p.event=PromiseEvent::Completed;
                }
                // Delivering the last cart must not invalidate the remaining carrying capacity.
                let limit=if self.catalog.item_id("cart").ok().is_some_and(|i|p.bag.count(i)>0){300_000}else{80_000};
                if self.catalog.inventory_mass(&p.bag)+self.equipment_mass()+self.ateliers.player_cargo_mass(&self.catalog)>limit {
                    return Err(Error::invalid("unload remaining cargo before delivering the last cart"));
                }
                if p.event==PromiseEvent::Completed {p.next.status=ContractStatus::Completed;p.next.terms.ended_at=Some(minute);}
            }
            Action::Abandon{..} => {
                if c.status!=ContractStatus::Accepted {return Err(Error::invalid("only an accepted contract can be cancelled"));}
                p.treasury=p.treasury.checked_add(c.escrow).ok_or_else(||Error::invalid("buyer refund overflow"))?;
                p.next.escrow=0;p.next.terms.ended_at=Some(minute);
                if c.overdue(minute) {p.next.status=ContractStatus::Expired;p.event=PromiseEvent::Expired;}
                else {p.next.status=ContractStatus::Cancelled;p.event=PromiseEvent::Cancelled;}
            }
            Action::ExtendContract{..} => {
                if c.status!=ContractStatus::Accepted||c.overdue(minute)||c.terms.extended {return Err(Error::invalid("one extension is available only before the active deadline"));}
                let trusted=self.quests.life.standing.get(&c.town).is_some_and(|s|s.completed>0&&s.reliability>=0);
                if c.terms.delivered==0&&!trusted {return Err(Error::invalid("deliver part of this order or establish a reliable completion record before requesting an extension"));}
                let due=c.deadline_minute.ok_or_else(||Error::invalid("this contract has no deadline to extend"))?;
                p.next.deadline_minute=Some(due.checked_add(EXTENSION_MINUTES).ok_or_else(||Error::invalid("extension date overflow"))?);
                p.next.terms.extended=true;p.event=PromiseEvent::Extended;
            }
            _=>return Err(Error::invalid("not a contract operation")),
        }
        Ok(p)
    }
    fn promise_record(&self,c:&Contract,event:PromiseEvent)->Result<(LocalLife,i16)> {
        let mut life=self.quests.life.clone();life.can_record(1)?;
        let change=life.standing.entry(c.town).or_default().observe(event,c.terms.delivered,self.minute());
        life.receipts.push(PromiseReceipt{sequence:life.next_receipt,contract:c.id,town:c.town,contact:c.terms.contact,
            minute:self.minute(),event,item:c.item,delivered:c.terms.delivered,quantity:c.quantity,paid:c.terms.paid,title:c.title.clone()});
        life.next_receipt+=1;
        if life.receipts.len()>MAX_PROMISE_RECEIPTS {life.receipts.remove(0);}
        Ok((life,change))
    }
    fn apply_social_result(&mut self,c:&Contract,event:PromiseEvent,change:i16) {
        if let Some(person)=c.terms.contact.and_then(|id|self.society.person_mut(id)) {
            // Former/deceased contacts do not receive a replacement person's trust change.
            if person.hp>0&&person.settlement==c.town {
                person.player_trust=person.player_trust.saturating_add(change).clamp(-1000,1000);
                let memory=crate::society::Memory{minute:self.tick/TICKS_PER_MINUTE,kind:"promise".into(),subject:c.id,value:i64::from(change),
                    text:format!("{}: {}. Delivered {}/{}, paid {} copper.",event.key(),c.title,c.terms.delivered,c.quantity,c.terms.paid)};
                person.memories.push(memory);if person.memories.len()>32 {person.memories.remove(0);}
            }
        }
        if event==PromiseEvent::Completed {
            if change>0 {self.player.reputation=self.player.reputation.saturating_add(if c.authored{15}else{2}).min(1000);}
            self.objectives.contract_completed(c.id,self.tick);
            for other in &mut self.quests.contracts {
                if other.status==ContractStatus::Locked&&other.prerequisite==Some(c.id) {other.status=ContractStatus::Available;}
            }
        }
    }
    pub(crate) fn settle_contract(&mut self,action:Action)->Result<String> {
        let p=self.contract_plan(action)?;
        let (life,change)=self.promise_record(&p.next,p.event)?;
        // All capacity, state, funding and receipt checks above precede every write below.
        self.player.inventory=p.bag;self.player.coins=p.coins;
        self.economy.settlements[p.next.town].inventory=p.stock;
        self.economy.settlements[p.next.town].treasury=p.treasury;
        *self.quests.find_mut(p.next.id).expect("planned contract exists")=p.next.clone();
        self.quests.life=life;
        self.apply_social_result(&p.next,p.event,change);
        Ok(format!("Contract #{} {}. Delivered {}/{}; payment this operation {}, paid total {}, escrow remaining {}. Buyer keeps accepted goods.",
            p.next.id,p.event.key(),p.next.terms.delivered,p.next.quantity,p.payment,p.next.terms.paid,p.next.escrow))
    }
    pub(crate) fn update_contracts(&mut self)->Result<()> {
        let minute=self.minute();
        let missed=self.quests.update(&mut self.economy,&self.catalog,minute)?;
        for c in missed {
            let (life,change)=self.promise_record(&c,PromiseEvent::Expired)?;
            self.quests.life=life;self.apply_social_result(&c,PromiseEvent::Expired,change);
        }
        Ok(())
    }
    pub(crate) fn contract_offer(&self,action:Action)->Option<InteractionPreview> {
        let id=Self::contract_id(action)?;
        let c=self.quests.find(id);
        let mut p=InteractionPreview{observed_tick:self.tick,observed_sequence:self.next_sequence,action,
            title:c.map_or("Contract".into(),|c|c.title.clone()),at:c.and_then(|c|self.economy.settlements.get(c.town)).map_or(self.player.position.tile(),|s|s.center),
            consumes:Inventory::default(),receives:Inventory::default(),coins_paid:0,coins_received:0,labor_ticks:0,issues:Vec::new()};
        match self.contract_plan(action) {
            Ok(plan)=>{
                if plan.transferred>0 {p.consumes.stacks.insert(plan.next.item,plan.transferred);}
                p.coins_received=plan.payment;
            }
            Err(e)=>p.issues.push(RuleIssue::new(ReasonCode::Agreement,e.to_string())),
        }
        Some(p)
    }
    pub fn contract_contact_description(&self,c:&Contract,zh:bool)->String {
        let town=&self.economy.settlements[c.town];
        let contact=c.terms.contact.and_then(|id|self.society.person(id));
        if let Some(p)=contact.filter(|p|p.hp>0&&p.settlement==c.town) {
            format!("{}: {}. {} {},{}.",if zh{"接洽人"}else{"Contact"},p.name,
                if zh{"结算地点仍在原聚落公告处"}else{"Settlement desk remains at"},town.center.x,town.center.y)
        } else {
            format!("{} {},{}: {}.",town.name,town.center.x,town.center.y,
                if zh{"联系人不在本地或尚未指定；聚落仍负责付款和接收，不改变交货地点"}else{"Contact unavailable or unassigned; the settlement remains the buyer and receiver"})
        }
    }
    pub(crate) fn observe_market(&mut self,town:usize,item:ItemId,source:Option<u64>)->Result<String> {
        if item as usize>=self.catalog.items.len(){return Err(Error::invalid("unknown market item"));}
        self.require_town(town)?;
        if let Some(id)=source {
            let p=self.society.person(id).ok_or_else(||Error::invalid("unknown source person"))?;
            self.require_near(p.position.tile(),4)?;
            let s=&self.economy.settlements[town];
            if p.hp==0||p.settlement!=town||p.position.tile().distance2(s.center)>32*32 {
                return Err(Error::invalid("ask a living local person at this market; no remote inventory oracle"));
            }
        }
        let s=self.economy.settlements.get(town).ok_or_else(||Error::invalid("unknown market"))?;
        let price=*s.prices.get(&item).ok_or_else(||Error::invalid("market has no quote for this item"))?;
        let note=MarketNote{town,item,source,minute:self.minute(),stock:s.inventory.count(item),price};
        let text=format!("{}: {} stock {}, price {}, observed minute {}. This report may become stale; it reserves nothing.",
            s.name,self.catalog.items[item as usize].name,note.stock,note.price,note.minute);
        self.quests.life.note(note);Ok(text)
    }
    pub(crate) fn ask_supply(&mut self,npc:u64,item:ItemId)->Result<String> {
        let town=self.society.person(npc).ok_or_else(||Error::invalid("unknown source person"))?.settlement;
        self.observe_market(town,item,Some(npc))
    }
    pub fn promise_dialogue(&self,id:u64)->Result<String> {
        let p=self.society.person(id).ok_or_else(||Error::invalid("unknown person"))?;
        self.require_near(p.position.tile(),4)?;
        if p.hp==0{return Err(Error::invalid("this person cannot speak"));}
        let records:Vec<_>=self.quests.life.receipts.iter().rev().filter(|r|r.contact==Some(id)).take(3).map(|r|
            format!("{}: {} ({}/{}, paid {}, minute {})",r.event.key(),r.title,r.delivered,r.quantity,r.paid,r.minute)).collect();
        Ok(format!("{}: {}",p.name,if records.is_empty(){"I have no recorded agreement with you. The settlement notice board lists its own current needs.".into()}else{records.join("; ")}))
    }
    pub fn validate_local_life(&self)->Result<()> {
        let l=&self.quests.life;let minute=self.minute();
        if l.last_refresh.is_some_and(|m|m>minute)||l.demands.values().any(|d|d.observed_minute>minute)
            ||l.receipts.iter().any(|r|r.minute>minute)||l.notes.iter().any(|n|n.minute>minute)
            ||l.standing.values().any(|s|s.reward_day>minute/MINUTES_PER_DAY) {
            return Err(Error::invalid("local life observation is dated in the future"));
        }
        for c in &self.quests.contracts {
            if c.terms.accepted_at.is_some_and(|t|t>minute)||c.terms.ended_at.is_some_and(|t|t>minute)
                ||c.terms.accepted_at.zip(c.terms.ended_at).is_some_and(|(a,b)|b<a) {
                return Err(Error::invalid("invalid promise lifecycle dates"));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "local_life_tests.rs"]
mod tests;
