//! Stable command/query adapters. The same authority is used by UI, scripts and replay.
use crate::{activity::ActorRef, autonomy::Arrival, protocol::{quote, Request}, targets::TargetRef,
    types::Inventory, Action, Error, Game, Pos, Result, session::WaitFor};
fn number<T: std::str::FromStr>(s: &str) -> Result<T> {
    s.parse().map_err(|_| Error::invalid(format!("invalid number: {s}")))
}
fn worker(s: &str) -> Result<ActorRef> {
    if s == "player" { Ok(ActorRef::Player) } else { Ok(ActorRef::Person(number(s)?)) }
}
fn order_id(game: &Game, s: &str) -> Result<u64> {
    if s == "latest" { game.ateliers.orders.keys().next_back().copied().ok_or_else(|| Error::invalid("no production orders")) }
    else { number(s) }
}
pub fn structured(name: &str) -> bool { matches!(name, "route" | "workshops" | "workshop" | "production" | "production-offer") }
pub fn parse(game: &Game, words: &[&str]) -> Result<Option<Request>> {
    let request = match words {
        ["approach", "cancel"] => Request::Action(Action::StopApproach),
        ["approach", key] => Request::Action(Action::Approach {
            target: TargetRef::parse(key).ok_or_else(|| Error::invalid("approach needs a stable target key"))?, arrival: Arrival::Inspect }),
        ["approach", "gather", item, n, x, y] => Request::Action(Action::Approach {
            target: TargetRef::Tile(Pos::new(number(x)?, number(y)?)),
            arrival: Arrival::Gather { item: Some(game.catalog.item_id(item)?), quantity: number(n)? } }),
        ["approach", "resume", id] => Request::Action(Action::Approach {
            target: TargetRef::Work(number(id)?), arrival: Arrival::ResumeWork }),
        ["workshop", "rent", id, days] => Request::Action(Action::RentWorkshop { building: number(id)?, days: number(days)? }),
        ["workshop", "leave", id] => Request::Action(Action::LeaveWorkshop { building: number(id)? }),
        ["workshop", op, id, item, n] if matches!(*op, "deposit" | "take" | "collect") => Request::Action(Action::WorkshopTransfer {
            building: number(id)?, item: game.catalog.item_id(item)?, quantity: number(n)?,
            mode: match *op { "deposit" => 0, "take" => 1, _ => 2 } }),
        ["workshop", "tool", id, op] if matches!(*op, "install" | "take") => Request::Action(Action::WorkshopTool {
            building: number(id)?, install: *op == "install" }),
        ["production", "start", building, recipe, n, who] => Request::Action(Action::StartProduction {
            building: number(building)?, recipe: game.catalog.recipe_id(recipe)?, batches: number(n)?, worker: worker(who)? }),
        ["production", "pause", id] => Request::Action(Action::PauseProduction { id: order_id(game, id)?, paused: true }),
        ["production", "resume", id] => Request::Action(Action::PauseProduction { id: order_id(game, id)?, paused: false }),
        ["production", "cancel", id] => Request::Action(Action::CancelProduction { id: order_id(game, id)? }),
        ["production", "claim", id] => Request::Action(Action::ClaimProduction { id: order_id(game, id)? }),
        ["wait-approach-safe", minutes] => {
            let spec = WaitFor::Approach { max_minutes: number(minutes)? };
            crate::session::BoundedWait::begin(game, spec.clone())?;
            Request::SafeWait(spec)
        }
        ["wait-production-safe", id, minutes] => {
            let spec = WaitFor::Production { id: order_id(game, id)?, max_minutes: number(minutes)? };
            crate::session::BoundedWait::begin(game, spec.clone())?;
            Request::SafeWait(spec)
        }
        [name, ..] if structured(name) => Request::Query(words.iter().map(|s| (*s).into()).collect()),
        _ => return Ok(None),
    };
    Ok(Some(request))
}
fn inventory(game: &Game, bag: &Inventory) -> String {
    format!("[{}]", bag.stacks.iter().map(|(&id, &n)| format!("{{\"item\":{},\"key\":{},\"quantity\":{}}}",
        id, quote(&game.catalog.items[id as usize].key), n)).collect::<Vec<_>>().join(","))
}
fn order_json(game: &Game, id: u64) -> Result<String> {
    let j = game.ateliers.orders.get(&id).ok_or_else(|| Error::invalid("unknown production order"))?;
    let who = match j.worker { ActorRef::Player => "player".into(), ActorRef::Person(id) => format!("person:{id}") };
    Ok(format!(concat!("{{\"id\":{},\"building\":{},\"recipe\":{},\"worker\":{},\"stage\":{},\"paused\":{},",
        "\"completed_batches\":{},\"batches\":{},\"labor_ticks\":{},\"wages_paid\":{},\"wage_escrow\":{},",
        "\"cargo_x\":{},\"cargo_y\":{},\"reserved_claims\":{},\"cargo_inputs\":{},\"cargo_products\":{},",
        "\"tool_durability\":{},\"blocked\":{},\"recovered\":{}}}"),
        j.id, j.building, quote(&game.catalog.recipes[j.recipe as usize].key), quote(&who), quote(j.stage.key()), j.paused,
        j.completed_batches, j.batches, j.labor_ticks, j.wages_paid, j.wage_escrow, j.cargo_at.x, j.cargo_at.y,
        inventory(game, &j.reserved), inventory(game, &j.cargo_in), inventory(game, &j.cargo_out),
        j.tool.as_ref().map_or("null".into(), |t| t.durability.to_string()), quote(&j.blocked), j.recovered))
}
pub fn query(game: &Game, args: &[String]) -> Result<String> {
    let words: Vec<_> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["route"] => {
            let active = game.autonomy.approach.as_ref().map_or("null".into(), |a| format!(
                "{{\"target\":{},\"started_tick\":{},\"deadline\":{},\"replans\":{},\"remaining_waypoints\":{}}}",
                quote(&a.target.key()), a.started_tick, a.deadline, a.repaths, a.route.points.len().saturating_sub(a.route.cursor)));
            let outcome = game.autonomy.outcome.as_ref().map_or("null".into(), |o| format!("{{\"tick\":{},\"status\":{},\"message\":{}}}",
                o.tick, quote(&format!("{:?}", o.status)), quote(&o.message)));
            Ok(format!("{{\"tick\":{},\"active\":{},\"outcome\":{},\"read_only\":true}}", game.tick, active, outcome))
        }
        ["workshops"] => {
            let rows = game.economy.buildings.iter().filter(|b| b.kind == "workshop").map(|b| {
                let until = game.ateliers.workshops.get(&b.id).map_or("null".into(), |s| s.paid_until_minute.to_string());
                format!("{{\"id\":{},\"station\":{},\"town\":{},\"door_x\":{},\"door_y\":{},\"paid_until_minute\":{},\"busy\":{}}}",
                    b.id, quote(&b.station), b.settlement, b.door.x, b.door.y, until, game.ateliers.busy_building(b.id))
            }).collect::<Vec<_>>().join(",");
            Ok(format!("{{\"rent_per_game_day\":{},\"workshops\":[{}],\"read_only\":true}}", crate::atelier::RENT_PER_DAY, rows))
        }
        ["workshop", id] => {
            let id = number(id)?;
            let s = game.ateliers.workshops.get(&id).ok_or_else(|| Error::invalid("workshop is not rented"))?;
            Ok(format!("{{\"building\":{},\"recovery_x\":{},\"recovery_y\":{},\"lease_active\":{},\"paid_until_minute\":{},\"input\":{},\"available\":{},\"output\":{},\"tool_durability\":{}}}",
                id, s.last_known_door.x, s.last_known_door.y, game.minute() < s.paid_until_minute, s.paid_until_minute, inventory(game, &s.input),
                inventory(game, &game.ateliers.available_at(id)?), inventory(game, &s.output), s.tool.as_ref().map_or("null".into(), |t| t.durability.to_string())))
        }
        ["production"] => Ok(format!("{{\"tick\":{},\"orders\":[{}]}}", game.tick,
            game.ateliers.orders.keys().map(|&id| order_json(game, id)).collect::<Result<Vec<_>>>()?.join(","))),
        ["production", id] => order_json(game, order_id(game, id)?),
        ["production-offer", building, recipe, n, who] => {
            let b = number(building)?; let r = game.catalog.recipe_id(recipe)?; let n = number(n)?; let a = worker(who)?;
            match game.production_preview(b, r, n, a) {
                Ok(message) => Ok(format!("{{\"allowed\":true,\"detail\":{},\"read_only\":true}}", quote(&message))),
                Err(error) => Ok(format!("{{\"allowed\":false,\"detail\":{},\"read_only\":true}}", quote(&error.to_string()))),
            }
        }
        _ => Err(Error::invalid("invalid autonomy/workshop query arguments")),
    }
}
