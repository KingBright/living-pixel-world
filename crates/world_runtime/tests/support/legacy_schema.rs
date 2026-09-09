//! Independent legacy-field encoder used only by migration regression tests.
use world_runtime::{Game,codec::Binary,promises::{LocalLife,ContractTerms},quests::{Goal,ContractStatus}};
pub fn payload(g:&Game,version:u32)->Vec<u8>{
    assert!(version==6||version==7);
    let mut out=b"LPWSTAT\0".to_vec();version.encode(&mut out);
    macro_rules! fields {($($f:ident),*)=>{$(g.$f.encode(&mut out);)*};}
    fields!(objectives,work,waterworks);
    g.scenario.is_some().encode(&mut out);
    if let Some(s)=&g.scenario {
        s.key.encode(&mut out);s.title.encode(&mut out);s.briefing.encode(&mut out);s.source.encode(&mut out);
        s.objective.expect("only legacy work scenarios in old-format tests").encode(&mut out);s.focus.encode(&mut out);s.supplier.encode(&mut out);
    }
    fields!(settings,tick,catalog,atlas,stream,weather,ecology,economy,society);
    g.quests.contracts.len().encode(&mut out);
    for c in &g.quests.contracts {
        c.id.encode(&mut out);c.title.encode(&mut out);c.description.encode(&mut out);c.goal.encode(&mut out);
        c.town.encode(&mut out);c.target.encode(&mut out);c.target_id.encode(&mut out);c.item.encode(&mut out);
        c.quantity.encode(&mut out);c.reward.encode(&mut out);c.escrow.encode(&mut out);c.status.encode(&mut out);
        c.prerequisite.encode(&mut out);c.deadline_minute.encode(&mut out);c.authored.encode(&mut out);
    }
    g.quests.next_id.encode(&mut out);g.quests.discovered.encode(&mut out);
    fields!(player,council,structures,loot,projectiles,water,initial_coins,next_id,events,actions,next_sequence);
    if version==7 {fields!(autonomy,ateliers);}
    out
}
pub fn expected(g:&Game)->Game {
    let mut g=g.clone();g.actions.clear();g.quests.life=LocalLife::new(&g.catalog).unwrap();
    for c in &mut g.quests.contracts {
        let completed=c.status==ContractStatus::Completed;
        c.terms=ContractTerms{paid:if completed{c.reward}else{0},delivered:if completed&&matches!(c.goal,Goal::Deliver|Goal::Network){c.quantity}else{0},legacy:true,..Default::default()};
    }
    g
}
pub fn envelope(g:&Game,version:u32,generation:u64)->Vec<u8>{
    let payload=payload(g,version);let mut out=b"LPWSAVE\0".to_vec();version.encode(&mut out);generation.encode(&mut out);
    (payload.len() as u64).encode(&mut out);sim_core::checksum64(payload.iter().copied()).encode(&mut out);out.extend(payload);out
}
