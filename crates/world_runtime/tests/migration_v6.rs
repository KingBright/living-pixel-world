//! Independent old-schema encoder checks the migration contract, not file-header patching.
//! The real 0.6/0.7 binary fixture still needs to be produced by those releases during acceptance.
use std::{fs,path::PathBuf,sync::atomic::{AtomicU64,Ordering}};
use world_runtime::{codec::Binary,storage,Action,Game,Settings};
fn old_game()->Game{Game::new(Settings{seed:42,size_m:1024,active_radius:0,sandbox:false}).unwrap()}
fn old_payload(g:&Game)->Vec<u8> {
    let mut out=b"LPWSTAT\0".to_vec();6u32.encode(&mut out);
    macro_rules! fields {($($f:ident),*)=>{$(g.$f.encode(&mut out);)*};}
    fields!(objectives,work,waterworks,scenario,settings,tick,catalog,atlas,stream,weather,ecology,economy,society,quests,player,council,structures,loot,projectiles,water,initial_coins,next_id,events,actions,next_sequence);
    out
}
fn old_envelope(g:&Game,generation:u64)->Vec<u8>{
    let payload=old_payload(g);let mut out=b"LPWSAVE\0".to_vec();6u32.encode(&mut out);generation.encode(&mut out);
    (payload.len() as u64).encode(&mut out);sim_core::checksum64(payload.iter().copied()).encode(&mut out);out.extend(payload);out
}
struct Temp(PathBuf);
impl Temp{fn new()->Self{static N:AtomicU64=AtomicU64::new(0);let path=std::env::temp_dir().join(format!("lpw-v8-migrate-{}-{}",std::process::id(),N.fetch_add(1,Ordering::Relaxed)));fs::create_dir(&path).unwrap();Self(path)}}
impl Drop for Temp{fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}
#[test] fn migration_retains_old_world_and_creates_empty_new_systems(){
    let mut g=old_game();g.command(Action::Move{dx:0,dy:0}).unwrap();let mut migrated=storage::migrate_v6_snapshot(&old_payload(&g)).unwrap();
    assert_eq!(migrated.player,g.player);assert_eq!(migrated.tick,g.tick);assert!(migrated.autonomy.approach.is_none());assert!(migrated.ateliers.orders.is_empty());assert!(migrated.actions.is_empty());
    g.actions.clear();assert_eq!(migrated.checksum(),g.checksum());migrated.command(Action::Move{dx:0,dy:0}).unwrap();migrated.validate().unwrap();
}
#[test] fn truncated_extra_or_wrong_version_payloads_are_rejected(){
    let g=old_game();let data=old_payload(&g);assert!(storage::migrate_v6_snapshot(&data[..data.len()-1]).is_err());
    let mut extra=data.clone();extra.push(0);assert!(storage::migrate_v6_snapshot(&extra).is_err());
    let mut version=data;version[8..12].copy_from_slice(&5u32.to_le_bytes());assert!(storage::migrate_v6_snapshot(&version).is_err());
}
#[test] fn legacy_snapshot_cannot_smuggle_a_new_action(){
    let mut g=old_game();g.command(Action::StopApproach).unwrap();assert!(storage::migrate_v6_snapshot(&old_payload(&g)).is_err());
}
#[test] fn converting_save_uses_latest_valid_generation_and_never_overwrites_original(){
    let temp=Temp::new();let source=temp.0.join("old");let destination=temp.0.join("new");let g=old_game();let bytes=old_envelope(&g,5);
    fs::write(temp.0.join("old.slot0"),&bytes).unwrap();fs::write(temp.0.join("old.slot1"),b"corrupted").unwrap();
    let report=storage::migrate_v6_save(&source,&destination).unwrap();assert_eq!(report.source_generation,5);assert!(report.recovered);
    assert_eq!(fs::read(temp.0.join("old.slot0")).unwrap(),bytes);let restored=storage::load(&destination).unwrap();assert_eq!(restored.checksum(),g.checksum());
    assert!(storage::migrate_v6_save(&source,&destination).is_err());assert!(storage::migrate_v6_save(&source,&source).is_err());
}
#[test] fn normal_load_does_not_silently_convert_an_old_file(){let g=old_game();assert!(storage::from_snapshot(&old_payload(&g)).is_err());}
