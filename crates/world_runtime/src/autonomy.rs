//! Explicit, cancellable player approaches. Arrival mutations use existing domain rules.
use crate::{binary_enum, binary_struct, codec::{Binary, Reader}, locomotion::{self, MotionStep, RoutePlan},
    targets::TargetRef, types::*, Action, Error, Game, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arrival {
    Inspect,
    Gather { item: Option<ItemId>, quantity: u32 },
    ResumeWork,
}
impl Binary for Arrival {
    fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Self::Inspect => 0u8.encode(out),
            Self::Gather { item, quantity } => { 1u8.encode(out); item.encode(out); quantity.encode(out); }
            Self::ResumeWork => 2u8.encode(out),
        }
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(match u8::decode(r)? {
            0 => Self::Inspect,
            1 => Self::Gather { item: Option::decode(r)?, quantity: u32::decode(r)? },
            2 => Self::ResumeWork,
            _ => return Err(Error::invalid("unknown arrival operation")),
        })
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApproachStatus { Arrived, Interrupted, Failed }
binary_enum!(ApproachStatus { Arrived = 0, Interrupted = 1, Failed = 2 });
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApproachOrder {
    pub target: TargetRef, pub arrival: Arrival, pub route: RoutePlan,
    pub started_tick: u64, pub deadline: u64, pub observed_hp: u16,
    pub repaths: u8, pub next_repath: u64, pub needs_repath: bool,
}
binary_struct!(ApproachOrder { target, arrival, route, started_tick, deadline, observed_hp, repaths, next_repath, needs_repath });
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApproachOutcome { pub target: TargetRef, pub tick: u64, pub status: ApproachStatus, pub message: String }
binary_struct!(ApproachOutcome { target, tick, status, message });
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Autonomy { pub approach: Option<ApproachOrder>, pub outcome: Option<ApproachOutcome> }
binary_struct!(Autonomy { approach, outcome });

impl Game {
    fn approach_endpoint(&self, target: TargetRef, arrival: Arrival) -> Result<(Pos, u8)> {
        let detail = self.target_details(target).ok_or_else(|| Error::invalid("selected target no longer exists"))?;
        let radius = match arrival {
            Arrival::Inspect => match target {
                TargetRef::Building(_) => 1,
                TargetRef::Market(_) => 3,
                _ => detail.interaction_radius.min(3) as u8,
            },
            Arrival::Gather { item, quantity } => {
                if !matches!(target, TargetRef::Tile(_)) || quantity == 0 || quantity > 100 {
                    return Err(Error::invalid("walk-and-gather needs a tile and 1..=100 units"));
                }
                if item.is_some_and(|id| id as usize >= self.catalog.items.len()) {
                    return Err(Error::invalid("unknown gather item"));
                }
                1
            }
            Arrival::ResumeWork => {
                if !matches!(target, TargetRef::Work(_)) { return Err(Error::invalid("resume requires a stable work target")); }
                2
            }
        };
        Ok((detail.at, radius))
    }
    pub(crate) fn start_approach(&mut self, target: TargetRef, arrival: Arrival) -> Result<String> {
        if self.player.hp == 0 || self.player.hunger >= 850 { return Err(Error::invalid("cannot approach while incapacitated or severely hungry")); }
        let (at, radius) = self.approach_endpoint(target, arrival)?;
        let route = locomotion::approach_path(&self.atlas, &self.stream, self.player.position, at, radius)?;
        let deadline = self.tick.checked_add(18_000).ok_or_else(|| Error::invalid("approach deadline overflow"))?;
        self.pause_player_work();
        self.pause_player_production();
        self.player.dx = 0; self.player.dy = 0; self.player.sleeping = false;
        self.autonomy.approach = Some(ApproachOrder { target, arrival, route, started_tick: self.tick,
            deadline, observed_hp: self.player.hp, repaths: 0, next_repath: self.tick, needs_repath: false });
        self.autonomy.outcome = None;
        Ok("Approach started. WASD or Esc interrupts. Trade still requires confirmation at arrival.".into())
    }
    pub(crate) fn interrupt_approach(&mut self, message: &str) {
        if let Some(order) = self.autonomy.approach.take() {
            self.autonomy.outcome = Some(ApproachOutcome { target: order.target, tick: self.tick,
                status: ApproachStatus::Interrupted, message: message.into() });
        }
    }
    pub(crate) fn advance_approach(&mut self) {
        let Some(mut order) = self.autonomy.approach.take() else { return; };
        let failure = if self.player.hp == 0 || self.player.hp < order.observed_hp { Some("Approach interrupted by injury.") }
            else if self.player.sleeping || self.player.hunger >= 850 { Some("Approach interrupted by rest or hunger.") }
            else if self.tick >= order.deadline { Some("Approach time budget exhausted.") }
            else if self.player.attack_ready > self.tick || self.player.dodge_until > self.tick { Some("Approach interrupted by combat.") }
            else if self.atlas.index(self.player.position.tile()).is_some_and(|i| self.atlas.cells[i].fire > 100)
                || self.weather.at(&self.atlas, self.player.position.tile()).kind.hazardous() { Some("Approach interrupted by environmental danger.") }
            else { None };
        if let Some(reason) = failure {
            self.finish_approach(order, ApproachStatus::Interrupted, reason.into()); return;
        }
        let (at, radius) = match self.approach_endpoint(order.target, order.arrival) {
            Ok(value) => value,
            Err(error) => { self.finish_approach(order, ApproachStatus::Failed, error.to_string()); return; }
        };
        if at != order.route.destination || order.needs_repath || order.route.cursor >= order.route.points.len() {
            if self.player.position.tile().distance2(at) > i64::from(radius).pow(2) || at != order.route.destination || order.needs_repath {
                if self.tick < order.next_repath { self.autonomy.approach = Some(order); return; }
                if order.repaths >= 8 {
                    self.finish_approach(order, ApproachStatus::Failed, "Moving target or obstruction exhausted the replan budget.".into()); return;
                }
                match locomotion::approach_path(&self.atlas, &self.stream, self.player.position, at, radius) {
                    Ok(route) => { order.route = route; order.needs_repath = false; order.repaths += 1; order.next_repath = self.tick + 30; }
                    Err(error) => { self.finish_approach(order, ApproachStatus::Failed, error.to_string()); return; }
                }
            }
        }
        let old = self.player.position;
        let speed = (18u32 * u32::from(self.weather.at(&self.atlas, old.tile()).kind.travel_permille()) / 1000).max(1) as u16;
        let result = locomotion::advance_route(&self.atlas, &self.stream, &mut order.route, &mut self.player.position, speed);
        if old != self.player.position {
            self.player.facing = Pos::new((self.player.position.x-old.x).signum(), (self.player.position.y-old.y).signum());
        }
        match result {
            MotionStep::Moving => self.autonomy.approach = Some(order),
            MotionStep::Obstructed => {
                // Replanning is explicitly bounded. Do not walk along an invalid route in the meantime.
                order.needs_repath = true;
                if self.tick >= order.next_repath { order.next_repath = self.tick + 30; }
                self.autonomy.approach = Some(order);
            }
            MotionStep::Arrived => {
                let response = match order.arrival {
                    Arrival::Inspect => Ok("Arrived. Open E for current options; nothing was purchased or consumed.".into()),
                    Arrival::Gather { item, quantity } => self.apply(&Action::Gather { at, item, quantity }),
                    Arrival::ResumeWork => match order.target {
                        TargetRef::Work(id) => self.apply(&Action::ResumeWork { id }),
                        _ => Err(Error::invalid("arrival work target changed")),
                    },
                };
                match response {
                    Ok(message) => self.finish_approach(order, ApproachStatus::Arrived, message),
                    Err(error) => self.finish_approach(order, ApproachStatus::Failed, format!("Arrived, but live rules rejected the operation: {error}")),
                }
            }
        }
    }
    fn finish_approach(&mut self, order: ApproachOrder, status: ApproachStatus, message: String) {
        self.player.dx = 0; self.player.dy = 0;
        self.autonomy.outcome = Some(ApproachOutcome { target: order.target, tick: self.tick, status, message });
    }
    pub(crate) fn validate_autonomy(&self) -> Result<()> {
        if let Some(order) = &self.autonomy.approach {
            if self.ateliers.active_for(crate::activity::ActorRef::Player).is_some_and(|j|!j.paused) {
                return Err(Error::invalid("player has two autonomous movement owners"));
            }
            order.route.validate(&self.atlas)?;
            if order.started_tick > self.tick || order.deadline < order.started_tick
                || order.deadline - order.started_tick != 18_000 || order.repaths > 8 || order.observed_hp > 100 {
                return Err(Error::invalid("invalid saved approach order"));
            }
            // A disappeared target is legal persistent state; the next tick reports failure.
            if let Arrival::Gather { item, quantity } = order.arrival {
                if !matches!(order.target, TargetRef::Tile(_)) || quantity == 0 || quantity > 100
                    || item.is_some_and(|i| i as usize >= self.catalog.items.len()) { return Err(Error::invalid("invalid scheduled gathering")); }
            }
            if matches!(order.arrival, Arrival::ResumeWork) && !matches!(order.target, TargetRef::Work(_)) {
                return Err(Error::invalid("invalid scheduled work target"));
            }
        }
        if self.autonomy.outcome.as_ref().is_some_and(|o| o.tick > self.tick || o.message.len() > 4096) {
            return Err(Error::invalid("invalid saved approach result"));
        }
        Ok(())
    }
}
