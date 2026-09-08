//! V0.8 executable regression specifications. These declarations are not passing test results.
//! Controlled fixtures keep weather calm and raise a small dry workshop pad explicitly.
//! Natural-world scripts in examples/ do not perform any of these fixture edits.
use std::sync::OnceLock;
use world_runtime::{Action, Game, Pos, Position, Settings};
use world_runtime::{activity::ActorRef, atelier::ProductionStage, autonomy::{Arrival, ApproachStatus},
    codec::Binary, session::{BoundedWait, WaitFor, WaitStop}, storage::{self, ReplayBudget, ReplayTape},
    streaming::TileEdit, targets::TargetRef, weather::WeatherKind};

const SHOP:u64=10008;
fn world()->Game {
    static BASE:OnceLock<Game>=OnceLock::new();
    BASE.get_or_init(|| {
        let mut g=Game::new(Settings{seed:42,size_m:1024,active_radius:0,sandbox:false}).unwrap();
        let b=g.economy.buildings.iter().find(|b|b.id==SHOP).unwrap().clone();
        g.player.position=Position::at(b.door);g.stream.ensure(&mut g.atlas,b.door).unwrap();
        for y in b.origin.y-2..b.origin.y+9 {for x in b.origin.x-2..b.origin.x+10 {
            let at=Pos::new(x,y);let flags=g.stream.tile(&g.atlas,at).flags;
            g.stream.edit(&g.atlas,at,TileEdit{elevation_dm:Some(2000),flags}).unwrap();
            if let Some(tile)=g.stream.active.tile_mut(world_model::TileCoord::new(i64::from(x),i64::from(y))){tile.water_mm=0;}
        }}
        g.stream.sync_totals(&mut g.atlas);g.water.initial_l=g.atlas.total_water();
        for c in &mut g.atlas.cells {c.fire=0;c.base_temperature=180;c.climate_moisture=200;}
        for w in &mut g.weather.cells {w.kind=WeatherKind::Clear;w.temperature=180;w.humidity=200;w.cloud=0;}
        g.ecology.active.clear();g.player.invulnerable_until=g.tick+100_000;
        g.validate().unwrap();g
    }).clone()
}
fn item(g:&Game,key:&str)->u16{g.catalog.item_id(key).unwrap()}
fn setup()->Game {
    let mut g=world();let log=item(&g,"log");let axe=item(&g,"axe");
    g.command(Action::RentWorkshop{building:SHOP,days:1}).unwrap();
    g.command(Action::Buy{town:0,item:log,quantity:2}).unwrap();
    g.command(Action::WorkshopTransfer{building:SHOP,item:log,quantity:2,mode:0}).unwrap();
    g.command(Action::Equip{item:axe}).unwrap();g.command(Action::WorkshopTool{building:SHOP,install:true}).unwrap();
    g.validate().unwrap();g
}
fn start(g:&mut Game,batches:u32,worker:ActorRef)->u64 {
    let recipe=g.catalog.recipe_id("saw_planks").unwrap();
    g.command(Action::StartProduction{building:SHOP,recipe,batches,worker}).unwrap();
    *g.ateliers.orders.keys().next_back().unwrap()
}
fn advance_until(g:&mut Game,id:u64,budget:u64,stop:impl Fn(&world_runtime::atelier::ProductionOrder)->bool) {
    for _ in 0..budget {if stop(&g.ateliers.orders[&id]) {return;}g.advance(1).unwrap();}
    assert!(stop(&g.ateliers.orders[&id]),"order did not reach condition: {:?}",g.ateliers.orders[&id]);
}
fn worker(g:&Game)->u64 {
    g.society.people.iter().find(|p|p.settlement==0&&p.adult(g.minute()/1440)&&p.hp>=20&&p.player_trust>=-20).unwrap().id
}
#[test] fn rental_is_a_real_currency_transfer_without_starter_goods() {
    let mut g=world();let money=g.coin_total();let coins=g.player.coins;let treasury=g.economy.settlements[0].treasury;
    g.command(Action::RentWorkshop{building:SHOP,days:1}).unwrap();
    assert_eq!(g.player.coins,coins-30);assert_eq!(g.economy.settlements[0].treasury,treasury+30);
    assert!(g.ateliers.workshops[&SHOP].input.stacks.is_empty());assert!(g.ateliers.workshops[&SHOP].tool.is_none());
    assert_eq!(g.coin_total(),money);g.validate().unwrap();
}
#[test] fn invalid_rental_and_unowned_storage_do_not_mutate() {
    let mut g=world();let before=g.checksum();let log=item(&g,"log");
    assert!(g.command(Action::RentWorkshop{building:SHOP,days:0}).is_err());
    assert!(g.command(Action::WorkshopTransfer{building:SHOP,item:log,quantity:1,mode:0}).is_err());assert_eq!(g.checksum(),before);
}
#[test] fn production_offer_is_read_only_and_stale_offer_has_no_authority() {
    let mut g=setup();let recipe=g.catalog.recipe_id("saw_planks").unwrap();let before=g.checksum();
    assert!(g.production_preview(SHOP,recipe,2,ActorRef::Player).is_ok());assert_eq!(g.checksum(),before);
    let log=item(&g,"log");g.command(Action::WorkshopTransfer{building:SHOP,item:log,quantity:1,mode:1}).unwrap();
    let expected=g.checksum();assert!(g.command(Action::StartProduction{building:SHOP,recipe,batches:2,worker:ActorRef::Player}).is_err());assert_eq!(g.checksum(),expected);
}
#[test] fn reservations_leave_goods_in_source_and_prevent_withdrawal() {
    let mut g=setup();let log=item(&g,"log");let id=start(&mut g,2,ActorRef::Player);
    assert_eq!(g.ateliers.workshops[&SHOP].input.count(log),2);assert_eq!(g.ateliers.orders[&id].reserved.count(log),2);
    assert_eq!(g.ateliers.available_at(SHOP).unwrap().count(log),0);assert!(!g.ateliers.orders[&id].has_cargo());
    let before=g.checksum();assert!(g.command(Action::WorkshopTransfer{building:SHOP,item:log,quantity:1,mode:1}).is_err());assert_eq!(g.checksum(),before);
}
#[test] fn work_slot_is_exclusive_even_for_a_different_worker() {
    let mut g=setup();start(&mut g,1,ActorRef::Player);let npc=worker(&g);let r=g.catalog.recipe_id("saw_planks").unwrap();
    let before=g.checksum();assert!(g.command(Action::StartProduction{building:SHOP,recipe:r,batches:1,worker:ActorRef::Person(npc)}).is_err());assert_eq!(g.checksum(),before);
}
#[test] fn cancellation_before_pickup_releases_claims_not_duplicate_goods() {
    let mut g=setup();let log=item(&g,"log");let id=start(&mut g,2,ActorRef::Player);
    g.command(Action::CancelProduction{id}).unwrap();assert_eq!(g.ateliers.orders[&id].stage,ProductionStage::Cancelled);
    assert_eq!(g.ateliers.available_at(SHOP).unwrap().count(log),2);assert!(!g.ateliers.orders[&id].has_cargo());g.validate().unwrap();
    g.command(Action::ClaimProduction{id}).unwrap();let before=g.checksum();assert!(g.command(Action::ClaimProduction{id}).is_err());assert_eq!(g.checksum(),before);
}
#[test] fn reserved_tool_cannot_be_removed_and_wear_is_preserved() {
    let mut g=setup();g.ateliers.workshops.get_mut(&SHOP).unwrap().tool.as_mut().unwrap().durability=7;
    start(&mut g,1,ActorRef::Player);let before=g.checksum();
    assert!(g.command(Action::WorkshopTool{building:SHOP,install:false}).is_err());assert_eq!(g.checksum(),before);
}
#[test] fn tool_with_insufficient_durability_rejects_order_without_cost() {
    let mut g=setup();g.ateliers.workshops.get_mut(&SHOP).unwrap().tool.as_mut().unwrap().durability=1;
    let r=g.catalog.recipe_id("saw_planks").unwrap();let before=g.checksum();
    assert!(g.command(Action::StartProduction{building:SHOP,recipe:r,batches:2,worker:ActorRef::Player}).is_err());assert_eq!(g.checksum(),before);
}
#[test] fn pickup_requires_actual_arrival_and_moves_inventory_once() {
    let mut g=setup();let log=item(&g,"log");let id=start(&mut g,2,ActorRef::Player);let begin=g.player.position;
    g.advance(1).unwrap();assert!(g.ateliers.orders[&id].cargo_in.stacks.is_empty());
    assert!(g.player.position.x.abs_diff(begin.x)+g.player.position.y.abs_diff(begin.y)<=14);
    advance_until(&mut g,id,1000,|j|j.stage==ProductionStage::ToBench);
    assert_eq!(g.ateliers.orders[&id].cargo_in.count(log),2);assert_eq!(g.ateliers.workshops[&SHOP].input.count(log),0);
    assert!(g.ateliers.orders[&id].reserved.stacks.is_empty());assert!(g.ateliers.workshops[&SHOP].tool.is_none());g.validate().unwrap();
}
#[test] fn direct_movement_pauses_carried_production_without_returning_it_remotely() {
    let mut g=setup();let id=start(&mut g,1,ActorRef::Player);advance_until(&mut g,id,1000,|j|j.stage==ProductionStage::ToBench);
    let cargo=g.ateliers.orders[&id].cargo_in.clone();g.command(Action::Move{dx:1,dy:0}).unwrap();g.advance(2).unwrap();
    assert!(g.ateliers.orders[&id].paused);assert_eq!(g.ateliers.orders[&id].cargo_in,cargo);
    assert_eq!(g.ateliers.orders[&id].cargo_at,g.player.position.tile());assert_eq!(g.ateliers.orders[&id].labor_ticks,0);
}
#[test] fn injury_requires_explicit_resume_and_keeps_property() {
    let mut g=setup();let id=start(&mut g,1,ActorRef::Player);advance_until(&mut g,id,1000,|j|j.stage==ProductionStage::ToBench);
    let bag=g.ateliers.orders[&id].cargo_in.clone();g.player.hp-=1;g.advance(1).unwrap();assert!(g.ateliers.orders[&id].paused);
    assert_eq!(g.ateliers.orders[&id].cargo_in,bag);g.command(Action::PauseProduction{id,paused:false}).unwrap();assert!(!g.ateliers.orders[&id].paused);
}
#[test] fn partial_cancellation_preserves_completed_goods_and_returns_only_unused_inputs() {
    let mut g=setup();let plank=item(&g,"plank");let log=item(&g,"log");let id=start(&mut g,2,ActorRef::Player);
    let initial_tool=g.ateliers.workshops[&SHOP].tool.as_ref().unwrap().durability;
    advance_until(&mut g,id,5000,|j|j.completed_batches==1);
    assert_eq!(g.ateliers.orders[&id].cargo_out.count(plank),3);assert_eq!(g.ateliers.orders[&id].cargo_in.count(log),1);
    g.command(Action::CancelProduction{id}).unwrap();let before=g.checksum();assert!(g.command(Action::CancelProduction{id}).is_err());assert_eq!(g.checksum(),before);
    advance_until(&mut g,id,1500,|j|j.stage==ProductionStage::ReturnProducts);
    assert_eq!(g.ateliers.workshops[&SHOP].input.count(log),1);assert_eq!(g.ateliers.workshops[&SHOP].output.count(plank),0);
    let before=g.checksum();assert!(g.command(Action::CancelProduction{id}).is_err());assert_eq!(g.checksum(),before);
    g.validate().unwrap();advance_until(&mut g,id,1500,|j|j.stage==ProductionStage::Cancelled);
    assert_eq!(g.ateliers.workshops[&SHOP].output.count(plank),3);assert_eq!(g.ateliers.workshops[&SHOP].tool.as_ref().unwrap().durability,initial_tool-1);g.validate().unwrap();
}
#[test] fn final_processing_is_not_final_delivery_and_tool_returns_first() {
    let mut g=setup();let id=start(&mut g,1,ActorRef::Player);let plank=item(&g,"plank");
    advance_until(&mut g,id,5000,|j|j.stage==ProductionStage::ReturnTool);
    assert_eq!(g.ateliers.workshops[&SHOP].output.count(plank),0);assert_eq!(g.ateliers.orders[&id].cargo_out.count(plank),3);
    advance_until(&mut g,id,1500,|j|j.stage==ProductionStage::Completed);
    let (_,_,output)=g.workshop_positions(SHOP).unwrap();assert_eq!(g.player.position,Position::at(output));
    assert!(g.ateliers.workshops[&SHOP].tool.is_some());assert_eq!(g.ateliers.workshops[&SHOP].output.count(plank),3);g.validate().unwrap();
}
#[test] fn expired_lease_blocks_processing_but_does_not_confiscate_stock() {
    let mut g=setup();let id=start(&mut g,1,ActorRef::Player);let minute=g.minute();g.ateliers.workshops.get_mut(&SHOP).unwrap().paid_until_minute=minute;
    g.advance(1).unwrap();assert_eq!(g.ateliers.orders[&id].labor_ticks,0);assert!(g.ateliers.orders[&id].blocked.contains("lease expired"));
    g.command(Action::CancelProduction{id}).unwrap();g.command(Action::ClaimProduction{id}).unwrap();
    let log=item(&g,"log");g.command(Action::WorkshopTransfer{building:SHOP,item:log,quantity:2,mode:1}).unwrap();g.validate().unwrap();
}
#[test] fn snapshot_and_replay_preserve_reservation_and_partial_path() {
    let mut g=setup();let base=storage::snapshot_bytes(&g).unwrap();let seq=g.next_sequence;let id=start(&mut g,1,ActorRef::Player);g.advance(13).unwrap();
    let mut restored=storage::from_snapshot(&storage::snapshot_bytes(&g).unwrap()).unwrap();assert_eq!(g.checksum(),restored.checksum());
    g.advance(70).unwrap();restored.advance(70).unwrap();assert_eq!(g.checksum(),restored.checksum());
    let replay=ReplayTape::capture(base,seq,&g).unwrap().play(ReplayBudget::default()).unwrap();assert_eq!(g.checksum(),replay.checksum());assert_eq!(g.ateliers.orders[&id],replay.ateliers.orders[&id]);
}
#[test] fn tick_batching_does_not_change_physical_carrying() {
    let mut a=setup();start(&mut a,1,ActorRef::Player);let mut b=a.clone();a.advance(180).unwrap();for _ in 0..180{b.advance(1).unwrap();}assert_eq!(a.checksum(),b.checksum());
}
#[test] fn death_leaves_cargo_at_the_old_location_not_respawn() {
    let mut g=setup();let id=start(&mut g,1,ActorRef::Player);advance_until(&mut g,id,1000,|j|j.stage==ProductionStage::ToBench);
    let cargo=g.ateliers.orders[&id].cargo_in.clone();let at=g.player.position.tile();g.player.hp=0;
    g.command(Action::Respawn).unwrap();assert_eq!(g.ateliers.orders[&id].stage,ProductionStage::Abandoned);
    assert_eq!(g.ateliers.orders[&id].cargo_at,at);assert_eq!(g.ateliers.orders[&id].cargo_in,cargo);g.validate().unwrap();
}
#[test] fn npc_wage_is_escrow_not_created_money_and_nonwork_time_is_unpaid() {
    let mut g=setup();let npc=worker(&g);let door=g.economy.buildings.iter().find(|b|b.id==SHOP).unwrap().door;
    let p=g.society.person_mut(npc).unwrap();p.position=Position::at(door);p.intent=world_runtime::society::Intent::Sleep;
    let coins=g.coin_total();let purse=g.society.person(npc).unwrap().coins;let id=start(&mut g,1,ActorRef::Person(npc));
    assert_eq!(g.ateliers.orders[&id].wage_escrow,30);assert_eq!(g.coin_total(),coins);
    // Fewer than one minute: this checks the current personal intent, not a forced all-day schedule.
    g.advance(1).unwrap();assert_eq!(g.ateliers.orders[&id].wages_paid,0);assert_eq!(g.society.person(npc).unwrap().coins,purse);
    g.command(Action::CancelProduction{id}).unwrap();g.command(Action::ClaimProduction{id}).unwrap();assert_eq!(g.coin_total(),coins);g.validate().unwrap();
}
#[test] fn forged_cargo_or_duplicate_claims_are_rejected_by_snapshot_validation() {
    let mut g=setup();let id=start(&mut g,1,ActorRef::Player);let log=item(&g,"log");g.ateliers.orders.get_mut(&id).unwrap().cargo_in.add(log,1).unwrap();assert!(storage::snapshot_bytes(&g).is_err());
}
#[test] fn query_adapter_uses_actual_read_only_state() {
    let g=setup();let before=g.checksum();for args in [vec!["workshops"],vec!["workshop","10008"],vec!["production-offer","10008","saw_planks","2","player"],vec!["route"]] {
        let args=args.into_iter().map(String::from).collect::<Vec<_>>();let text=world_runtime::autonomy_protocol::query(&g,&args).unwrap();assert!(text.starts_with('{'));assert_eq!(g.checksum(),before);
    }
}
#[test] fn approach_moves_by_bounded_steps_and_never_buys_at_arrival() {
    let mut g=world();let target=g.player.position.tile().offset(0,4);let coins=g.player.coins;let inventory=g.player.inventory.clone();
    g.command(Action::Approach{target:TargetRef::Tile(target),arrival:Arrival::Inspect}).unwrap();
    for _ in 0..150 {let before=g.player.position;g.advance(1).unwrap();assert!(g.player.position.x.abs_diff(before.x)+g.player.position.y.abs_diff(before.y)<=18);if g.autonomy.approach.is_none(){break;}}
    assert_eq!(g.autonomy.outcome.as_ref().unwrap().status,ApproachStatus::Arrived);assert_eq!(g.player.coins,coins);assert_eq!(g.player.inventory,inventory);
}
#[test] fn manual_input_and_missing_target_cancel_without_retargeting() {
    let mut g=world();let at=g.player.position.tile().offset(0,3);g.command(Action::Approach{target:TargetRef::Tile(at),arrival:Arrival::Inspect}).unwrap();
    g.command(Action::Move{dx:1,dy:0}).unwrap();assert!(g.autonomy.approach.is_none());assert_eq!(g.autonomy.outcome.as_ref().unwrap().status,ApproachStatus::Interrupted);
    g.command(Action::Move{dx:0,dy:0}).unwrap();g.command(Action::Approach{target:TargetRef::Building(SHOP),arrival:Arrival::Inspect}).unwrap();
    g.economy.buildings.retain(|b|b.id!=SHOP);g.advance(1).unwrap();assert!(g.autonomy.approach.is_none());assert_eq!(g.autonomy.outcome.as_ref().unwrap().status,ApproachStatus::Failed);
}
#[test] fn approach_replay_retains_the_destination_and_real_execution() {
    let mut g=world();let base=storage::snapshot_bytes(&g).unwrap();let sequence=g.next_sequence;let at=g.player.position.tile().offset(0,3);
    g.command(Action::Approach{target:TargetRef::Tile(at),arrival:Arrival::Inspect}).unwrap();g.advance(10).unwrap();
    let played=ReplayTape::capture(base,sequence,&g).unwrap().play(ReplayBudget::default()).unwrap();assert_eq!(g.checksum(),played.checksum());
}
#[test] fn production_wait_never_interprets_cancel_as_success() {
    let mut g=setup();let id=start(&mut g,1,ActorRef::Player);g.command(Action::CancelProduction{id}).unwrap();let w=BoundedWait::begin(&g,WaitFor::Production{id,max_minutes:20}).unwrap();
    assert!(matches!(w.stop,Some(WaitStop::WorkBlocked(_))));assert!(!w.stop.as_ref().unwrap().success());
}
#[test] fn old_actions_keep_their_tags_and_new_ones_roundtrip() {
    let actions=[Action::Approach{target:TargetRef::Building(SHOP),arrival:Arrival::Inspect},Action::StopApproach,
        Action::RentWorkshop{building:SHOP,days:1},Action::LeaveWorkshop{building:SHOP},Action::WorkshopTransfer{building:SHOP,item:0,quantity:1,mode:0},
        Action::WorkshopTool{building:SHOP,install:true},Action::StartProduction{building:SHOP,recipe:0,batches:1,worker:ActorRef::Player},
        Action::PauseProduction{id:1,paused:true},Action::CancelProduction{id:1},Action::ClaimProduction{id:1}];
    for (i,a) in actions.into_iter().enumerate(){let mut bytes=Vec::new();a.encode(&mut bytes);assert_eq!(bytes[0],49+i as u8);let mut r=world_runtime::codec::Reader::new(&bytes).unwrap();assert_eq!(Action::decode(&mut r).unwrap(),a);r.finish().unwrap();}
}
