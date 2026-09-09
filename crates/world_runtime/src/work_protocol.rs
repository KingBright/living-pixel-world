//! Structured, read-only project inspection for native tools and line-protocol clients.
use crate::{protocol::{quote, Request}, work::{WorkPreview, WorkSpec}, Action, BuildKind, Game, Pos, Error, Result};

fn number<T: std::str::FromStr>(text: &str) -> Result<T> {
    text.parse().map_err(|_| Error::invalid(format!("invalid project argument: {text}")))
}
fn job_id(game: &Game, value: &str) -> Result<u64> {
    if value == "latest" {
        game.work.orders.keys().next_back().copied().ok_or_else(|| Error::invalid("there are no work orders"))
    } else { number(value) }
}
fn build_kind(value: &str) -> Result<BuildKind> {
    Ok(match value {
        "campfire" => BuildKind::Campfire, "gate" => BuildKind::Gate, "bridge" => BuildKind::Bridge,
        "wall" => BuildKind::Wall, "farm" => BuildKind::Farm, "well" => BuildKind::Well,
        "chest" => BuildKind::Chest, _ => return Err(Error::invalid("unknown construction type")),
    })
}
pub fn spec(game: &Game, words: &[&str]) -> Result<WorkSpec> {
    Ok(match words {
        ["objective"] => game.scenario.as_ref().ok_or_else(|| Error::invalid("no configured scenario objective"))?.objective.ok_or_else(||Error::invalid("scenario has no construction objective"))?,
        ["repair", index] => WorkSpec::RepairRoad {
            road: game.economy.roads.get(number::<usize>(index)?).ok_or_else(|| Error::invalid("unknown road index"))?.id,
        },
        ["irrigation"] => WorkSpec::Irrigation { at: game.player.position.tile() },
        ["irrigation", x, y] => WorkSpec::Irrigation { at: Pos::new(number(x)?, number(y)?) },
        ["build", kind, x, y] => WorkSpec::Construct { kind: build_kind(kind)?, at: Pos::new(number(x)?, number(y)?) },
        _ => return Err(Error::invalid("expected objective, repair ROAD, irrigation [X Y], or build KIND X Y")),
    })
}
pub fn parse(game: &Game, words: &[&str]) -> Result<Option<Request>> {
    let query = || Request::Query(words.iter().map(|w| (*w).into()).collect());
    let action = match words {
        ["projects"] | ["project", _] | ["work-receipts"] | ["waterworks"] | ["scenario"] | ["logistics"] => return Ok(Some(query())),
        ["preview", rest @ ..] => { spec(game, rest)?; return Ok(Some(query())); }
        ["work", "pause", id] => Action::PauseWork { id: job_id(game, id)? },
        ["work", "resume", id] => Action::ResumeWork { id: job_id(game, id)? },
        ["work", "cancel", id] => Action::CancelWork { id: job_id(game, id)? },
        ["work", "refund", id] => Action::RefundWork { id: job_id(game, id)? },
        ["work", "release", id] => Action::ReleaseWork { id: job_id(game, id)? },
        ["work", "hire", id, npc] => Action::HireWork { id: job_id(game, id)?, npc: number(npc)? },
        ["work", rest @ ..] => Action::StartWork { spec: spec(game, rest)? },
        ["irrigation", "toggle", id] => Action::ToggleIrrigation { id: number(id)? },
        _ => return Ok(None),
    };
    Ok(Some(Request::Action(action)))
}
pub fn structured(name: &str) -> bool {
    matches!(name, "preview" | "projects" | "project" | "work-receipts" | "waterworks" | "scenario" | "logistics")
}
fn inventory_json(game: &Game, bag: &crate::types::Inventory) -> String {
    format!("[{}]", bag.stacks.iter().map(|(&id,&n)| format!(
        "{{\"item\":{},\"key\":{},\"quantity\":{}}}", id, quote(&game.catalog.items[id as usize].key), n
    )).collect::<Vec<_>>().join(","))
}
pub fn preview_json(game: &Game, p: &WorkPreview) -> String {
    let issues = p.issues.iter().map(|i| format!(
        "{{\"code\":{},\"message\":{},\"item\":{},\"missing\":{}}}", quote(&format!("{:?}", i.code)), quote(&i.message),
        i.item.map_or("null".into(), |v| v.to_string()), i.missing
    )).collect::<Vec<_>>().join(",");
    format!("{{\"observed_tick\":{},\"allowed\":{},\"title\":{},\"at\":{{\"x\":{},\"y\":{}}},\"labor_ticks\":{},\"cost\":{},\"issues\":[{}]}}",
        p.observed_tick, p.allowed(), quote(&p.title), p.at.x, p.at.y, p.labor_ticks, inventory_json(game,&p.cost), issues)
}
fn project_json(game: &Game, id: u64) -> Result<String> {
    let j = game.work.orders.get(&id).ok_or_else(|| Error::invalid("unknown work order"))?;
    let issue = game.work_block(id).map_or("null".into(), |i| format!(
        "{{\"code\":{},\"message\":{}}}", quote(&format!("{:?}",i.code)), quote(&i.message)));
    Ok(format!("{{\"id\":{},\"title\":{},\"state\":{},\"at\":{{\"x\":{},\"y\":{}}},\"progress_ticks\":{},\"labor_ticks\":{},\"manual_active\":{},\"hired_npc\":{},\"reserved\":{},\"wage_escrow\":{},\"wage_paid\":{},\"result_id\":{},\"block\":{}}}",
        j.id, quote(&j.title), quote(&format!("{:?}",j.status)), j.at.x, j.at.y, j.progress_ticks, j.labor_ticks,
        game.work.player_active==Some(j.id), j.hired_npc.map_or("null".into(),|v|v.to_string()),
        inventory_json(game,&j.reserved), j.wage_escrow, j.wage_paid, j.result_id.map_or("null".into(),|v|v.to_string()), issue))
}
pub fn query_json(game: &Game, words: &[String]) -> Result<String> {
    let v: Vec<_> = words.iter().map(String::as_str).collect();
    Ok(match v.as_slice() {
        ["preview", rest @ ..] => preview_json(game, &game.work_preview(spec(game,rest)?)),
        ["project", id] => project_json(game, job_id(game,id)?)?,
        ["projects"] => format!("{{\"open\":{},\"history\":{},\"orders\":[{}]}}", game.work.open_count(),game.work.orders.len(),
            game.work.orders.keys().rev().take(64).map(|&id|project_json(game,id)).collect::<Result<Vec<_>>>()?.join(",")),
        ["work-receipts"] => format!("[{}]", game.work.receipts.iter().rev().take(64).map(|r|format!(
            "{{\"sequence\":{},\"tick\":{},\"job\":{},\"kind\":{},\"amount\":{}}}",r.sequence,r.tick,r.job,quote(&format!("{:?}",r.kind)),r.amount)).collect::<Vec<_>>().join(",")),
        ["waterworks"] => format!("[{}]",game.waterworks.channels.values().take(64).map(|c|format!(
            "{{\"id\":{},\"origin_job\":{},\"x\":{},\"y\":{},\"enabled\":{},\"last_transfer_l\":{},\"transferred_l\":{}}}",
            c.id,c.origin_job,c.at.x,c.at.y,c.enabled,c.last_transfer_l,c.transferred_l)).collect::<Vec<_>>().join(",")),
        ["scenario"] => {
            if let Some(s) = &game.scenario {
                format!("{{\"key\":{},\"title\":{},\"briefing\":{},\"focus\":{{\"x\":{},\"y\":{}}},\"supplier\":{},\"preview\":{}}}",
                    quote(&s.key),quote(&s.title),quote(&s.briefing),s.focus.x,s.focus.y,s.supplier,s.objective.map_or("null".into(),|spec|preview_json(game,&game.work_preview(spec))))
            } else { "null".into() }
        }
        ["logistics"] => {
            let cargo = game.economy.caravans.iter().map(|c|format!(
                "{{\"id\":{},\"road_id\":{},\"from\":{},\"to\":{},\"item\":{},\"quantity\":{},\"remaining_minutes\":{},\"waiting\":{}}}",
                c.id,game.economy.roads[c.road].id,c.from,c.to,quote(&game.catalog.items[c.item as usize].key),c.quantity,c.remaining_minutes,c.waiting)).collect::<Vec<_>>().join(",");
            let deliveries=game.economy.deliveries.iter().rev().take(32).map(|d|format!(
                "{{\"caravan\":{},\"minute\":{},\"road_id\":{},\"from\":{},\"to\":{},\"item\":{},\"quantity\":{},\"payment\":{}}}",
                d.caravan,d.minute,d.road_id,d.from,d.to,quote(&game.catalog.items[d.item as usize].key),d.quantity,d.payment)).collect::<Vec<_>>().join(",");
            format!("{{\"in_transit\":[{cargo}],\"arrivals\":[{deliveries}]}}")
        }
        _ => return Err(Error::invalid("unknown work query")),
    })
}
