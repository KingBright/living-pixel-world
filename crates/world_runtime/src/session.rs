//! Portable host time policy and bounded waits, separate from canonical world state.
//! No offline catch-up, no second simulation and no rewards for merely waiting.
use std::time::Duration;
use crate::{content::Diet, objectives::Condition, society::Intent, types::TICKS_PER_MINUTE,
    work::WorkStatus, Error, Game, Result};

pub const MAX_WAIT_MINUTES: u32 = 1440;
pub const MAX_FRAME_TICKS: u32 = 64;
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WaitFor { Minutes(u32), Objective { key: String, max_minutes: u32 }, Work { id: u64, max_minutes: u32 }, Approach { max_minutes:u32 }, Production { id:u64, max_minutes:u32 } }
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WaitStop {
    DurationElapsed, ObjectiveComplete(String), WorkComplete(u64), ApproachComplete, ProductionComplete(u64), BudgetExpired,
    Incapacitated, Damaged, CriticalHunger, ThreatNearby, Hazard, Movement,
    WorkBlocked(String), MissingTarget, WorldReplaced, Cancelled, SimulationError(String),
}
impl WaitStop {
    pub fn success(&self) -> bool { matches!(self,Self::DurationElapsed|Self::ObjectiveComplete(_)|Self::WorkComplete(_)|Self::ApproachComplete|Self::ProductionComplete(_)) }
    pub fn key(&self) -> &'static str { match self {
        Self::ApproachComplete=>"approach_complete",Self::ProductionComplete(_)=>"production_complete",
        Self::DurationElapsed=>"duration_elapsed",Self::ObjectiveComplete(_)=>"objective_complete",Self::WorkComplete(_)=>"work_complete",
        Self::BudgetExpired=>"budget_expired",Self::Incapacitated=>"incapacitated",Self::Damaged=>"damage",Self::CriticalHunger=>"critical_hunger",
        Self::ThreatNearby=>"threat_nearby",Self::Hazard=>"hazard",Self::Movement=>"movement",Self::WorkBlocked(_)=>"work_blocked",
        Self::MissingTarget=>"target_missing",Self::WorldReplaced=>"world_replaced",Self::Cancelled=>"cancelled",Self::SimulationError(_)=>"simulation_error",
    }}
    pub fn describe(&self, zh: bool) -> String {
        let tr=|en:&str,cn:&str| if zh {cn.to_owned()} else {en.to_owned()};
        match self {
            Self::ApproachComplete=>tr("Approach completed.","已到达并处理当前交互。"),
            Self::ProductionComplete(id)=>format!("{} #{id}",tr("Production physically delivered:","生产物品已实际交付：")),
            Self::DurationElapsed=>tr("Requested time elapsed.","已到达指定时间。"),
            Self::ObjectiveComplete(key)=>format!("{} {key}",tr("Observed objective:","已观察到目标结果：")),
            Self::WorkComplete(id)=>format!("{} #{id}",tr("Work complete:","工程完成：")),
            Self::BudgetExpired=>tr("Wait budget exhausted. The world remains at its current time; nothing was fabricated.","等待预算耗尽。保留已经经过的时间，不补发物资或伪造完成。"),
            Self::Incapacitated=>tr("Stopped: player incapacitated.","已停止：角色倒下。"),
            Self::Damaged=>tr("Stopped immediately after damage.","受到伤害，已立即停止等待。"),
            Self::CriticalHunger=>tr("Stopped: hunger needs attention.","已停止：需要进食。"),
            Self::ThreatNearby=>tr("Stopped: a nearby threat needs your attention.","已停止：附近存在威胁。"),
            Self::Hazard=>tr("Stopped: dangerous weather or fire.","已停止：危险天气或火灾。"),
            Self::Movement=>tr("Stop moving before waiting.","先停止移动，再开始等待。"),
            Self::WorkBlocked(reason)=>format!("{} {reason}",tr("Work cannot progress:","工程暂时无法推进：")),
            Self::MissingTarget=>tr("Stopped: target no longer exists.","已停止：目标已不存在。"),
            Self::WorldReplaced=>tr("Stopped: the world clock was replaced or rewound.","已停止：世界已重新加载或时间回退。"),
            Self::Cancelled=>tr("Wait cancelled. Elapsed world time is retained.","已取消等待，已经经过的世界时间不回退。"),
            Self::SimulationError(e)=>format!("{} {e}",tr("Simulation stopped:","模拟已停止：")),
        }
    }
}
#[derive(Debug, Clone)]
pub struct BoundedWait {
    pub for_: WaitFor, pub start_tick: u64, pub deadline_tick: u64,
    pub stop: Option<WaitStop>, pub last_tick: u64, baseline_hp: u16,
}
impl BoundedWait {
    pub fn begin(game:&Game, for_:WaitFor) -> Result<Self> {
        let minutes=match &for_ {
            WaitFor::Approach{max_minutes}=>{
                if game.autonomy.approach.is_none() {return Err(Error::invalid("start an approach before waiting"));} *max_minutes
            },
            WaitFor::Production{id,max_minutes}=>{
                if !game.ateliers.orders.contains_key(id){return Err(Error::invalid("unknown production order"));} *max_minutes
            },
            WaitFor::Minutes(n)=>*n,
            WaitFor::Objective{key,max_minutes}=>{
                if !game.objectives.entries.iter().any(|o|&o.key==key){return Err(Error::invalid("unknown wait objective"));} *max_minutes
            },
            WaitFor::Work{id,max_minutes}=>{
                if !game.work.orders.contains_key(id){return Err(Error::invalid("unknown wait work order"));} *max_minutes
            },
        };
        if !(1..=MAX_WAIT_MINUTES).contains(&minutes){return Err(Error::invalid("wait duration must be 1..=1440 game minutes"));}
        let deadline_tick=game.tick.checked_add(u64::from(minutes)*TICKS_PER_MINUTE).ok_or_else(||Error::invalid("wait deadline overflow"))?;
        let mut wait=Self{for_,start_tick:game.tick,deadline_tick,stop:None,last_tick:game.tick,baseline_hp:game.player.hp};
        wait.observe(game);
        Ok(wait)
    }
    pub fn cancel(&mut self){if self.stop.is_none(){self.stop=Some(WaitStop::Cancelled);}}
    pub fn observe(&mut self, game:&Game) -> Option<&WaitStop> {
        if self.stop.is_some(){return self.stop.as_ref();}
        let stop=if game.tick<self.last_tick {Some(WaitStop::WorldReplaced)}
            else if game.player.hp==0 {Some(WaitStop::Incapacitated)}
            else if game.player.hp<self.baseline_hp {Some(WaitStop::Damaged)}
            else if game.player.hunger>=850 {Some(WaitStop::CriticalHunger)}
            else if game.player.dx!=0||game.player.dy!=0 {Some(WaitStop::Movement)}
            else if game.atlas.index(game.player.position.tile()).is_some_and(|i|game.atlas.cells[i].fire>0)
                || game.weather.at(&game.atlas,game.player.position.tile()).kind.hazardous(){Some(WaitStop::Hazard)}
            else if threat_nearby(game){Some(WaitStop::ThreatNearby)}
            else {self.target_stop(game)};
        self.last_tick=game.tick;self.stop=stop;self.stop.as_ref()
    }
    fn target_stop(&self,game:&Game)->Option<WaitStop> {
        let mut work_id=None;
        match &self.for_ {
            WaitFor::Approach{..}=>{
                if game.autonomy.approach.is_none() {
                    return Some(match &game.autonomy.outcome {
                        Some(o) if o.status==crate::autonomy::ApproachStatus::Arrived=>WaitStop::ApproachComplete,
                        Some(o)=>WaitStop::WorkBlocked(o.message.clone()),None=>WaitStop::MissingTarget,
                    });
                }
            },
            WaitFor::Production{id,..}=>{
                let Some(j)=game.ateliers.orders.get(id) else{return Some(WaitStop::MissingTarget);};
                if j.stage==crate::atelier::ProductionStage::Completed{return Some(WaitStop::ProductionComplete(*id));}
                if j.stage.terminal()||j.paused{return Some(WaitStop::WorkBlocked(format!("{}: {}",j.stage.key(),j.blocked)));}
                // Personal schedules can recover naturally. Fatal failures and pauses never masquerade as completion.
            },
            WaitFor::Minutes(_)=>{},
            WaitFor::Objective{key,..}=>{
                let Some(o)=game.objectives.entries.iter().find(|o|&o.key==key) else{return Some(WaitStop::MissingTarget);};
                if o.completed_tick.is_some(){return Some(WaitStop::ObjectiveComplete(key.clone()));}
                if let Condition::Work{spec}=o.condition {
                    work_id=game.work.orders.values().rev().find(|j|j.spec==spec&&!j.status.terminal()).map(|j|j.id);
                    if work_id.is_none(){return Some(WaitStop::WorkBlocked("Start the work order before waiting for its completion.".into()));}
                }
            }
            WaitFor::Work{id,..}=>{
                let Some(j)=game.work.orders.get(id)else{return Some(WaitStop::MissingTarget);};
                if j.status==WorkStatus::Completed{return Some(WaitStop::WorkComplete(*id));}
                if j.status==WorkStatus::Cancelled{return Some(WaitStop::WorkBlocked("Order was cancelled.".into()));}
                work_id=Some(*id);
            }
        }
        // Also protect manual labor during a generic wait. A different worker's unrelated job is not a stop trigger.
        if let Some(id)=work_id.or(game.work.player_active) {
            if let Some(issue)=game.work_block(id){return Some(WaitStop::WorkBlocked(issue.message));}
        }
        if game.tick>=self.deadline_tick{return Some(if matches!(self.for_,WaitFor::Minutes(_)){WaitStop::DurationElapsed}else{WaitStop::BudgetExpired});}
        None
    }
    /// Bounded CPU work per invocation. Every step is the normal authority step; no time jumps.
    pub fn pump(&mut self,game:&mut Game,max_ticks:u32)->u32 {
        let mut n=0;
        self.observe(game);
        while self.stop.is_none()&&n<max_ticks.min(240) {
            if let Err(e)=game.advance(1){self.stop=Some(WaitStop::SimulationError(e.to_string()));break;}
            n+=1;self.observe(game);
        }
        n
    }
}
fn threat_nearby(game:&Game)->bool {
    game.ecology.active.values().any(|a| a.hp>0 && a.position.near(game.player.position,6)
        && game.ecology.herds.get(a.herd).and_then(|h|game.catalog.animals.get(h.species as usize)).is_some_and(|d|d.diet==Diet::Carnivore))
    || game.player.wanted>0 && game.society.people.iter().any(|p|p.hp>0&&p.intent==Intent::Guard&&p.position.near(game.player.position,8))
}

#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum PauseCause { Manual, Menu, FocusLost, Suspension, Overloaded }
impl PauseCause {
    pub fn label(self,zh:bool)->&'static str {match (self,zh) {
        (Self::Manual,false)=>"Paused by player",(Self::Manual,true)=>"玩家暂停",
        (Self::Menu,false)=>"Menu pause: close menu to continue",(Self::Menu,true)=>"菜单暂停：关闭菜单继续",
        (Self::FocusLost,false)=>"Focus lost: P resumes",(Self::FocusLost,true)=>"窗口失焦：P 恢复",
        (Self::Suspension,false)=>"Host suspended: P resumes",(Self::Suspension,true)=>"宿主停顿：P 恢复",
        (Self::Overloaded,false)=>"Simulation behind: reduce speed, P resumes",(Self::Overloaded,true)=>"模拟落后：降低速度，P 恢复",
    }}
}
#[derive(Debug,Clone)]
pub struct SessionClock {
    pub manual_pause:bool, pub pause_in_menus:bool, pub speed:u32,
    pub latch:Option<PauseCause>, pub focused:bool, pub wait:Option<BoundedWait>,
    pub last_wait:Option<(u64,WaitStop)>, debt:u128,
}
impl Default for SessionClock {
    fn default()->Self{Self{manual_pause:false,pause_in_menus:true,speed:1,latch:None,focused:true,wait:None,last_wait:None,debt:0}}
}
impl SessionClock {
    pub fn pause_reason(&self,menu:bool)->Option<PauseCause> {
        self.latch.or(if self.manual_pause{Some(PauseCause::Manual)}else if menu&&self.pause_in_menus{Some(PauseCause::Menu)}else{None})
    }
    pub fn toggle_pause(&mut self){
        if self.latch.is_some(){self.latch=None;self.manual_pause=false;}else{self.manual_pause=!self.manual_pause;}
        if self.manual_pause{self.cancel_wait();}self.debt=0;
    }
    pub fn set_focus(&mut self,focused:bool){
        self.focused=focused;
        if !focused{self.latch=Some(PauseCause::FocusLost);self.cancel_wait();self.debt=0;}
    }
    pub fn reset_after_load(&mut self){self.cancel_wait();self.last_wait=None;self.speed=1;self.manual_pause=true;self.latch=None;self.debt=0;}
    pub fn clear_debt(&mut self){self.debt=0;}
    pub fn cancel_wait(&mut self){
        if let Some(mut w)=self.wait.take(){w.cancel();self.last_wait=Some((w.last_tick,w.stop.unwrap_or(WaitStop::Cancelled)));}self.debt=0;
    }
    pub fn start_wait(&mut self,game:&Game,for_:WaitFor)->Result<()> {
        if !self.focused{return Err(Error::invalid("focus the window before starting a wait"));}
        let w=BoundedWait::begin(game,for_)?;
        self.cancel_wait();self.manual_pause=false;self.latch=None;self.last_wait=None;self.debt=0;
        if let Some(stop)=w.stop {self.last_wait=Some((game.tick,stop));self.manual_pause=true;}
        else{self.wait=Some(w);}
        Ok(())
    }
    /// Call before polling input: a lost-focus frame may not execute world commands.
    pub fn frame_budget(&mut self,elapsed:Duration,menu:bool)->u32 {
        if !self.focused||self.pause_reason(menu).is_some(){self.debt=0;return 0;}
        if elapsed>Duration::from_secs(2){self.latch=Some(PauseCause::Suspension);self.cancel_wait();return 0;}
        let speed=if self.wait.is_some(){16}else{self.speed.clamp(1,16)};
        // Rational 60 Hz accumulator: 1e9 debt units per tick, not a rounded nanosecond step.
        self.debt=self.debt.saturating_add(elapsed.as_nanos().saturating_mul(60*u128::from(speed)));
        if self.debt>3_600_000_000_000 {self.latch=Some(PauseCause::Overloaded);self.cancel_wait();return 0;}
        let budget=(self.debt/1_000_000_000).min(u128::from(MAX_FRAME_TICKS)) as u32;
        self.debt-=u128::from(budget)*1_000_000_000;budget
    }
    pub fn advance_frame(&mut self,game:&mut Game,budget:u32)->Result<u32> {
        if !self.focused || self.manual_pause || self.latch.is_some(){return Ok(0);}
        let mut advanced=0;
        for _ in 0..budget.min(MAX_FRAME_TICKS) {
            if let Some(w)=self.wait.as_mut() {
                advanced+=w.pump(game,1);
                if w.stop.is_some(){
                    let w=self.wait.take().expect("observed active wait");
                    self.last_wait=Some((game.tick,w.stop.expect("observed terminal wait")));
                    self.manual_pause=true;self.debt=0;break;
                }
            }else {game.advance(1)?;advanced+=1;}
        }
        Ok(advanced)
    }
}
