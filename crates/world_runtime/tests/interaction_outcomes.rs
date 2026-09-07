//! Executable acceptance specifications, not evidence of a passing run.
use world_runtime::{Action,Game,Settings,Pos,Position,storage,protocol::{self,Request},affordances::ReasonCode};
use world_runtime::{work::WorkStatus,economy::Caravan,objectives::{Condition,Evidence}};
fn fixture(name:&str)->Game {
    let mut g=Game::new_scenario(Settings{seed:42,size_m:1024,active_radius:0,sandbox:false},name).unwrap();
    // Controlled acceptance climate. Production scenario configurations do not freeze weather.
    for c in &mut g.atlas.cells {c.base_temperature=180;c.climate_moisture=200;c.fire=0;if c.habitat==world_runtime::types::Habitat::Desert {c.habitat=world_runtime::types::Habitat::Grassland;}}
    for w in &mut g.weather.cells {w.kind=world_runtime::weather::WeatherKind::Clear;w.cloud=0;w.humidity=200;w.temperature=180;}
    g.player.invulnerable_until=g.tick+100_000;g.validate().unwrap();g
}
fn finish(g:&mut Game)->u64 {
    g.command(g.scenario_action().unwrap()).unwrap();let id=*g.work.orders.keys().next_back().unwrap();
    let remaining=g.work.orders[&id].remaining_ticks();g.advance(u64::from(remaining)).unwrap();
    assert_eq!(g.work.orders[&id].status,WorkStatus::Completed,"{:?}",g.work_block(id));id
}
fn goal<'a>(g:&'a Game,key:&str)->&'a world_runtime::objectives::Objective {g.objectives.entries.iter().find(|o|o.key==key).unwrap()}
fn at_market(g:&mut Game) {let p=g.economy.settlements[0].center;g.player.position=Position::at(p);}
fn buy(g:&Game)->Action {Action::Buy{town:0,item:g.catalog.item_id("bread").unwrap(),quantity:1}}
#[test] fn previews_do_not_change_hash_log_or_sequence() {
    let mut g=fixture("dry-fields");at_market(&mut g);let before=storage::snapshot_bytes(&g).unwrap();
    for action in [buy(&g),g.scenario_action().unwrap(),Action::Gather{at:g.player.position.tile(),item:None,quantity:1}] {assert!(g.interaction_preview(action).is_some());}
    assert_eq!(before,storage::snapshot_bytes(&g).unwrap());
}
#[test] fn stale_buy_offer_cannot_authorize_missing_funds() {
    let mut g=fixture("dry-fields");at_market(&mut g);let action=buy(&g);assert!(g.interaction_preview(action).unwrap().allowed());
    g.economy.settlements[0].treasury+=g.player.coins;g.player.coins=0;
    let before=g.checksum();let p=g.interaction_preview(action).unwrap();assert!(!p.allowed());assert!(p.coins_paid>0);
    assert_eq!(p.issues[0].code,ReasonCode::PlayerFunds);let error=g.command(action).unwrap_err().to_string();
    assert!(error.contains("player_funds"));assert_eq!(before,g.checksum());g.validate().unwrap();
}
#[test] fn same_tick_mutation_invalidates_stock_without_a_preview_token() {
    let mut g=fixture("dry-fields");at_market(&mut g);let action=buy(&g);assert!(g.interaction_preview(action).unwrap().allowed());
    let item=g.catalog.item_id("bread").unwrap();let n=g.economy.settlements[0].inventory.count(item);
    g.economy.settlements[0].inventory.remove(item,n).unwrap();let before=g.checksum();
    assert_eq!(g.interaction_preview(action).unwrap().issues[0].code,ReasonCode::Depleted);
    assert!(g.command(action).is_err());assert_eq!(before,g.checksum());
}
#[test] fn distant_trade_and_invalid_quantity_report_shared_reasons() {
    let mut g=fixture("dry-fields");at_market(&mut g);let action=buy(&g);
    let p=g.economy.settlements[0].center;g.player.position=Position::at(p.offset(40,0));
    assert_eq!(g.interaction_preview(action).unwrap().issues[0].code,ReasonCode::OutOfReach);
    assert!(g.command(action).unwrap_err().to_string().contains("out_of_reach"));
    at_market(&mut g);let item=g.catalog.item_id("bread").unwrap();let a=Action::Buy{town:0,item,quantity:0};
    assert_eq!(g.interaction_preview(a).unwrap().issues[0].code,ReasonCode::InvalidQuantity);assert!(g.command(a).is_err());
}
#[test] fn gathering_requires_the_same_equipped_tool_in_preview_and_execution() {
    let mut g=fixture("dry-fields");g.player.equipment=None;
    let action=Action::Gather{at:g.player.position.tile(),item:Some(g.catalog.item_id("fish").unwrap()),quantity:1};
    let p=g.interaction_preview(action).unwrap();assert_eq!(p.issues[0].code,ReasonCode::RequiredTool);
    let before=g.checksum();assert!(g.command(action).unwrap_err().to_string().contains("required_tool"));assert_eq!(before,g.checksum());
}
#[test] fn gathering_cooldown_and_range_are_not_ui_only() {
    let mut g=fixture("dry-fields");let at=g.player.position.tile();g.player.gather_ready=g.tick+1;
    let a=Action::Gather{at,item:None,quantity:1};assert_eq!(g.interaction_preview(a).unwrap().issues[0].code,ReasonCode::Cooldown);assert!(g.command(a).is_err());
    let a=Action::Gather{at:at.offset(10,0),item:None,quantity:1};assert_eq!(g.interaction_preview(a).unwrap().issues[0].code,ReasonCode::OutOfReach);assert!(g.command(a).is_err());
}
#[test] fn supported_queries_are_structured_read_only_and_do_not_accept_nested_queries() {
    let g=fixture("dry-fields");let before=g.checksum();
    for text in ["offer work objective","offer gather","offer buy 0 bread 1","goals"] {
        let Some(Request::Query(args))=protocol::parse(&g,text).unwrap() else{panic!("expected query");};
        assert!(protocol::structured(&args[0]));let json=protocol::query(&g,&args).unwrap();assert!(json.starts_with('{')&&json.ends_with('}'));
    }
    assert_eq!(before,g.checksum());assert!(protocol::parse(&g,"offer offer buy 0 bread 1").is_err());
    assert!(protocol::parse(&g,"offer save forbidden").is_err());assert!(protocol::parse(&g,&"x".repeat(16_385)).is_err());
}
#[test] fn repaired_bridge_is_not_a_delivery_and_work_receipt_eviction_is_safe() {
    let mut g=fixture("river-crossing");finish(&mut g);
    assert!(goal(&g,"work").completed_tick.is_some());assert_eq!(goal(&g,"arrival").progress,0);assert!(!g.objectives.all_complete());
    g.work.receipts.clear();g.economy.deliveries.clear();let loaded=storage::from_snapshot(&storage::snapshot_bytes(&g).unwrap()).unwrap();
    assert_eq!(g.objectives,loaded.objectives);assert!(goal(&loaded,"work").completed_tick.is_some());
}
#[test] fn goal_credits_a_real_paid_delivery_not_just_a_caravan() {
    let mut g=fixture("river-crossing");finish(&mut g);
    let Condition::Delivery{road,to,item,..}=goal(&g,"arrival").condition else{panic!("delivery condition");};
    let ri=g.economy.roads.iter().position(|r|r.id==road).unwrap();let r=&g.economy.roads[ri];let from=if r.to==to{r.from}else{r.to};
    let quantity=1;let price=u64::from(g.economy.settlements[from].prices[&item]);
    // Fixture dispatch uses real debit and escrow. Arrival is exclusively normal Game::advance.
    g.economy.settlements[from].inventory.remove(item,quantity).unwrap();g.economy.settlements[to].treasury-=price;
    let id=g.economy.next_caravan;g.economy.next_caravan+=1;
    g.economy.caravans.push(Caravan{id,road:ri,from,to,item,quantity,escrow:price,remaining_minutes:1,waiting:false});
    assert_eq!(goal(&g,"arrival").progress,0);g.validate().unwrap();
    g.advance(120).unwrap();assert!(goal(&g,"arrival").completed_tick.is_some());
    assert!(g.economy.deliveries.iter().any(|d|d.caravan==id&&d.quantity==1&&d.payment==price));
    assert!(!g.economy.caravans.iter().any(|c|c.id==id));g.validate().unwrap();
    g.economy.deliveries.clear();let restored=storage::from_snapshot(&storage::snapshot_bytes(&g).unwrap()).unwrap();assert_eq!(restored.objectives,g.objectives);
}
#[test] fn weather_water_is_not_credited_as_irrigation_work() {
    let mut g=fixture("dry-fields");let at=g.scenario.as_ref().unwrap().focus;let i=g.atlas.index(at).unwrap();
    // Artificial rainy-soil fixture is not itself a channel observation.
    g.atlas.cells[i].soil_l=100_000;g.water.initial_l=g.atlas.total_water();
    g.advance(120).unwrap();assert_eq!(goal(&g,"watering").progress,0);assert!(g.waterworks.channels.is_empty());
}
#[test] fn channel_completion_and_water_transfer_are_distinct_goals() {
    let mut g=fixture("dry-fields");finish(&mut g);g.advance(120).unwrap();
    assert!(goal(&g,"work").completed_tick.is_some());assert!(goal(&g,"watering").completed_tick.is_some());
    let Some(Evidence::Irrigation{channel,total_l})=goal(&g,"watering").evidence else{panic!("real channel evidence");};
    assert!(total_l>=1000);assert!(g.waterworks.channels[&channel].transferred_l>=total_l);g.validate().unwrap();
}
#[test] fn objective_state_survives_midwork_snapshot_and_replay() {
    for name in ["dry-fields","river-crossing"] {
        let mut g=fixture(name);let base=storage::snapshot_bytes(&g).unwrap();let sequence=g.next_sequence;
        g.command(g.scenario_action().unwrap()).unwrap();g.advance(137).unwrap();
        let mut copy=storage::from_snapshot(&storage::snapshot_bytes(&g).unwrap()).unwrap();
        g.advance(700).unwrap();copy.advance(700).unwrap();assert_eq!(g.checksum(),copy.checksum());
        let tape=storage::ReplayTape::capture(base,sequence,&g).unwrap();let replay=tape.play(storage::ReplayBudget::default()).unwrap();
        assert_eq!(g.objectives,replay.objectives);assert_eq!(g.checksum(),replay.checksum());
    }
}
#[test] fn forged_completion_and_evidence_type_mismatch_are_rejected() {
    let mut g=fixture("dry-fields");g.objectives.entries[0].completed_tick=Some(g.tick);assert!(g.validate().is_err());
    let mut g=fixture("dry-fields");finish(&mut g);g.objectives.entries[0].evidence=Some(Evidence::Contract{id:0});assert!(g.validate().is_err());
}
#[test] fn duplicate_goal_keys_and_invalid_targets_fail_content_validation() {
    let source=include_str!("../../../assets/scenarios/dry-fields.tsv");
    assert!(world_runtime::scenarios::ScenarioDefinition::parse(&format!("{source}\ngoal\twork\twork\tDuplicate\n")).is_err());
    assert!(world_runtime::scenarios::ScenarioDefinition::parse(&format!("{source}\ngoal\tzero\tirrigation\t0\tInvalid\n")).is_err());
}
#[test] fn third_content_configuration_uses_the_existing_work_condition() {
    let source=include_str!("../../../assets/scenarios/community-garden.tsv");
    let g=world_runtime::scenarios::ScenarioDefinition::parse(source).unwrap().instantiate(Settings{seed:42,size_m:1024,active_radius:0,sandbox:false},world_runtime::content::Catalog::builtin().unwrap()).unwrap();
    assert!(matches!(goal(&g,"work").condition,Condition::Work{..}));assert!(g.interaction_preview(g.scenario_action().unwrap()).is_some());g.validate().unwrap();
}
