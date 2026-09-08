//! Read-only actor activity. Neither pose sampling nor animation awards resources or labor.
use crate::{Action, Game, Pos, Position, society::Intent, work::WorkStatus};
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ActorRef { Player, Person(u64) }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivityKind { Idle, Travelling, Working, Gathering, Carrying, Talking, Resting, Eating, Learning, Sheltering, Fleeing, Guarding, Attacking, Dodging, Waiting, Incapacitated }
impl ActivityKind {
    pub fn key(self) -> &'static str { match self {
        Self::Idle=>"idle", Self::Travelling=>"travelling", Self::Working=>"working", Self::Gathering=>"gathering", Self::Carrying=>"carrying",
        Self::Talking=>"talking", Self::Resting=>"resting", Self::Eating=>"eating", Self::Learning=>"learning", Self::Sheltering=>"sheltering",
        Self::Fleeing=>"fleeing", Self::Guarding=>"guarding", Self::Attacking=>"attacking", Self::Dodging=>"dodging", Self::Waiting=>"waiting", Self::Incapacitated=>"incapacitated",
    }}
    pub fn label(self, chinese: bool) -> &'static str {
        if !chinese { return self.key(); }
        match self { Self::Idle=>"站立",Self::Travelling=>"赶路",Self::Working=>"工作",Self::Gathering=>"采集",Self::Carrying=>"携物赶路",
            Self::Talking=>"交谈",Self::Resting=>"休息",Self::Eating=>"进食",Self::Learning=>"学习",Self::Sheltering=>"避雨",
            Self::Fleeing=>"避险",Self::Guarding=>"警戒",Self::Attacking=>"攻击",Self::Dodging=>"闪避",Self::Waiting=>"等待条件",Self::Incapacitated=>"倒下" }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeldProp { None, Tool, Food, Parcel, Book }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivitySnapshot {
    pub actor: ActorRef, pub position: Position, pub facing: Pos, pub kind: ActivityKind,
    /// Desired movement is not proof of displacement. The pose sampler checks actual positions.
    pub wants_motion: bool, pub held: HeldProp, pub child: bool, pub appearance: u64,
    pub work: Option<u64>, pub progress: Option<(u32,u32)>, pub reason: String,
}
impl Game {
    pub fn actor_activity(&self, actor: ActorRef) -> Option<ActivitySnapshot> {
        match actor {
            ActorRef::Player => {
                let p = &self.player;
                let mut s = ActivitySnapshot { actor, position:p.position, facing:p.facing, kind:ActivityKind::Idle,
                    wants_motion:p.dx!=0 || p.dy!=0, held:if p.equipment.is_some(){HeldProp::Tool}else{HeldProp::None}, child:false,
                    appearance:42, work:None, progress:None, reason:String::new() };
                if p.hp==0 {s.kind=ActivityKind::Incapacitated;return Some(s);}
                if p.sleeping {s.kind=ActivityKind::Resting;return Some(s);}
                if p.dodge_until>self.tick {s.kind=ActivityKind::Dodging;return Some(s);}
                if p.swing_tick.is_some() || p.attack_ready>self.tick {s.kind=ActivityKind::Attacking;return Some(s);}
                if self.autonomy.approach.is_some() {
                    s.kind=ActivityKind::Travelling;s.wants_motion=true;s.reason="Following a collision-checked approach path.".into();return Some(s);
                }
                if let Some(j)=self.ateliers.active_for(actor) { if !j.paused {
                    project_production(j,&mut s);return Some(s);
                }}
                if s.wants_motion {s.kind=ActivityKind::Travelling;return Some(s);}
                if let Some(j) = self.work.player_active.and_then(|id| self.work.orders.get(&id)) {
                    s.work=Some(j.id);s.progress=Some((j.progress_ticks,j.labor_ticks));
                    if let Some(issue)=self.work_block(j.id) {s.kind=ActivityKind::Waiting;s.reason=issue.message;}
                    else {s.kind=ActivityKind::Working;s.reason=j.title.clone();}
                    return Some(s);
                }
                if p.gather_ready>self.tick {s.kind=ActivityKind::Gathering;return Some(s);}
                // Recent accepted commands provide brief pose feedback; a rejected command cannot animate a success.
                if let Some(a)=self.actions.iter().rev().take(32).find(|a| a.tick<=self.tick && self.tick-a.tick<60 && !matches!(a.action,Action::Move{..})) {
                    match a.action {
                        Action::Talk{..}|Action::Give{..} => s.kind=ActivityKind::Talking,
                        Action::Eat{..} => {s.kind=ActivityKind::Eating;s.held=HeldProp::Food;}
                        Action::Plant{..}|Action::UseItem{..}|Action::RepairEquipment=>s.kind=ActivityKind::Gathering,
                        _=>{}
                    }
                }
                Some(s)
            }
            ActorRef::Person(id) => {
                let p=self.society.person(id)?;
                let pos=p.position.tile();let heading=Pos::new((p.destination.x-pos.x).signum(),(p.destination.y-pos.y).signum());
                let wants_motion=pos.distance2(p.destination)>4;
                let held=if !p.inventory.stacks.is_empty(){HeldProp::Parcel}else{HeldProp::None};
                let mut s=ActivitySnapshot {actor,position:p.position,facing:heading,kind:ActivityKind::Idle,wants_motion,held,
                    child:!p.adult(self.minute()/1440),appearance:p.appearance,work:None,progress:None,reason:format!("Destination {},{}",p.destination.x,p.destination.y)};
                if p.hp==0 {s.kind=ActivityKind::Incapacitated;return Some(s);}
                if let Some(j)=self.ateliers.active_for(actor) { if !j.paused && p.intent==Intent::Work {
                    project_production(j,&mut s);return Some(s);
                }}
                let current=match p.intent {
                    Intent::Sleep=>ActivityKind::Resting,Intent::Work=>ActivityKind::Working,Intent::Eat=>ActivityKind::Eating,
                    Intent::Socialize=>ActivityKind::Talking,Intent::Trade=>ActivityKind::Talking,Intent::Shelter=>ActivityKind::Sheltering,
                    Intent::Flee=>ActivityKind::Fleeing,Intent::Guard=>ActivityKind::Guarding,Intent::Learn=>ActivityKind::Learning,
                };
                s.kind=if wants_motion && !matches!(current,ActivityKind::Fleeing|ActivityKind::Guarding) {
                    if held==HeldProp::Parcel {ActivityKind::Carrying}else{ActivityKind::Travelling}
                }else{current};
                if !wants_motion && p.intent==Intent::Learn {s.held=HeldProp::Book;}
                if let Some(j)=self.work.orders.values().find(|j|j.hired_npc==Some(id) && !j.status.terminal()) {
                    s.work=Some(j.id);s.progress=Some((j.progress_ticks,j.labor_ticks));
                    if p.intent==Intent::Work {
                        if let Some(issue)=self.work_block(j.id) {if !wants_motion{s.kind=ActivityKind::Waiting;}s.reason=issue.message;}
                        else if j.status==WorkStatus::Ready {s.kind=ActivityKind::Working;s.wants_motion=false;s.reason=j.title.clone();}
                    }else{s.reason=format!("{}; assigned work #{} is not compelling this person's schedule.",s.kind.key(),j.id);}
                }
                if self.actions.iter().rev().take(32).any(|a|a.tick<=self.tick && self.tick-a.tick<60 && matches!(a.action,Action::Talk{npc,..} if npc==id)) {
                    s.kind=ActivityKind::Talking;
                }
                Some(s)
            }
        }
    }
}

impl crate::codec::Binary for ActorRef {
    fn encode(&self, out: &mut Vec<u8>) {
        use crate::codec::Binary;
        match self { Self::Player => 0u8.encode(out), Self::Person(id) => { 1u8.encode(out); id.encode(out); } }
    }
    fn decode(r: &mut crate::codec::Reader<'_>) -> crate::Result<Self> {
        use crate::codec::Binary;
        match u8::decode(r)? { 0 => Ok(Self::Player), 1 => Ok(Self::Person(u64::decode(r)?)), _ => Err(crate::Error::invalid("invalid worker identity tag")) }
    }
}

fn project_production(j:&crate::atelier::ProductionOrder,s:&mut ActivitySnapshot) {
    use crate::atelier::ProductionStage;
    s.work=Some(j.id);s.progress=Some((j.completed_batches,j.batches));
    s.reason=format!("{} | {} | cargo physically at {},{}",j.stage.key(),j.blocked,j.cargo_at.x,j.cargo_at.y);
    s.held=if !j.cargo_in.stacks.is_empty()||!j.cargo_out.stacks.is_empty(){HeldProp::Parcel}else if j.tool.is_some(){HeldProp::Tool}else{HeldProp::None};
    s.wants_motion=j.route.as_ref().is_some_and(|r|r.cursor<r.points.len());
    s.kind=if !j.blocked.is_empty(){ActivityKind::Waiting}else if s.wants_motion {
        if s.held==HeldProp::Parcel{ActivityKind::Carrying}else{ActivityKind::Travelling}
    }else if j.stage==ProductionStage::Working{ActivityKind::Working}else{ActivityKind::Idle};
}
