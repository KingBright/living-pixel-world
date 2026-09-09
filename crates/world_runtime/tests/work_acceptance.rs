//! Candidate v0.5 regression suite. Run with cargo test; declarations are not test results.
use world_runtime::{Action, BuildKind, Game, Pos, Settings};
use world_runtime::{codec::{Binary, Reader}, storage::{self, ReplayTape, ReplayBudget},
    work::{BlockCode, WorkSpec, WorkStatus}, work_protocol, scenarios::ScenarioDefinition};

fn settings() -> Settings { Settings { seed: 42, size_m: 1024, active_radius: 0, sandbox: false } }
fn fixture(key: &str) -> Game {
    let mut g = Game::new_scenario(settings(), key).unwrap();
    // Controlled test climate, not a production scenario override.
    for c in &mut g.atlas.cells {
        c.base_temperature=180; c.climate_moisture=200;
        if c.habitat==world_runtime::types::Habitat::Desert { c.habitat=world_runtime::types::Habitat::Grassland; }
        c.fire=0;
    }
    for w in &mut g.weather.cells {
        w.kind=world_runtime::weather::WeatherKind::Clear; w.cloud=0; w.humidity=200; w.temperature=180;
    }
    g.player.invulnerable_until=g.tick+100_000;
    g.validate().unwrap();
    g
}
fn begin(g: &mut Game) -> u64 {
    g.command(g.scenario_action().unwrap()).unwrap();
    *g.work.orders.keys().next_back().unwrap()
}
fn finish(g: &mut Game, id: u64) {
    let ticks=g.work.orders[&id].remaining_ticks();
    g.advance(u64::from(ticks)).unwrap();
    assert_eq!(g.work.orders[&id].status,WorkStatus::Completed, "{:?}",g.work_block(id));
}
fn item(g: &Game, key: &str) -> u16 { g.catalog.item_id(key).unwrap() }

#[test]
fn preview_is_read_only_and_reports_typed_material_shortfalls() {
    let mut g=fixture("river-crossing");
    let plank=item(&g,"plank");let stock=g.player.inventory.count(plank);
    g.player.inventory.remove(plank,stock).unwrap();
    let before=g.checksum();let seq=g.next_sequence;
    let spec=g.scenario.as_ref().unwrap().objective.unwrap();
    let p=g.work_preview(spec);
    assert!(!p.allowed());
    assert!(p.issues.iter().any(|i|i.code==BlockCode::MissingMaterial&&i.item==Some(plank)&&i.missing==4));
    assert_eq!(before,g.checksum());
    assert!(g.command(Action::StartWork{spec}).is_err());
    assert_eq!(before,g.checksum());assert_eq!(seq,g.next_sequence);
}
#[test]
fn a_successful_preview_cannot_authorize_a_stale_inventory() {
    let mut g=fixture("river-crossing");let spec=g.scenario.as_ref().unwrap().objective.unwrap();
    assert!(g.work_preview(spec).allowed());
    let rope=item(&g,"rope");let count=g.player.inventory.count(rope);
    g.player.inventory.remove(rope,count).unwrap();let expected=g.checksum();
    assert!(g.command(Action::StartWork{spec}).is_err());assert_eq!(g.checksum(),expected);
}
#[test]
fn starting_work_reserves_resources_without_applying_the_effect() {
    let mut g=fixture("river-crossing");let before=g.player.inventory.clone();
    let id=begin(&mut g);let job=&g.work.orders[&id];
    assert_eq!(job.progress_ticks,0);assert_eq!(job.reserved,job.cost);
    assert_eq!(g.economy.roads[0].condition,0);
    for (&i,&n) in &job.cost.stacks {assert_eq!(g.player.inventory.count(i)+n,before.count(i));}
    g.validate().unwrap();
}
#[test]
fn a_target_cannot_be_reserved_by_two_orders() {
    let mut g=fixture("river-crossing");begin(&mut g);let expected=g.checksum();
    assert!(g.command(g.scenario_action().unwrap()).is_err());assert_eq!(g.checksum(),expected);
}
#[test]
fn movement_pauses_manual_labor_and_resuming_retains_progress() {
    let mut g=fixture("river-crossing");let id=begin(&mut g);
    g.advance(20).unwrap();let p=g.work.orders[&id].progress_ticks;
    assert!(p>0);
    g.command(Action::Move{dx:1,dy:0}).unwrap();g.command(Action::Move{dx:0,dy:0}).unwrap();
    g.advance(40).unwrap();assert_eq!(g.work.orders[&id].progress_ticks,p);
    assert_eq!(g.work.orders[&id].status,WorkStatus::Paused);
    g.command(Action::ResumeWork{id}).unwrap();finish(&mut g,id);g.validate().unwrap();
}
#[test]
fn snapshot_in_the_middle_of_a_project_preserves_future_evolution() {
    let mut a=fixture("river-crossing");let id=begin(&mut a);a.advance(137).unwrap();
    let mut b=storage::from_snapshot(&storage::snapshot_bytes(&a).unwrap()).unwrap();
    assert_eq!(a.work,b.work);assert_eq!(a.checksum(),b.checksum());
    finish(&mut a,id);finish(&mut b,id);assert_eq!(a.checksum(),b.checksum());
}
#[test]
fn work_progress_does_not_depend_on_advance_batch_size() {
    let mut a=fixture("river-crossing");let id=begin(&mut a);let mut b=a.clone();
    a.advance(137).unwrap();for _ in 0..137 {b.advance(1).unwrap();}
    assert_eq!(a.checksum(),b.checksum());assert_eq!(a.work.orders[&id].progress_ticks,137);
}
#[test]
fn partial_cancellation_and_refund_are_explicit_and_once_only() {
    let mut g=fixture("river-crossing");let original=g.player.inventory.clone();let id=begin(&mut g);
    g.advance(13).unwrap();g.command(Action::CancelWork{id}).unwrap();
    assert_ne!(g.player.inventory,original);assert_eq!(g.economy.roads[0].condition,0);
    g.command(Action::RefundWork{id}).unwrap();assert_eq!(g.player.inventory,original);
    let expected=g.checksum();assert!(g.command(Action::RefundWork{id}).is_err());assert_eq!(expected,g.checksum());
    assert!(g.command(Action::ResumeWork{id}).is_err());g.validate().unwrap();
}
#[test]
fn full_backpack_leaves_cancelled_materials_owned_by_escrow() {
    let mut g=fixture("river-crossing");let id=begin(&mut g);g.command(Action::CancelWork{id}).unwrap();
    let stone=item(&g,"stone");let mass=u64::from(g.catalog.items[stone as usize].mass_g);
    let n=((g.carry_limit()-g.carried_mass())/mass) as u32;g.player.inventory.add(stone,n).unwrap();
    let expected=g.checksum();assert!(g.command(Action::RefundWork{id}).is_err());assert_eq!(expected,g.checksum());
    assert!(!g.work.orders[&id].reserved.stacks.is_empty());
    g.player.inventory.remove(stone,n).unwrap();g.command(Action::RefundWork{id}).unwrap();g.validate().unwrap();
}
#[test]
fn completion_cannot_be_replayed_as_a_second_free_repair() {
    let mut g=fixture("river-crossing");let id=begin(&mut g);finish(&mut g,id);
    assert_eq!(g.economy.roads[0].condition,1000);assert!(g.work.orders[&id].reserved.stacks.is_empty());
    let expected=g.checksum();assert!(g.command(Action::ResumeWork{id}).is_err());assert!(g.command(Action::RefundWork{id}).is_err());
    assert_eq!(expected,g.checksum());
    let count=g.work.receipts.iter().filter(|r|r.job==id&&r.kind==world_runtime::work::ReceiptKind::Completed).count();
    g.advance(10).unwrap();assert_eq!(count,1);assert_eq!(g.work.receipts.iter().filter(|r|r.job==id&&r.kind==world_runtime::work::ReceiptKind::Completed).count(),1);
}
#[test]
fn both_scenarios_use_the_same_work_commands_snapshot_and_replay() {
    for key in ["river-crossing","dry-fields"] {
        let mut g=fixture(key);let base=storage::snapshot_bytes(&g).unwrap();let sequence=g.next_sequence;
        let id=begin(&mut g);g.advance(12).unwrap();g.command(Action::PauseWork{id}).unwrap();g.advance(3).unwrap();
        g.command(Action::ResumeWork{id}).unwrap();finish(&mut g,id);
        let tape=ReplayTape::capture(base,sequence,&g).unwrap();let loaded=tape.play(ReplayBudget::default()).unwrap();
        assert_eq!(loaded.checksum(),g.checksum());
        assert_eq!(g.work.orders[&id].status,WorkStatus::Completed);
    }
}
#[test]
fn hiring_escrows_real_coins_and_prevents_double_assignment() {
    let mut g=fixture("dry-fields");let id=begin(&mut g);
    let npc=g.society.people.iter().find(|p|p.adult(0)).unwrap().id;
    let position=g.player.position;
    {let p=g.society.person_mut(npc).unwrap();p.position=position;p.hp=100;p.hunger=100;p.fatigue=100;}
    let total=g.coin_total();let purse=g.player.coins;
    g.command(Action::HireWork{id,npc}).unwrap();
    assert_eq!(g.coin_total(),total);assert!(g.player.coins<purse);assert!(g.work.has_worker(npc));
    let expected=g.checksum();assert!(g.command(Action::HireWork{id,npc}).is_err());assert_eq!(expected,g.checksum());
    g.command(Action::ReleaseWork{id}).unwrap();assert_eq!(g.player.coins,purse);g.validate().unwrap();
}
#[test]
fn children_cannot_be_hired_and_failed_hiring_has_no_cost() {
    let mut g=fixture("dry-fields");let id=begin(&mut g);
    let npc=g.society.people.iter().find(|p|!p.adult(0)).unwrap().id;
    g.society.person_mut(npc).unwrap().position=g.player.position;
    let expected=g.checksum();assert!(g.command(Action::HireWork{id,npc}).is_err());assert_eq!(expected,g.checksum());
}
#[test]
fn mismatched_escrow_and_invalid_progress_cannot_load_as_valid_saves() {
    let mut g=fixture("river-crossing");let id=begin(&mut g);
    let mut broken=g.clone();broken.work.orders.get_mut(&id).unwrap().reserved=Default::default();assert!(broken.validate().is_err());
    let labor=g.work.orders[&id].labor_ticks;g.work.orders.get_mut(&id).unwrap().progress_ticks=labor+1;
    assert!(g.validate().is_err());
}
#[test]
fn work_and_irrigation_actions_roundtrip_with_distinct_tags() {
    let actions=[Action::StartWork{spec:WorkSpec::RepairRoad{road:20001}},
        Action::StartWork{spec:WorkSpec::Construct{kind:BuildKind::Well,at:Pos::new(12,34)}},
        Action::StartWork{spec:WorkSpec::Irrigation{at:Pos::new(2,3)}},
        Action::PauseWork{id:1},Action::ResumeWork{id:1},Action::CancelWork{id:1},Action::RefundWork{id:1},
        Action::HireWork{id:1,npc:1_000_000},Action::ReleaseWork{id:1},Action::ToggleIrrigation{id:10}];
    for action in actions {let mut b=Vec::new();action.encode(&mut b);let mut r=Reader::new(&b).unwrap();assert_eq!(Action::decode(&mut r).unwrap(),action);r.finish().unwrap();}
}
#[test]
fn inspection_queries_and_latest_selectors_do_not_mutate_authority() {
    let mut g=fixture("dry-fields");begin(&mut g);let before=g.checksum();
    for command in ["scenario","preview objective","projects","project latest","work-receipts","waterworks","logistics"] {
        let Some(world_runtime::protocol::Request::Query(args))=world_runtime::protocol::parse(&g,command).unwrap() else {panic!("not a query");};
        let text=work_protocol::query_json(&g,&args).unwrap();assert!(!text.is_empty());
    }
    assert_eq!(before,g.checksum());
}
#[test]
fn scenario_supplies_are_removed_from_the_named_supplier() {
    let base=Game::new(settings()).unwrap();let scenario=Game::new_scenario(settings(),"dry-fields").unwrap();
    for key in ["plank","rope"] {
        let id=item(&base,key);
        assert_eq!(base.economy.settlements[0].inventory.count(id)+base.player.inventory.count(id),
            scenario.economy.settlements[0].inventory.count(id)+scenario.player.inventory.count(id));
    }
    assert_eq!(base.coin_total(),scenario.coin_total());
}
#[test]
fn custom_data_can_reuse_construction_without_adding_a_scenario_system() {
    let source="schema\t1\nkey\tcommunity-farm\ntitle\tCommunity Farm\nfocus\ttown\t0\nobjective\tfarm\n";
    let g=ScenarioDefinition::parse(source).unwrap().instantiate(settings(),world_runtime::content::Catalog::builtin().unwrap()).unwrap();
    assert!(matches!(g.scenario.as_ref().unwrap().objective.unwrap(),WorkSpec::Construct{kind:BuildKind::Farm,..}));
    assert!(g.work_preview(g.scenario.as_ref().unwrap().objective.unwrap()).allowed());
}
#[test]
fn extreme_coordinates_return_a_denial_instead_of_overflowing() {
    let g=fixture("dry-fields");let p=g.work_preview(WorkSpec::Irrigation{at:Pos::new(i32::MIN,i32::MIN)});
    assert!(!p.allowed());assert_eq!(Pos::new(i32::MIN,i32::MIN).distance2(Pos::new(i32::MAX,i32::MAX)),i64::MAX);
}
#[test]
fn version_four_snapshots_require_explicit_migration() {
    let g=fixture("dry-fields");let mut bytes=storage::snapshot_bytes(&g).unwrap();bytes[8..12].copy_from_slice(&4u32.to_le_bytes());
    assert!(storage::from_snapshot(&bytes).is_err());
}
