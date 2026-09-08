//! Read-only workshop controls. Previews and commands share runtime rules.
use crate::{MenuEntry, UiState, Frame, INK, PAPER, ACCENT, point};
use world_runtime::{Action, Game, activity::ActorRef, atelier::ProductionStage};
fn row(label: impl Into<String>, detail: impl Into<String>, action: Option<Action>) -> MenuEntry {
    MenuEntry { label: label.into(), detail: detail.into(), action }
}
pub(crate) fn entries(game: &Game, ui: &UiState) -> Vec<MenuEntry> {
    let Some(building) = ui.workshop else {
        return vec![row("Select a workshop building / 先选择工坊", "Q or click a building, E opens its workshop. Z reopens the selected workshop; it does not substitute the nearest building.", None)];
    };
    let Some(b) = game.economy.buildings.iter().find(|b| b.id == building) else {
        return vec![row("Building missing / 建筑已不存在", "Previously carried property remains in its production order. Select its recovery marker or use production claim ID.", None)];
    };
    let mut rows = vec![row(format!("{} #{building}", b.station),
        "Input stock, tool rack, work position and output stock are separate. Tab cycles production / deposit / retrieve pages. Rentals use prepaid game days.", None)];
    let Some(shop) = game.ateliers.workshops.get(&building) else {
        rows.push(row("Rent for one day / 租用一天", "30 copper is transferred to the settlement. Visit the door before renting. No free materials or tools are included.",
            Some(Action::RentWorkshop { building, days: 1 })));
        return rows;
    };
    rows.push(row(format!("Lease until minute {} / 租期", shop.paid_until_minute),
        "Renewal prepays another day. Expiry blocks new production, not recovery of owned property.", Some(Action::RentWorkshop { building, days: 1 })));
    match ui.workshop_page % 3 {
        0 => {
            if let Some(tool) = &shop.tool {
                rows.push(row(format!("Take tool: {} ({})", game.catalog.items[tool.item as usize].name, tool.durability),
                    "Existing durability is preserved. An active order owns the tool reservation.", Some(Action::WorkshopTool { building, install: false })));
            } else if game.player.equipment.is_some() {
                rows.push(row("Install equipped tool / 放入已装备工具", "Transfers the existing item into the rack; this does not create a new tool.", Some(Action::WorkshopTool { building, install: true })));
            }
            for j in game.ateliers.orders.values().filter(|j| j.building == building && !j.recovered) {
                let detail = format!("{} | batches {}/{} | labor {} | wages paid {} / reserved {} | {}", j.stage.key(), j.completed_batches, j.batches,
                    j.labor_ticks, j.wages_paid, j.wage_escrow, j.blocked);
                if j.stage.terminal() {
                    rows.push(row(format!("Claim order #{} / 取回", j.id), detail, Some(Action::ClaimProduction { id: j.id })));
                } else {
                    rows.push(row(format!("{} #{}", if j.paused { "Resume / 继续" } else { "Pause / 暂停" }, j.id), detail,
                        Some(Action::PauseProduction { id: j.id, paused: !j.paused })));
                    rows.push(row(format!("Cancel #{} / 取消并运回", j.id), "No rollback of completed batches. Unused inputs and produced goods are carried back; earned wages stay with the worker.",
                        Some(Action::CancelProduction { id: j.id })));
                }
            }
            if !game.ateliers.busy_building(building) {
                let candidates: Vec<_> = game.society.people.iter().filter(|p| p.settlement == b.settlement && p.hp > 0 && p.adult(game.minute()/1440))
                    .take(3).map(|p| (ActorRef::Person(p.id), p.name.clone())).collect();
                for (id, recipe) in game.catalog.recipes.iter().enumerate().filter(|(_, r)| r.station == "hand" || r.station == b.station) {
                    for (actor, name) in std::iter::once((ActorRef::Player, "Player / 亲自".into())).chain(candidates.iter().cloned()) {
                        let action = Action::StartProduction { building, recipe: id as u16, batches: 1, worker: actor };
                        let (detail, action) = match game.production_preview(building, id as u16, 1, actor) {
                            Ok(detail) => (detail, Some(action)), Err(e) => (e.to_string(), None),
                        };
                        rows.push(row(format!("{}: {} x1", name, recipe.name), detail, action));
                    }
                }
            }
            rows.push(row("Release empty workshop / 退租", "Empty input/output, recover your tool and claim all orders first. Prepaid rent is not refunded.",
                Some(Action::LeaveWorkshop { building })));
        }
        1 => {
            rows.push(row("DEPOSIT / 存入原料", "Use Tab to switch to retrieval. These are actual items from your backpack.", None));
            for (&item, &n) in &game.player.inventory.stacks {
                rows.push(row(format!("{} x{}: deposit one", game.catalog.items[item as usize].name, n), "Input store capacity is 500 kg.",
                    Some(Action::WorkshopTransfer { building, item, quantity: 1, mode: 0 })));
            }
        }
        _ => {
            rows.push(row("RETRIEVE / 取回原料或成品", "Reserved inputs cannot be withdrawn. Products exist only after actual processing and delivery.", None));
            for (bag, mode, name) in [(&shop.input, 1, "input"), (&shop.output, 2, "output")] {
                for (&item, &n) in &bag.stacks {
                    rows.push(row(format!("{} {} x{}: take one", name, game.catalog.items[item as usize].name, n), "Capacity is rechecked before either inventory changes.",
                        Some(Action::WorkshopTransfer { building, item, quantity: 1, mode })));
                }
            }
        }
    }
    rows
}
/// Cutaway only for a rented building entered by the player. Simulation remains unchanged.
pub(crate) fn cutaway(game: &Game, building: u64) -> bool {
    if !game.ateliers.workshops.contains_key(&building) { return false; }
    let Some(b) = game.economy.buildings.iter().find(|b| b.id == building) else { return false; };
    let p = game.player.position.tile();
    p.x > b.origin.x && p.x < b.origin.x + i32::from(b.width)-1 && p.y > b.origin.y && p.y < b.origin.y + i32::from(b.height)
}
pub(crate) fn floor(game: &Game, building: u64, frame: &mut Frame) {
    let Some(b) = game.economy.buildings.iter().find(|b| b.id == building) else { return; };
    let (x,y) = point(game,b.origin);
    frame.rect(x+16,y+16,(i32::from(b.width)-2)*32,(i32::from(b.height)-2)*32,0x967854);
    if let Ok((source, bench, output)) = game.workshop_positions(building) {
        for (at, label, color) in [(source,"IN",0xcab981),(bench,"WORK",0x805c44),(output,"OUT",0x8fb49b)] {
            let (x,y)=point(game,at);frame.outline(x-13,y-13,26,26,color);
            frame.rect(x-17,y-29,38,12,INK);frame.text(x-15,y-27,label,PAPER,1);
        }
    }
}
pub(crate) fn cargo_markers(game: &Game, frame: &mut Frame) {
    for j in game.ateliers.orders.values().filter(|j| j.stage==ProductionStage::Abandoned && !j.recovered && j.cargo_at.distance2(game.player.position.tile()) < 600) {
        let (x,y)=point(game,j.cargo_at);
        frame.rect(x-9,y-14,18,14,0xb89564);frame.outline(x-10,y-15,20,16,ACCENT);
        frame.text(x-18,y-30,"CACHE",PAPER,1);
    }
}
