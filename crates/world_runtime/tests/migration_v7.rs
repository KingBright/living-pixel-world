use world_runtime::{Action,Game,Settings,storage,targets::TargetRef,autonomy::Arrival};
#[path="support/legacy_schema.rs"]mod legacy;
fn game()->Game {Game::new(Settings{seed:42,size_m:1024,active_radius:0,sandbox:false}).unwrap()}
#[test] fn v7_full_prefix_and_active_approach_survive_conversion(){
    let mut g=game();let at=g.player.position.tile();g.command(Action::Approach{target:TargetRef::Tile(at),arrival:Arrival::Inspect}).unwrap();
    let migrated=storage::migrate_v7_snapshot(&legacy::payload(&g,7)).unwrap();assert_eq!(migrated.autonomy,g.autonomy);
    assert_eq!(migrated.checksum(),legacy::expected(&g).checksum());assert!(migrated.actions.is_empty());
}
#[test] fn v7_completed_contracts_gain_no_second_payment(){
    let mut g=game();g.command(Action::Accept{contract:1000}).unwrap();g.command(Action::Claim{contract:1000}).unwrap();
    let coins=g.player.coins;let mut m=storage::migrate_v7_snapshot(&legacy::payload(&g,7)).unwrap();
    let c=m.quests.find(1000).unwrap();assert_eq!(c.terms.paid,c.reward);assert!(c.terms.legacy);assert!(c.terms.ended_at.is_none());
    assert!(m.command(Action::Claim{contract:1000}).is_err());assert_eq!(m.player.coins,coins);
}
#[test] fn v7_accepted_escrow_remains_claimable(){
    let mut g=game();g.command(Action::Accept{contract:1000}).unwrap();
    let mut m=storage::migrate_v7_snapshot(&legacy::payload(&g,7)).unwrap();assert_eq!(m.coin_total(),g.coin_total());
    m.command(Action::Claim{contract:1000}).unwrap();m.validate().unwrap();
}
#[test] fn v7_legacy_work_scenario_decodes_an_optional_current_objective(){
    let g=Game::new_scenario(Settings{seed:42,size_m:1024,active_radius:0,sandbox:false},"dry-fields").unwrap();
    let m=storage::migrate_v7_snapshot(&legacy::payload(&g,7)).unwrap();assert_eq!(m.scenario,g.scenario);m.validate().unwrap();
}
#[test] fn v7_truncation_and_new_actions_are_rejected(){
    let mut g=game();let p=legacy::payload(&g,7);assert!(storage::migrate_v7_snapshot(&p[..p.len()-1]).is_err());
    let mut extra=p;extra.push(0);assert!(storage::migrate_v7_snapshot(&extra).is_err());
    let item=g.catalog.item_id("bread").unwrap();g.command(Action::ObserveMarket{town:0,item}).unwrap();assert!(storage::migrate_v7_snapshot(&legacy::payload(&g,7)).is_err());
}
#[test] fn normal_loader_requires_explicit_v7_conversion(){let g=game();assert!(storage::from_snapshot(&legacy::payload(&g,7)).is_err());}
#[test] fn v7_conversion_uses_new_destination_and_retains_source_bytes(){
    use std::{fs,sync::atomic::{AtomicU64,Ordering}};static N:AtomicU64=AtomicU64::new(0);
    let dir=std::env::temp_dir().join(format!("lpw-v9-migration-{}-{}",std::process::id(),N.fetch_add(1,Ordering::Relaxed)));fs::create_dir(&dir).unwrap();
    let g=game();let bytes=legacy::envelope(&g,7,10);fs::write(dir.join("source.slot0"),&bytes).unwrap();fs::write(dir.join("source.slot1"),b"bad").unwrap();
    let source=dir.join("source");let dest=dir.join("next");let result=storage::migrate_v7_save(&source,&dest).unwrap();
    assert_eq!(result.source_generation,10);assert!(result.recovered);assert_eq!(fs::read(dir.join("source.slot0")).unwrap(),bytes);
    assert_eq!(storage::load(&dest).unwrap().checksum(),legacy::expected(&g).checksum());
    assert!(storage::migrate_v7_save(&source,&dest).is_err());assert!(storage::migrate_v7_save(&source,&source).is_err());fs::remove_dir_all(dir).unwrap();
}

#[test] fn v7_rented_workshop_and_reserved_order_remain_owned_after_migration(){
    use world_runtime::{Position,activity::ActorRef};
    let mut g=game();let building=10008;let door=g.economy.buildings.iter().find(|b|b.id==building).unwrap().door;g.player.position=Position::at(door);
    let log=g.catalog.item_id("log").unwrap();let axe=g.catalog.item_id("axe").unwrap();let recipe=g.catalog.recipe_id("saw_planks").unwrap();
    g.command(Action::RentWorkshop{building,days:1}).unwrap();g.command(Action::Buy{town:0,item:log,quantity:1}).unwrap();
    g.command(Action::WorkshopTransfer{building,item:log,quantity:1,mode:0}).unwrap();g.command(Action::Equip{item:axe}).unwrap();g.command(Action::WorkshopTool{building,install:true}).unwrap();
    g.command(Action::StartProduction{building,recipe,batches:1,worker:ActorRef::Player}).unwrap();
    let m=storage::migrate_v7_snapshot(&legacy::payload(&g,7)).unwrap();assert_eq!(m.ateliers,g.ateliers);assert_eq!(m.coin_total(),g.coin_total());m.validate().unwrap();
}
