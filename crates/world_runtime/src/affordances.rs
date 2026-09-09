//! Read-only interaction offers. Offers are observations, never authorization tokens.
//! The same gather/trade planners are called again by authoritative command execution.
use crate::{Action, Game, Pos, Error, types::*, work::{BlockCode, WorkSpec}};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReasonCode {
    Agreement, InvalidTarget, OutOfReach, InvalidQuantity, Cooldown, Exhausted, RequiredTool,
    Depleted, Protected, Capacity, PlayerFunds, MarketFunds, MissingMaterial,
    Busy, AlreadyDone, Unsafe, Budget, Incapacitated,
}
impl ReasonCode {
    pub fn key(self) -> &'static str { match self {
        Self::Agreement=>"agreement_conditions",Self::InvalidTarget=>"invalid_target", Self::OutOfReach=>"out_of_reach",
        Self::InvalidQuantity=>"invalid_quantity", Self::Cooldown=>"cooldown", Self::Exhausted=>"exhausted",
        Self::RequiredTool=>"required_tool", Self::Depleted=>"depleted", Self::Protected=>"protected",
        Self::Capacity=>"capacity", Self::PlayerFunds=>"player_funds", Self::MarketFunds=>"market_funds",
        Self::MissingMaterial=>"missing_material", Self::Busy=>"busy", Self::AlreadyDone=>"already_done",
        Self::Unsafe=>"unsafe", Self::Budget=>"budget", Self::Incapacitated=>"incapacitated",
    }}
    pub fn chinese(self) -> &'static str { match self {
        Self::Agreement=>"契约条件未满足",Self::InvalidTarget=>"目标不存在或不适用", Self::OutOfReach=>"距离过远，请靠近目标",
        Self::InvalidQuantity=>"数量超出允许范围", Self::Cooldown=>"操作冷却中，请稍后再试",
        Self::Exhausted=>"体力不足", Self::RequiredTool=>"需要装备对应工具",
        Self::Depleted=>"资源或库存不足", Self::Protected=>"当地政策禁止这项操作",
        Self::Capacity=>"背包或接收方容量不足", Self::PlayerFunds=>"你的资金不足",
        Self::MarketFunds=>"市场资金不足", Self::MissingMaterial=>"缺少材料",
        Self::Busy=>"目标被占用或执行者正忙", Self::AlreadyDone=>"已经完成，无需重复执行",
        Self::Unsafe=>"环境危险，暂时无法执行", Self::Budget=>"记录或对象预算已用尽",
        Self::Incapacitated=>"角色无法行动，请先恢复",
    }}
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleIssue {
    pub code: ReasonCode, pub message: String, pub item: Option<ItemId>, pub missing: u64,
}
impl RuleIssue {
    pub fn new(code: ReasonCode, message: impl Into<String>) -> Self { Self {code, message:message.into(), item:None, missing:0} }
    pub fn shortfall(mut self, item: Option<ItemId>, missing: u64) -> Self { self.item=item; self.missing=missing; self }
    pub fn describe(&self, chinese: bool) -> String {
        if chinese&&self.code==ReasonCode::Agreement {return format!("{}：{}",self.code.chinese(),self.message);}
        let message=if chinese {self.code.chinese()} else {&self.message};
        if self.missing>0 {format!("{message} ({}{})", if chinese {"缺少 "}else{"missing "}, self.missing)} else {message.into()}
    }
}
impl std::fmt::Display for RuleIssue {
    fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result {write!(f,"{}: {}",self.code.key(),self.message)}
}
impl From<RuleIssue> for Error { fn from(value:RuleIssue)->Self { Error::invalid(value.to_string()) } }

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InteractionPreview {
    pub observed_tick:u64, pub observed_sequence:u64, pub action:Action, pub title:String, pub at:Pos,
    pub consumes:Inventory, pub receives:Inventory, pub coins_paid:u64, pub coins_received:u64,
    pub labor_ticks:u32, pub issues:Vec<RuleIssue>,
}
impl InteractionPreview {
    pub fn allowed(&self)->bool {self.issues.is_empty()}
    pub fn detail(&self,game:&Game,chinese:bool)->String {
        let bag=|i:&Inventory| i.stacks.iter().map(|(&id,&n)|format!("{} x{n}",game.catalog.items[id as usize].key)).collect::<Vec<_>>().join(", ");
        let mut parts=vec![format!("{},{} | {} {} | {} {} | -{} / +{} {}",self.at.x,self.at.y,
            if chinese {"消耗"}else{"cost"},bag(&self.consumes),if chinese {"获得"}else{"receive"},bag(&self.receives),self.coins_paid,self.coins_received,
            if chinese {"铜币"}else{"coins"})];
        if self.labor_ticks>0 {parts.push(format!("{} {}",self.labor_ticks/TICKS_PER_MINUTE as u32,if chinese {"游戏分钟"}else{"game minutes"}));}
        for i in &self.issues {
            let item=i.item.and_then(|id|game.catalog.items.get(id as usize)).map_or("",|d|d.key.as_str());
            parts.push(format!("{} {item}",i.describe(chinese)));
        }
        if self.allowed() {parts.push(if chinese {"可以执行；提交时重新检查"}else{"Ready; conditions rechecked on submission"}.into());}
        parts.join(" | ")
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum GatherSource { Plant, Water, Mineral(crate::geology::Mineral), Product{herd:usize,day:u64} }
#[derive(Debug, Clone, Copy)]
pub(crate) struct GatherPlan { pub cell:usize, pub item:ItemId, pub count:u32, pub source:GatherSource, pub wear:bool }
impl Game {
    /// Returns None only for families not yet migrated. Never probes by cloning or mutating Game.
    pub fn interaction_preview(&self,action:Action)->Option<InteractionPreview> {
        if let Some(mut p)=self.contract_offer(action) {
            if self.actions.len()>=crate::game::MAX_ACTIONS||self.next_sequence==u64::MAX||self.next_id>u64::MAX-1_000_000||self.work.next_receipt>u64::MAX-1024 {
                p.issues.push(RuleIssue::new(ReasonCode::Budget,"checkpoint or identity budget exhausted"));
            }
            return Some(p);
        }
        let mut p=InteractionPreview {observed_tick:self.tick,observed_sequence:self.next_sequence,action,title:String::new(),at:self.player.position.tile(),
            consumes:Inventory::default(),receives:Inventory::default(),coins_paid:0,coins_received:0,labor_ticks:0,issues:Vec::new()};
        let work=match action {
            Action::StartWork{spec}=>Some(spec),Action::Build{kind,at}=>Some(WorkSpec::Construct{kind,at}),
            Action::RepairRoad{road}=>{
                if let Some(r)=self.economy.roads.get(road as usize) {Some(WorkSpec::RepairRoad{road:r.id})}
                else {p.title="Repair road".into();p.issues.push(RuleIssue::new(ReasonCode::InvalidTarget,"unknown road"));None}
            },_=>None,
        };
        if let Some(spec)=work {
            let w=self.work_preview(spec);p.title=w.title;p.at=w.at;p.consumes=w.cost;p.labor_ticks=w.labor_ticks;
            for i in w.issues {
                let code=match i.code {
                    BlockCode::InvalidTarget=>ReasonCode::InvalidTarget,BlockCode::OutOfReach=>ReasonCode::OutOfReach,
                    BlockCode::MissingMaterial=>ReasonCode::MissingMaterial,BlockCode::AlreadyDone=>ReasonCode::AlreadyDone,
                    BlockCode::Budget=>ReasonCode::Budget,BlockCode::UnsafeSite=>ReasonCode::Unsafe,
                    BlockCode::WageCapacity=>ReasonCode::Capacity,_=>ReasonCode::Busy,
                };
                p.issues.push(RuleIssue::new(code,i.message).shortfall(i.item,u64::from(i.missing)));
            }
        } else {match action {
            Action::Gather{at,item,quantity}=>{
                p.at=at;p.title="Gather".into();
                match self.gather_plan(at,item,quantity) {Ok(plan)=>{
                    p.title=format!("Gather {}",self.catalog.items[plan.item as usize].name);
                    p.receives.stacks.insert(plan.item,plan.count);
                },Err(issue)=>p.issues.push(issue)}
            }
            Action::Buy{town,item,quantity}|Action::Sell{town,item,quantity}=>{
                let buy=matches!(action,Action::Buy{..});
                p.title=format!("{} {}",if buy{"Buy"}else{"Sell"},self.catalog.items.get(item as usize).map_or("?",|d|d.name.as_str()));
                if let Some(t)=self.economy.settlements.get(town as usize) {p.at=t.center;}
                if quantity>0&&quantity<=10_000&&self.catalog.items.get(item as usize).is_some() {
                    if let Some(price)=self.economy.settlements.get(town as usize).and_then(|t|t.prices.get(&item)) {
                        let total=(if buy{u64::from(*price)}else{(u64::from(*price)*4/5).max(1)})*u64::from(quantity);
                        if buy {p.receives.stacks.insert(item,quantity);p.coins_paid=total;}
                        else {p.consumes.stacks.insert(item,quantity);p.coins_received=total;}
                    }
                }
                match self.trade_plan(town as usize,item,quantity,buy) {Ok(total)=>{
                    if buy {p.receives.stacks.insert(item,quantity);p.coins_paid=total;}
                    else {p.consumes.stacks.insert(item,quantity);p.coins_received=total;}
                },Err(issue)=>p.issues.push(issue)}
            }
            Action::RepairRoad{..}=>{},_=>return None,
        }}
        if self.player.hp==0 {p.issues.push(RuleIssue::new(ReasonCode::Incapacitated,"respawn to continue"));}
        if self.actions.len()>=crate::game::MAX_ACTIONS||self.next_sequence==u64::MAX||self.next_id>u64::MAX-1_000_000||self.work.next_receipt>u64::MAX-1024 {
            p.issues.push(RuleIssue::new(ReasonCode::Budget,"checkpoint required or identity budget exhausted"));
        }
        Some(p)
    }
    pub(crate) fn receive_issue(&self,item:ItemId,n:u32)->Option<RuleIssue> {
        let d=self.catalog.items.get(item as usize)?;
        if !self.player.inventory.can_add(item,n)||self.carried_mass().saturating_add(u64::from(n)*u64::from(d.mass_g))>self.carry_limit() {
            Some(RuleIssue::new(ReasonCode::Capacity,"backpack capacity exceeded"))
        }else{None}
    }
    pub(crate) fn gather_plan(&self,at:Pos,preferred:Option<ItemId>,quantity:u32)->std::result::Result<GatherPlan,RuleIssue> {
        use ReasonCode as C;
        let fail=|c,m|RuleIssue::new(c,m);
        let cell=self.atlas.index(at).ok_or_else(||fail(C::InvalidTarget,"outside world"))?;
        if self.player.position.tile().distance2(at)>9 {return Err(fail(C::OutOfReach,"gather target must be within three metres"));}
        if quantity==0||quantity>8 {return Err(fail(C::InvalidQuantity,"gather quantity must be 1..=8"));}
        if self.tick<self.player.gather_ready {return Err(fail(C::Cooldown,"gathering is cooling down"));}
        if self.player.stamina<5 {return Err(fail(C::Exhausted,"gather requires five stamina"));}
        if preferred.is_some_and(|i|i as usize>=self.catalog.items.len()) {return Err(fail(C::InvalidTarget,"unknown item"));}
        let equipped=|key:&str|self.player.equipment.as_ref().is_some_and(|e|e.durability>0&&self.catalog.items[e.item as usize].key==key);
        if let Some(item)=preferred {
            let key=self.catalog.items[item as usize].key.as_str();
            if ["milk","egg","wool","honey","fish"].contains(&key) {
                if key=="fish"&&!equipped("net") {return Err(fail(C::RequiredTool,"equip a net before fishing").shortfall(self.catalog.item_id("net").ok(),1));}
                let day=self.minute()/1440;
                let (herd,count)=self.ecology.product_available(&self.atlas,&self.catalog,at,item,quantity,day,true)
                    .ok_or_else(||fail(C::Depleted,"no reachable animal product is ready"))?;
                if let Some(i)=self.receive_issue(item,count) {return Err(i);}
                return Ok(GatherPlan{cell,item,count,source:GatherSource::Product{herd,day},wear:key=="fish"});
            }
        }
        let water=self.catalog.item_id("water").map_err(|_|fail(C::InvalidTarget,"catalog is missing water"))?;
        let plant=self.atlas.cells[cell].plants.iter().find_map(|p|{
            let item=self.catalog.plants[p.species as usize].harvest;let mass=u64::from(self.catalog.items[item as usize].mass_g);
            (preferred.is_none_or(|i|i==item)&&p.biomass_g>=mass).then(||(item,(p.biomass_g/mass).min(u64::from(quantity)) as u32))
        });
        let (item,count,source,wear)=if preferred==Some(water) {
            (water,self.atlas.cells[cell].surface_l.min(u64::from(quantity)) as u32,GatherSource::Water,false)
        }else if let Some((item,n))=plant {(item,n,GatherSource::Plant,false)}
        else if let Some(item)=preferred {
            let key=self.catalog.items[item as usize].key.as_str();
            let mineral=crate::geology::Mineral::from_item(key).ok_or_else(||fail(C::Depleted,"resource is not available here"))?;
            if mineral.needs_pickaxe()&&!equipped("pickaxe") {return Err(fail(C::RequiredTool,"equip a pickaxe before extracting ore").shortfall(self.catalog.item_id("pickaxe").ok(),1));}
            let mass=u64::from(self.catalog.items[item as usize].mass_g);
            (item,(self.atlas.cells[cell].geology.available(mineral)/mass).min(u64::from(quantity)) as u32,GatherSource::Mineral(mineral),mineral.needs_pickaxe())
        }else{return Err(fail(C::Depleted,"nothing is ready to gather"));};
        if self.council.forest_protection&&self.catalog.items[item as usize].key=="log"&&self.economy.nearest(at,256).is_some() {
            return Err(fail(C::Protected,"forest protection forbids local logging"));
        }
        if count==0 {return Err(fail(C::Depleted,"the resource stock is depleted"));}
        if let Some(issue)=self.receive_issue(item,count) {return Err(issue);}
        Ok(GatherPlan{cell,item,count,source,wear})
    }
    pub(crate) fn trade_plan(&self,town:usize,item:ItemId,quantity:u32,buy:bool)->std::result::Result<u64,RuleIssue> {
        if item as usize>=self.catalog.items.len() {return Err(RuleIssue::new(ReasonCode::InvalidTarget,"unknown trade item"));}
        let t=self.economy.settlements.get(town).ok_or_else(||RuleIssue::new(ReasonCode::InvalidTarget,"unknown settlement"))?;
        if self.player.position.tile().distance2(t.center)>32*32 {return Err(RuleIssue::new(ReasonCode::OutOfReach,"approach the settlement market"));}
        let total=self.economy.trade_quote(town,item,quantity,buy,&self.player.inventory,self.player.coins)?;
        if buy {if let Some(issue)=self.receive_issue(item,quantity) {return Err(issue);}}
        // Selling the last cart must not silently strand more weight than the base capacity.
        if !buy&&self.catalog.items[item as usize].key=="cart"&&self.player.inventory.count(item)==quantity {
            let mass=self.carried_mass().saturating_sub(u64::from(quantity)*u64::from(self.catalog.items[item as usize].mass_g));
            if mass>80_000 {return Err(RuleIssue::new(ReasonCode::Capacity,"unload the cart before selling it"));}
        }
        Ok(total)
    }
}
