//! Native presentation of the same affordance and job state used by the CLI.
use crate::{Frame, MenuEntry, UiState, ACCENT, INK, PAPER, point, bar};
use world_runtime::{Action, Game, work::{WorkSpec, WorkStatus}};

pub(crate) fn entries(game: &Game, ui: &UiState) -> Vec<MenuEntry> {
    let mut entries = Vec::new();
    let at = ui.inspect.filter(|p| p.distance2(game.player.position.tile()) <= 16)
        .unwrap_or(game.player.position.tile());
    let mut specs = Vec::new();
    if let Some(scenario) = &game.scenario {
        entries.push(MenuEntry { label: scenario.title.clone(), detail: scenario.briefing.clone(), action: None });
        specs.push(scenario.objective);
    }
    for r in game.economy.roads.iter().filter(|r| r.condition < 1000) {
        let spec = WorkSpec::RepairRoad { road: r.id };
        if game.work_preview(spec).at.distance2(at) <= 144 && !specs.contains(&spec) { specs.push(spec); }
    }
    let irrigation = WorkSpec::Irrigation { at };
    if !specs.contains(&irrigation) { specs.push(irrigation); }
    if let Some(kind) = ui.build { specs.push(WorkSpec::Construct { kind, at }); }
    for spec in specs {
        let p = game.work_preview(spec);
        let cost = p.cost.stacks.iter().map(|(&item,&count)| format!("{} {}/{}", game.catalog.items[item as usize].key,
            game.player.inventory.count(item), count)).collect::<Vec<_>>().join(", ");
        let problems = p.issues.iter().map(|i| i.message.as_str()).collect::<Vec<_>>().join(" ");
        entries.push(MenuEntry {
            label: format!("{} {}", if p.allowed() { "START" } else { "BLOCKED" }, p.title),
            detail: format!("{},{}. Labor {} game min. {}. {}", p.at.x, p.at.y,
                p.labor_ticks / world_runtime::work::WAGE_TICKS, cost, problems),
            action: p.allowed().then_some(Action::StartWork { spec }),
        });
    }
    for job in game.work.orders.values().rev().take(12) {
        let block = game.work_block(job.id).map_or("Ready to work.".into(), |i| i.message);
        let worker = job.hired_npc.map_or("manual".into(), |id| format!("NPC #{id}"));
        entries.push(MenuEntry {
            label: format!("#{} {:?} {}% {}", job.id, job.status, job.progress_ticks*100/job.labor_ticks.max(1), job.title),
            detail: format!("{worker}. {block} Reserved wages {}. Earned wages {}. Materials remain escrowed until completion or refund.", job.wage_escrow, job.wage_paid),
            action: if job.status.terminal() { None } else if job.status == WorkStatus::Ready
                && (job.hired_npc.is_some() || game.work.player_active == Some(job.id)) {
                Some(Action::PauseWork { id: job.id })
            } else { Some(Action::ResumeWork { id: job.id }) },
        });
        if !job.status.terminal() {
            entries.push(MenuEntry { label: format!("Cancel #{}",job.id),
                detail: "Stops work. Claim escrow near the site separately; insufficient backpack space never destroys a refund.".into(),
                action: Some(Action::CancelWork { id: job.id }) });
            if job.hired_npc.is_some() {
                entries.push(MenuEntry { label: format!("Release worker #{}",job.id),
                    detail: "Returns unearned wages. Already earned wages are not taken back.".into(),
                    action: Some(Action::ReleaseWork { id: job.id }) });
            } else {
                for person in game.society.people.iter().filter(|p| p.hp >= 25 && p.adult(game.minute()/1440)
                    && p.position.near(game.player.position,4) && !game.work.has_worker(p.id)).take(3) {
                    entries.push(MenuEntry { label: format!("Hire {} for #{}",person.name,job.id),
                        detail: "Talk within four metres. Adults keep their needs, safety, daily schedule and real pathfinding. Budget: one copper per started work-minute.".into(),
                        action: Some(Action::HireWork { id: job.id, npc: person.id }) });
                }
            }
        } else if job.refundable() {
            entries.push(MenuEntry { label: format!("Claim refund #{}",job.id),
                detail: "Approach the worksite with enough carrying capacity. Repeated claims cannot pay twice.".into(),
                action: Some(Action::RefundWork { id: job.id }) });
        }
    }
    for channel in game.waterworks.channels.values().filter(|c| c.at.distance2(at) <= 16) {
        entries.push(MenuEntry { label: format!("Irrigation #{} {}",channel.id,if channel.enabled { "ON" } else { "OFF" }),
            detail: format!("Built by work #{}. Last minute {} L; cumulative {} L. It needs surface water and unsaturated soil. Enter toggles the channel.",channel.origin_job,channel.last_transfer_l,channel.transferred_l),
            action: Some(Action::ToggleIrrigation { id: channel.id }) });
    }
    entries
}

pub(crate) fn sites(game: &Game, frame: &mut Frame) {
    let center = game.player.position.tile();
    for job in game.work.orders.values().filter(|j| !j.status.terminal() && j.at.distance2(center) < 600) {
        let (x,y) = point(game,job.at);
        frame.outline(x-15,y-15,30,30,0xcaa86b);
        frame.rect(x-17,y-24,4,26,0x8a674a);
        frame.rect(x+13,y-24,4,26,0x8a674a);
        frame.line(x-15,y-17,x+15,y-17,0xd7c49c);
        bar(frame,x-18,y-32,36,4,job.progress_ticks,job.labor_ticks,ACCENT);
    }
    for c in game.waterworks.channels.values().filter(|c| c.at.distance2(center) < 600) {
        let (x,y) = point(game,c.at);
        frame.rect(x-15,y-5,30,10,0x6c6757);
        frame.rect(x-13,y-2,26,4,if c.last_transfer_l > 0 {0x79b7bf}else{0x423e32});
        frame.rect(x-3,y-13,6,16,0xa28b68);
    }
}
pub(crate) fn progress(game: &Game, frame: &mut Frame) {
    if let Some(j) = game.work.player_active.and_then(|id| game.work.orders.get(&id)) {
        frame.rect(348,21,345,14,INK);
        bar(frame,348,25,100,5,j.progress_ticks,j.labor_ticks,ACCENT);
        frame.text(459,24,&format!("WORK #{} | V PROJECTS",j.id),PAPER,1);
    }
}
