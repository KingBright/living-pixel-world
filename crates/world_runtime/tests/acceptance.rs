//! Executable source-level acceptance cases. These have not been run in the authoring environment.
use std::{collections::BTreeSet, fs, path::PathBuf, sync::atomic::{AtomicU64, Ordering}};
use world_runtime::{Action, Game, Pos, Settings};
use world_runtime::codec::{Binary, Reader};
use world_runtime::quests::ContractStatus;
use world_runtime::storage::{self, ReplayBudget, ReplayTape};

fn world(sandbox: bool) -> Game {
    Game::new(Settings { seed: 42, size_m: 1024, active_radius: 0, sandbox }).expect("generate test valley")
}
fn item(g: &Game, key: &str) -> u16 { g.catalog.item_id(key).unwrap() }
fn temporary() -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let stamp=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    std::env::temp_dir().join(format!("lpw-{}-{stamp}-{}",std::process::id(),NEXT.fetch_add(1,Ordering::Relaxed)))
}
#[test]
fn same_seed_has_the_same_initial_state_and_entities() {
    let a=world(false);let b=world(false);
    assert_eq!(a.checksum(),b.checksum());
    assert_eq!(a.society.people.len(),150);
    assert_eq!(a.economy.settlements.len(),5);
    assert_eq!(a.economy.buildings.len(),90);
    assert_eq!(a.quests.contracts.iter().filter(|c|c.authored).count(),10);
    let ids:BTreeSet<_>=a.society.people.iter().map(|p|p.id).collect();assert_eq!(ids.len(),150);
}
#[test]
fn fixed_tick_results_do_not_depend_on_call_batch_sizes() {
    let mut a=world(false);let mut b=a.clone();
    a.advance(240).unwrap();
    for _ in 0..240 {b.advance(1).unwrap();}
    assert_eq!(a.checksum(),b.checksum());a.validate().unwrap();b.validate().unwrap();
}
#[test]
fn snapshot_roundtrip_preserves_state_and_future_evolution() {
    let mut a=world(false);a.advance(17).unwrap();
    let bytes=storage::snapshot_bytes(&a).unwrap();
    let mut b=storage::from_snapshot(&bytes).unwrap();
    assert_eq!(a.checksum(),b.checksum());
    a.advance(121).unwrap();b.advance(121).unwrap();assert_eq!(a.checksum(),b.checksum());
}
#[test]
fn truncated_and_trailing_snapshot_payloads_are_rejected() {
    let g=world(false);let bytes=storage::snapshot_bytes(&g).unwrap();
    for size in [0,1,17,bytes.len()-1] {assert!(storage::from_snapshot(&bytes[..size]).is_err());}
    let mut extra=bytes;extra.push(0);assert!(storage::from_snapshot(&extra).is_err());
}
#[test]
fn replay_applies_real_commands_and_checks_final_state() {
    let mut g=world(false);let base=storage::snapshot_bytes(&g).unwrap();let sequence=g.next_sequence;
    let knife=item(&g,"knife");let bread=item(&g,"bread");
    g.command(Action::Equip{item:knife}).unwrap();g.advance(11).unwrap();
    g.command(Action::Eat{item:bread}).unwrap();g.advance(130).unwrap();
    let tape=ReplayTape::capture(base,sequence,&g).unwrap();
    let recovered=tape.play(ReplayBudget::default()).unwrap();assert_eq!(recovered.checksum(),g.checksum());
    let mut corrupt=tape.clone();corrupt.final_checksum^=1;assert!(corrupt.play(ReplayBudget::default()).is_err());
    assert!(tape.play(ReplayBudget{ticks:1,..ReplayBudget::default()}).is_err());
}
#[test]
fn checkpoint_log_compaction_is_not_a_world_state_change() {
    let mut g=world(false);g.command(Action::Rest{sleeping:true}).unwrap();
    let expected=g.checksum();g.actions.clear();assert_eq!(g.checksum(),expected);
    let base=storage::snapshot_bytes(&g).unwrap();let sequence=g.next_sequence;
    g.command(Action::Rest{sleeping:false}).unwrap();g.advance(3).unwrap();
    let replay=ReplayTape::capture(base,sequence,&g).unwrap();
    assert_eq!(replay.play(ReplayBudget::default()).unwrap().checksum(),g.checksum());
}
#[test]
fn rolling_action_log_compaction_preserves_order_and_checksum() {
    let mut g=world(false);
    for i in 0..80 {
        g.command(Action::Move{dx:if i%2==0{1}else{0},dy:0}).unwrap();
        g.advance(1).unwrap();
    }
    let before_hash=g.checksum();
    let last_seq=g.actions.last().unwrap().sequence;
    let dropped=g.compact_action_log(32);
    assert_eq!(dropped,48);
    assert_eq!(g.actions.len(),32);
    assert_eq!(g.actions.last().unwrap().sequence,last_seq);
    assert_eq!(g.checksum(),before_hash);
    g.validate().unwrap();
    g.command(Action::Move{dx:0,dy:0}).unwrap();
    assert_eq!(g.actions.len(),33);
    g.validate().unwrap();
}
#[test]
fn two_generation_storage_recovers_the_older_intact_snapshot() {
    let directory=temporary();let base=directory.join("world");let mut g=world(false);
    assert_eq!(storage::save(&base,&g).unwrap(),1);let old=g.checksum();
    g.advance(12).unwrap();assert_eq!(storage::save(&base,&g).unwrap(),2);
    let latest=storage::load_report(&base).unwrap();assert_eq!(latest.generation,2);
    assert_eq!(latest.game.checksum(),g.checksum());
    fs::write(&latest.source,b"incomplete write").unwrap();
    let recovered=storage::load_report(&base).unwrap();assert!(recovered.recovered);
    assert_eq!(recovered.generation,1);assert_eq!(recovered.game.checksum(),old);
    fs::remove_dir_all(directory).unwrap();
}
#[test]
fn buy_and_sell_settle_stock_and_money_without_creating_coins() {
    let mut g=world(false);let log=item(&g,"log");let stock=g.economy.settlements[0].inventory.count(log);
    let bag=g.player.inventory.count(log);let coins=g.coin_total();
    g.command(Action::Buy{town:0,item:log,quantity:1}).unwrap();
    assert_eq!(g.economy.settlements[0].inventory.count(log),stock-1);
    assert_eq!(g.player.inventory.count(log),bag+1);assert_eq!(g.coin_total(),coins);
    g.command(Action::Sell{town:0,item:log,quantity:1}).unwrap();
    assert_eq!(g.economy.settlements[0].inventory.count(log),stock);
    assert_eq!(g.player.inventory.count(log),bag);assert_eq!(g.coin_total(),coins);g.validate().unwrap();
}
#[test]
fn rejected_commands_have_no_state_or_journal_effect() {
    let mut g=world(false);let log=item(&g,"log");let hash=g.checksum();let sequence=g.next_sequence;
    assert!(g.command(Action::Buy{town:0,item:log,quantity:10_000}).is_err());
    assert!(g.command(Action::Move{dx:2,dy:0}).is_err());
    assert!(g.command(Action::Teleport{at:Pos::new(0,0)}).is_err());
    assert_eq!(g.checksum(),hash);assert_eq!(g.next_sequence,sequence);assert!(g.actions.is_empty());
}
#[test]
fn craft_reservation_and_cancellation_return_inputs_exactly_once() {
    let mut g=world(false);let log=item(&g,"log");g.command(Action::Buy{town:0,item:log,quantity:1}).unwrap();
    let bag=g.player.inventory.clone();let recipe=g.catalog.recipe_id("split_firewood").unwrap();
    g.command(Action::Craft{recipe,batches:1}).unwrap();assert_eq!(g.player.inventory.count(log),bag.count(log)-1);
    assert_eq!(g.player.crafting.len(),1);
    g.command(Action::CancelCraft{slot:0}).unwrap();assert_eq!(g.player.inventory,bag);
    let expected=g.checksum();assert!(g.command(Action::CancelCraft{slot:0}).is_err());assert_eq!(expected,g.checksum());
}
#[test]
fn completed_hand_recipe_consumes_reserved_inputs_and_materializes_outputs() {
    let mut g=world(false);let log=item(&g,"log");let wood=item(&g,"firewood");let sticks=item(&g,"stick");
    g.command(Action::Buy{town:0,item:log,quantity:1}).unwrap();
    let recipe=g.catalog.recipe_id("split_firewood").unwrap();let before_wood=g.player.inventory.count(wood);let before_sticks=g.player.inventory.count(sticks);
    g.command(Action::Craft{recipe,batches:1}).unwrap();
    g.advance(15*world_runtime::types::TICKS_PER_MINUTE).unwrap();
    assert!(g.player.crafting.is_empty());assert_eq!(g.player.inventory.count(wood),before_wood+4);
    assert_eq!(g.player.inventory.count(sticks),before_sticks+2);g.validate().unwrap();
}
#[test]
fn contract_reward_is_escrowed_and_cannot_be_claimed_twice() {
    let mut g=world(false);let coins=g.coin_total();let before=g.player.coins;
    let reward=g.quests.find(1000).unwrap().reward;
    g.command(Action::Accept{contract:1000}).unwrap();assert_eq!(g.quests.find(1000).unwrap().escrow,reward);
    assert_eq!(g.coin_total(),coins);g.command(Action::Claim{contract:1000}).unwrap();
    assert_eq!(g.player.coins,before+reward);assert_eq!(g.quests.find(1000).unwrap().status,ContractStatus::Completed);
    assert_eq!(g.coin_total(),coins);let hash=g.checksum();
    assert!(g.command(Action::Claim{contract:1000}).is_err());assert_eq!(g.checksum(),hash);g.validate().unwrap();
}
#[test]
fn equipment_swaps_do_not_repair_durability_or_duplicate_items() {
    let mut g=world(false);let knife=item(&g,"knife");let axe=item(&g,"axe");let mass=g.carried_mass();
    g.command(Action::Equip{item:knife}).unwrap();g.player.equipment.as_mut().unwrap().durability=3;
    g.command(Action::Equip{item:axe}).unwrap();g.command(Action::Equip{item:knife}).unwrap();
    assert_eq!(g.player.equipment.as_ref().unwrap().durability,3);
    assert_eq!(g.player.spare_equipment.len(),1);assert_eq!(g.carried_mass(),mass);
    let copy=storage::from_snapshot(&storage::snapshot_bytes(&g).unwrap()).unwrap();
    assert_eq!(copy.player.equipment,g.player.equipment);assert_eq!(copy.player.spare_equipment,g.player.spare_equipment);
}
#[test]
fn rain_is_a_declared_source_and_leaves_water_ledger_balanced() {
    let mut g=world(true);let before=g.atlas.total_water();let rain=g.water.injected_l;
    g.command(Action::Rain{millimetres:1}).unwrap();
    assert_eq!(g.atlas.total_water()-before,g.water.injected_l-rain);
    assert_eq!(g.water.residual(g.atlas.total_water()),0);
    g.advance(120).unwrap();g.validate().unwrap();
}
#[test]
fn wounded_animal_identity_survives_demotion_and_promotion() {
    let mut g=world(false);let active=g.stream.active_ids(&g.atlas);
    let id=*g.ecology.active.keys().next().expect("at least one local animal");
    let hp=g.ecology.active[&id].hp.saturating_sub(1).max(1);
    g.ecology.active.get_mut(&id).unwrap().hp=hp;
    g.ecology.promote(&g.atlas,&g.catalog,&BTreeSet::new());assert!(!g.ecology.active.contains_key(&id));
    g.ecology.promote(&g.atlas,&g.catalog,&active);assert_eq!(g.ecology.active[&id].hp,hp);
    g.ecology.validate(&g.atlas,&g.catalog).unwrap();
}
#[test]
fn parser_obeys_sandbox_boundary_and_handles_quoted_paths() {
    let g=world(false);
    let command=world_runtime::protocol::parse(&g,"save \"path with spaces/world\"").unwrap().unwrap();
    assert!(matches!(command,world_runtime::protocol::Request::Save(path) if path=="path with spaces/world"));
    assert!(world_runtime::protocol::parse(&g,"move 2 0").is_ok()); // The authoritative action layer enforces semantic limits.
    assert!(world_runtime::protocol::parse(&g,"unknown command").is_err());
    assert!(world_runtime::protocol::parse(&g," # comment").unwrap().is_none());
}
#[test]
fn binary_command_tags_roundtrip_and_unknown_tags_are_rejected() {
    for action in [Action::Attack,Action::Move{dx:-1,dy:1},Action::Buy{town:1,item:3,quantity:4},Action::Rain{millimetres:10}] {
        let mut bytes=Vec::new();action.encode(&mut bytes);let mut reader=Reader::new(&bytes).unwrap();
        assert_eq!(Action::decode(&mut reader).unwrap(),action);reader.finish().unwrap();
    }
    assert!(Action::decode(&mut Reader::new(&[255]).unwrap()).is_err());
}
