//! Source regression cases. No results are claimed until these run on a Rust toolchain.
use std::{collections::BTreeSet,fs,path::{Path,PathBuf},sync::atomic::{AtomicU64,Ordering}};
use world_runtime::{Action,Game,Pos,Settings,civic::{Policy,Topic,PLAYER_CANDIDATE},codec::{Binary,Reader},
    geology::Mineral,storage::{self,AsyncSaver,ReplayBudget,ReplayTape},streaming::TileEdit,terrain::{FLAG_FARM,CELL_AREA},types::*};
fn world()->Game {Game::new(Settings{seed:42,size_m:1024,active_radius:0,sandbox:false}).unwrap()}
fn item(g:&Game,key:&str)->u16 {g.catalog.item_id(key).unwrap()}
fn directory()->PathBuf {
    static NEXT:AtomicU64=AtomicU64::new(0);
    let t=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    std::env::temp_dir().join(format!("lpw-v4-{}-{t}-{}",std::process::id(),NEXT.fetch_add(1,Ordering::Relaxed)))
}
fn suffix(path:&Path,s:&str)->PathBuf {let mut p=path.as_os_str().to_os_string();p.push(s);p.into()}
fn near_person(g:&mut Game)->u64 {
    let id=g.society.people[0].id;
    g.society.person_mut(id).unwrap().position=g.player.position;id
}
#[test]
fn all_added_action_tags_roundtrip() {
    let at=Pos::new(10,20);
    let actions=[Action::Talk{npc:1,topic:Topic::Family},Action::Give{npc:1,item:2,quantity:3},
        Action::Register{town:0},Action::JoinFaction{faction:1},Action::StandForElection,
        Action::Vote{candidate:0},Action::SetTax{permille:25},Action::SetPolicy{policy:Policy::PublicRelief,enabled:true},
        Action::Donate{town:0,coins:30},Action::UseItem{item:3,at},Action::Plant{species:2,at},Action::RepairEquipment,Action::Survey{at}];
    for (i,action) in actions.into_iter().enumerate() {
        let mut data=Vec::new();action.encode(&mut data);assert_eq!(data[0],28+i as u8);
        let mut r=Reader::new(&data).unwrap();assert_eq!(Action::decode(&mut r).unwrap(),action);r.finish().unwrap();
    }
}
#[test]
fn citizenship_and_donations_conserve_money_and_cannot_repeat_registration() {
    let mut g=world();let money=g.coin_total();let treasury=g.economy.settlements[0].treasury;
    g.command(Action::Register{town:0}).unwrap();assert_eq!(g.economy.settlements[0].treasury,treasury+10);
    let hash=g.checksum();assert!(g.command(Action::Register{town:0}).is_err());assert_eq!(g.checksum(),hash);
    g.command(Action::Donate{town:0,coins:50}).unwrap();assert_eq!(g.coin_total(),money);g.validate().unwrap();
}
#[test]
fn splitting_donations_awards_the_same_total_reputation() {
    let mut a=world();let mut b=a.clone();a.command(Action::Donate{town:0,coins:100}).unwrap();
    for _ in 0..100 {b.command(Action::Donate{town:0,coins:1}).unwrap();}
    assert_eq!(a.checksum(),b.checksum());assert_eq!(a.player.reputation,2);
}
#[test]
fn trading_small_units_does_not_farm_reputation() {
    let mut g=world();let log=item(&g,"log");let reputation=g.player.reputation;
    for _ in 0..3 {g.command(Action::Buy{town:0,item:log,quantity:1}).unwrap();g.command(Action::Sell{town:0,item:log,quantity:1}).unwrap();}
    assert_eq!(g.player.reputation,reputation);
}
#[test]
fn dialogue_and_gifts_use_daily_contact_budget_and_real_inventory() {
    let mut g=world();let npc=near_person(&mut g);let bread=item(&g,"bread");
    let bag=g.player.inventory.count(bread);let trust=g.society.person(npc).unwrap().player_trust;
    g.command(Action::Talk{npc,topic:Topic::Family}).unwrap();
    g.command(Action::Talk{npc,topic:Topic::News}).unwrap();g.command(Action::Give{npc,item:bread,quantity:1}).unwrap();
    assert_eq!(g.society.person(npc).unwrap().player_trust,trust+1);
    assert_eq!(g.player.inventory.count(bread),bag-1);assert_eq!(g.society.person(npc).unwrap().inventory.count(bread),1);
    let hash=g.checksum();assert!(g.command(Action::Give{npc,item:bread,quantity:100}).is_err());assert_eq!(g.checksum(),hash);
}
#[test]
fn serving_office_is_required_for_real_policy_changes() {
    let mut g=world();let hash=g.checksum();
    assert!(g.command(Action::SetTax{permille:50}).is_err());assert_eq!(g.checksum(),hash);
    g.command(Action::Register{town:0}).unwrap();
    // Office is a fixture here; the actual vote selection is covered by civic unit tests.
    g.economy.polity.leader=PLAYER_CANDIDATE;
    g.command(Action::SetTax{permille:50}).unwrap();g.command(Action::SetPolicy{policy:Policy::PublicRelief,enabled:true}).unwrap();
    let hash=g.checksum();assert!(g.command(Action::SetTax{permille:201}).is_err());assert_eq!(g.checksum(),hash);
    assert_eq!(g.economy.polity.tax_permille,50);assert!(g.council.public_relief);g.validate().unwrap();
}
#[test]
fn voting_has_one_ballot_per_term_and_a_stable_slate() {
    let mut g=world();g.command(Action::Register{town:0}).unwrap();
    let slate=g.council.candidates(&g.society,&g.player,0);assert_eq!(slate.len(),3);
    g.command(Action::Vote{candidate:slate[0]}).unwrap();let hash=g.checksum();
    assert!(g.command(Action::Vote{candidate:slate[1]}).is_err());assert_eq!(g.checksum(),hash);
    for p in &mut g.society.people {p.hunger=900-p.hunger;}
    assert_eq!(g.council.candidates(&g.society,&g.player,0),slate);
}
#[test]
fn player_mining_debits_only_the_matching_finite_deposit() {
    let mut g=world();let stone=item(&g,"stone");let at=g.player.position.tile();let index=g.atlas.index(at).unwrap();
    let before=g.atlas.cells[index].geology.clone();
    g.command(Action::Gather{at,item:Some(stone),quantity:1}).unwrap();
    let after=&g.atlas.cells[index].geology;let mass=u64::from(g.catalog.items[stone as usize].mass_g);
    assert_eq!(before.available(Mineral::Stone)-after.available(Mineral::Stone),mass);
    for d in &before.deposits {if d.mineral!=Mineral::Stone {assert_eq!(after.available(d.mineral),d.remaining_g);}}
    after.validate().unwrap();g.validate().unwrap();
}
#[test]
fn survey_is_persistent_and_remote_queries_require_discovery() {
    let mut g=world();assert!(world_runtime::protocol::query(&g,&["geology".into()]).is_err());
    let at=g.player.position.tile();g.command(Action::Survey{at}).unwrap();
    assert!(world_runtime::protocol::query(&g,&["geology".into()]).is_ok());
    let copy=storage::from_snapshot(&storage::snapshot_bytes(&g).unwrap()).unwrap();assert_eq!(g.player.surveys,copy.player.surveys);
}
#[test]
fn carried_water_reenters_world_with_an_explicit_ledger_entry() {
    let mut g=world();let water=item(&g,"water");let at=g.player.position.tile();let before=g.atlas.total_water();let bag=g.player.inventory.count(water);
    g.command(Action::UseItem{item:water,at}).unwrap();
    assert_eq!(g.atlas.total_water(),before+1);assert_eq!(g.water.returned_l,1);assert_eq!(g.player.inventory.count(water),bag-1);
    assert_eq!(g.water.residual(g.atlas.total_water()),0);g.validate().unwrap();
}
#[test]
fn overfull_soil_rejects_watering_without_debiting_inventory() {
    let mut g=world();let at=g.player.position.tile();let i=g.atlas.index(at).unwrap();let old=g.atlas.cells[i].soil_l;
    g.atlas.cells[i].soil_l=CELL_AREA*1000;g.water.injected_l+=CELL_AREA*1000-old;
    let water=item(&g,"water");let hash=g.checksum();assert!(g.command(Action::UseItem{item:water,at}).is_err());assert_eq!(g.checksum(),hash);
}
#[test]
fn seeded_biomass_comes_from_inventory_and_is_not_instant_mature_growth() {
    let mut g=world();let at=g.player.position.tile();let i=g.atlas.index(at).unwrap();
    let species=g.atlas.cells[i].plants[0].species;
    // Controlled agronomy fixture removes seasonal chance from a sowing invariant test.
    g.atlas.cells[i].habitat=g.catalog.plants[species as usize].habitats[0];
    g.catalog.plants[species as usize].min_temp=-500;g.catalog.plants[species as usize].max_temp=1000;
    g.stream.edit(&g.atlas,at,TileEdit{elevation_dm:None,flags:FLAG_FARM}).unwrap();
    let before=g.atlas.cells[i].plant_mass();let seed=item(&g,"seed");let seeds=g.player.inventory.count(seed);let mass=u64::from(g.catalog.items[seed as usize].mass_g);
    g.command(Action::Plant{species,at}).unwrap();
    assert_eq!(g.atlas.cells[i].plant_mass()-before,mass);assert_eq!(g.ecology.ledger.sown_g,mass);assert_eq!(g.player.inventory.count(seed),seeds-1);
    g.validate().unwrap();
}
#[test]
fn compost_changes_the_growth_fertility_input_and_consumes_material() {
    let mut g=world();let id=item(&g,"compost");g.player.inventory.add(id,1).unwrap();let at=g.player.position.tile();let i=g.atlas.index(at).unwrap();
    g.atlas.cells[i].fertility=500;let organic=g.atlas.cells[i].dead_organic_g;
    g.command(Action::UseItem{item:id,at}).unwrap();assert_eq!(g.atlas.cells[i].fertility,510);
    assert_eq!(g.atlas.cells[i].dead_organic_g,organic+u64::from(g.catalog.items[id as usize].mass_g));assert_eq!(g.player.inventory.count(id),0);
}
#[test]
fn torch_has_fuel_and_a_bounded_expiry() {
    let mut g=world();let torch=item(&g,"torch");let at=g.player.position.tile();let before=g.player.inventory.count(torch);
    g.command(Action::UseItem{item:torch,at}).unwrap();assert_eq!(g.player.inventory.count(torch),before-1);
    assert_eq!(g.player.light_until,g.tick+30*TICKS_PER_MINUTE);
    g.player.inventory.add(torch,1).unwrap();let hash=g.checksum();assert!(g.command(Action::UseItem{item:torch,at}).is_err());assert_eq!(g.checksum(),hash);
}
#[test]
fn replay_covers_social_civic_survey_and_item_actions() {
    let mut g=world();let npc=near_person(&mut g);let base=storage::snapshot_bytes(&g).unwrap();let sequence=g.next_sequence;
    let at=g.player.position.tile();let torch=item(&g,"torch");let water=item(&g,"water");
    for action in [Action::Register{town:0},Action::JoinFaction{faction:2},Action::Donate{town:0,coins:50},
        Action::Talk{npc,topic:Topic::Politics},Action::UseItem{item:water,at},Action::UseItem{item:torch,at},Action::Survey{at}] {g.command(action).unwrap();}
    g.advance(12).unwrap();let tape=ReplayTape::capture(base,sequence,&g).unwrap();
    assert_eq!(tape.play(ReplayBudget::default()).unwrap().checksum(),g.checksum());
}
#[test]
fn new_snapshot_payloads_require_the_exact_runtime_version() {
    let g=world();let mut bytes=storage::snapshot_bytes(&g).unwrap();bytes[8..12].copy_from_slice(&3u32.to_le_bytes());
    assert!(storage::from_snapshot(&bytes).unwrap_err().to_string().contains("unsupported snapshot"));
}
#[test]
fn incompatible_saved_slots_are_not_overwritten() {
    let dir=directory();let path=dir.join("world");let g=world();storage::save(&path,&g).unwrap();let slot=suffix(&path,".slot0");
    let mut bytes=fs::read(&slot).unwrap();bytes[8..12].copy_from_slice(&3u32.to_le_bytes());fs::write(&slot,&bytes).unwrap();
    assert!(storage::save(&path,&g).is_err());assert_eq!(fs::read(&slot).unwrap(),bytes);assert!(!suffix(&path,".lock").exists());fs::remove_dir_all(dir).unwrap();
}
#[test]
fn writer_lock_refuses_overlap_without_removing_another_owners_lock() {
    let dir=directory();fs::create_dir_all(&dir).unwrap();let path=dir.join("world");let lock=suffix(&path,".lock");fs::write(&lock,b"another writer").unwrap();
    assert!(storage::save(&path,&world()).is_err());assert_eq!(fs::read(&lock).unwrap(),b"another writer");assert!(!suffix(&path,".slot0").exists());fs::remove_dir_all(dir).unwrap();
}
#[test]
fn async_save_captures_request_time_state_and_requires_acknowledgement() {
    let dir=directory();let path=dir.join("world");let mut g=world();let expected=g.checksum();let tick=g.tick;
    let mut saver=AsyncSaver::new().unwrap();saver.request(path.clone(),&g).unwrap();
    assert!(saver.is_pending());assert!(saver.request(path.clone(),&g).is_err());g.advance(12).unwrap();
    let outcome=saver.wait().unwrap().unwrap();assert_eq!(outcome.tick,tick);assert_eq!(outcome.result.unwrap(),1);assert!(!saver.is_pending());
    assert_eq!(storage::load(&path).unwrap().checksum(),expected);assert_ne!(g.checksum(),expected);
    drop(saver);fs::remove_dir_all(dir).unwrap();
}
#[test]
fn async_io_failure_is_returned_instead_of_success() {
    let dir=directory();fs::create_dir_all(&dir).unwrap();let file=dir.join("not-a-directory");fs::write(&file,b"occupied").unwrap();
    let mut saver=AsyncSaver::new().unwrap();saver.request(file.join("world"),&world()).unwrap();
    assert!(saver.wait().unwrap().unwrap().result.is_err());drop(saver);fs::remove_dir_all(dir).unwrap();
}
#[test]
fn parser_exposes_new_actions_and_rejects_unknown_policy_or_topic() {
    use world_runtime::protocol::{parse,Request};let g=world();
    for line in ["citizen 0","faction 1","stand","vote 0","tax 25","policy forest on","donate 0 50","talk 1000000 family","give 1000000 bread 1","use water","plant wheat","repair-equipment","survey"] {
        assert!(matches!(parse(&g,line).unwrap(),Some(Request::Action(_))),"{line}");
    }
    assert!(parse(&g,"policy famine on").is_err());assert!(parse(&g,"talk 1000000 imaginary").is_err());
}
#[test]
fn founding_family_parents_precede_children_and_children_do_not_start_old() {
    let g=world();let ids:BTreeSet<_>=g.society.people.iter().map(|p|p.id).collect();assert_eq!(ids.len(),150);
    assert_eq!(g.society.people.iter().filter(|p|!p.adult(0)).count(),90);
    for p in &g.society.people {for id in &p.parents {assert!(g.society.person(*id).unwrap().birth_day<p.birth_day);}}
}
#[test]
fn forest_policy_blocks_player_logging_before_any_material_is_removed() {
    let mut g=world();let at=g.player.position.tile();let i=g.atlas.index(at).unwrap();
    let log=item(&g,"log");let oak=g.catalog.plants.iter().position(|p|p.key=="oak").unwrap() as u16;
    g.atlas.cells[i].plants.push(world_runtime::terrain::PlantPatch{species:oak,biomass_g:100_000,capacity_g:200_000,age_days:100,growth_remainder:0,seed_bank:0});
    g.council.forest_protection=true;let hash=g.checksum();
    assert!(g.command(Action::Gather{at,item:Some(log),quantity:1}).is_err());assert_eq!(g.checksum(),hash);
}
#[test]
fn repair_consumes_inputs_and_cannot_be_repeated_on_an_intact_item() {
    let mut g=world();let knife=item(&g,"knife");let iron=item(&g,"iron");g.command(Action::Equip{item:knife}).unwrap();
    g.player.equipment.as_mut().unwrap().durability=g.catalog.items[knife as usize].durability-1;g.player.inventory.add(iron,1).unwrap();
    let door=g.economy.buildings.iter().find(|b|b.settlement==0&&b.station=="forge").unwrap().door;
    g.player.position=Position::at(door);
    let n=g.player.inventory.count(iron);g.command(Action::RepairEquipment).unwrap();assert_eq!(g.player.inventory.count(iron),n-1);
    assert_eq!(g.player.equipment.as_ref().unwrap().durability,g.catalog.items[knife as usize].durability);
    let hash=g.checksum();assert!(g.command(Action::RepairEquipment).is_err());assert_eq!(g.checksum(),hash);
}
