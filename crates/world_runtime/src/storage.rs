//! Two-generation crash recovery and bounded deterministic replay. Checksums are not signatures.
use std::{fs::{self,File,OpenOptions},io::{Read,Write},path::{Path,PathBuf}};
use crate::{actions::RecordedAction,codec::{Binary,Reader,MAX_SAVE_BYTES},game::{Game,RUNTIME_VERSION},Error,Result};
const SNAPSHOT_MAGIC:&[u8;8]=b"LPWSTAT\0";
const SAVE_MAGIC:&[u8;8]=b"LPWSAVE\0";
const REPLAY_MAGIC:&[u8;8]=b"LPWRPLY\0";
const HEADER_BYTES:usize=36;

pub fn snapshot_bytes(game:&Game)->Result<Vec<u8>> {
    game.validate()?;let mut bytes=Vec::new();bytes.extend_from_slice(SNAPSHOT_MAGIC);RUNTIME_VERSION.encode(&mut bytes);game.encode(&mut bytes);
    if bytes.len()>MAX_SAVE_BYTES-HEADER_BYTES {return Err(Error::invalid("snapshot payload exceeds the storage budget"));}Ok(bytes)
}
pub fn from_snapshot(bytes:&[u8])->Result<Game> {
    let mut r=Reader::new(bytes)?;
    if r.take(8)?!=SNAPSHOT_MAGIC||u32::decode(&mut r)?!=RUNTIME_VERSION {return Err(Error::invalid("unsupported snapshot payload; use a matching runtime or explicit migration"));}
    let game=Game::decode(&mut r)?;r.finish()?;game.validate()?;Ok(game)
}
fn pack(magic:&[u8;8],generation:u64,payload:&[u8])->Result<Vec<u8>> {
    if payload.len()>MAX_SAVE_BYTES-HEADER_BYTES {return Err(Error::invalid("file exceeds size budget"));}
    let mut bytes=Vec::with_capacity(HEADER_BYTES+payload.len());bytes.extend_from_slice(magic);
    RUNTIME_VERSION.encode(&mut bytes);generation.encode(&mut bytes);(payload.len() as u64).encode(&mut bytes);
    sim_core::checksum64(payload.iter().copied()).encode(&mut bytes);bytes.extend_from_slice(payload);Ok(bytes)
}
fn unpack<'a>(bytes:&'a [u8],magic:&[u8;8])->Result<(u64,&'a [u8])> {
    unpack_version(bytes,magic,RUNTIME_VERSION)
}
fn unpack_version<'a>(bytes:&'a [u8],magic:&[u8;8],version:u32)->Result<(u64,&'a [u8])> {
    let mut r=Reader::new(bytes)?;
    if r.take(8)?!=magic {return Err(Error::invalid("unrecognized file header"));}
    if u32::decode(&mut r)?!=version {return Err(Error::invalid("unsupported simulation version; migration is required"));}
    let generation=u64::decode(&mut r)?;let len=usize::try_from(u64::decode(&mut r)?).map_err(|_|Error::invalid("file length overflow"))?;
    let expected=u64::decode(&mut r)?;let payload=r.take(len)?;r.finish()?;
    if sim_core::checksum64(payload.iter().copied())!=expected {return Err(Error::invalid("file checksum mismatch"));}
    Ok((generation,payload))
}
fn read_bounded(path:&Path)->Result<Vec<u8>> {
    let f=File::open(path)?;let size=f.metadata()?.len();
    if size>MAX_SAVE_BYTES as u64 {return Err(Error::invalid("file exceeds 256 MiB"));}
    let mut bytes=Vec::with_capacity((size as usize).min(1024*1024));
    f.take(MAX_SAVE_BYTES as u64+1).read_to_end(&mut bytes)?;
    if bytes.len()>MAX_SAVE_BYTES {return Err(Error::invalid("file grew beyond size budget"));}Ok(bytes)
}
fn suffix(path:&Path,value:&str)->PathBuf {let mut name=path.as_os_str().to_os_string();name.push(value);PathBuf::from(name)}
fn slots(path:&Path)->[PathBuf;2] {[suffix(path,".slot0"),suffix(path,".slot1")]}
pub struct LoadReport {pub game:Game,pub generation:u64,pub recovered:bool,pub source:PathBuf}
pub fn load_report(path:&Path)->Result<LoadReport> {
    let mut valid=Vec::new();let mut invalid=Vec::new();
    for candidate in slots(path) {
        if !candidate.exists() {continue;}
        let result=(||{let bytes=read_bounded(&candidate)?;let (generation,payload)=unpack(&bytes,SAVE_MAGIC)?;Ok::<_,Error>((generation,from_snapshot(payload)?))})();
        match result {Ok((generation,game))=>valid.push((generation,game,candidate)),Err(e)=>invalid.push(format!("{}: {e}",candidate.display()))}
    }
    valid.sort_by_key(|(generation,_,_)|*generation);
    let Some((generation,game,source))=valid.pop() else {return Err(Error::invalid(format!("no valid snapshot generation at {}. {}",path.display(),invalid.join("; "))));};
    Ok(LoadReport{game,generation,recovered:!invalid.is_empty(),source})
}
pub fn load(path:&Path)->Result<Game> {Ok(load_report(path)?.game)}
pub fn save(path:&Path,game:&Game)->Result<u64> {
    save_payload(path,&snapshot_bytes(game)?)
}
/// Portable bytes for browser storage/downloads, using the identical native save envelope.
/// The browser owns its IndexedDB transaction; this function does not write files or spawn threads.
pub fn export_save_bytes(game:&Game)->Result<Vec<u8>> {
    pack(SAVE_MAGIC,1,&snapshot_bytes(game)?)
}
/// Validate checksum, schema and world invariants before the caller replaces its live world.
pub fn import_save_bytes(bytes:&[u8])->Result<Game> {
    let (_,payload)=unpack(bytes,SAVE_MAGIC)?;
    from_snapshot(payload)
}
fn save_payload(path:&Path,payload:&[u8])->Result<u64> {
    let _writer=WriterLock::acquire(path)?;
    let names=slots(path);let mut generations=[None,None];
    for (i,p) in names.iter().enumerate() {
        if let Ok(bytes)=read_bounded(p) {
            if bytes.len()>=12 && &bytes[..8]==SAVE_MAGIC&&u32::from_le_bytes(bytes[8..12].try_into().expect("header length"))!=RUNTIME_VERSION {
                return Err(Error::invalid("existing save belongs to a different runtime; choose a new save path"));
            }
            if let Ok((generation,data))=unpack(&bytes,SAVE_MAGIC) {if from_snapshot(data).is_ok() {generations[i]=Some(generation);}}
        }
    }
    let newest=generations.iter().flatten().copied().max().unwrap_or(0);
    let generation=newest.checked_add(1).ok_or_else(||Error::invalid("snapshot generation exhausted"))?;
    let slot=if generations[0].is_none() {0}else if generations[1].is_none() {1}else if generations[0]<=generations[1] {0}else{1};
    let bytes=pack(SAVE_MAGIC,generation,payload)?;
    publish(&names[slot],&bytes)?;Ok(generation)
}
/// An exclusive per-save write lease. Stale locks are not silently broken after a crash.
struct WriterLock {path:PathBuf,file:Option<File>}
impl WriterLock {
    fn acquire(base:&Path)->Result<Self> {
        let path=suffix(base,".lock");
        if let Some(parent)=path.parent().filter(|p|!p.as_os_str().is_empty()) {fs::create_dir_all(parent)?;}
        let mut file=OpenOptions::new().write(true).create_new(true).open(&path)
            .map_err(|e|Error::invalid(format!("cannot acquire save writer lock {}: {e}; another writer or a stale lock may exist",path.display())))?;
        if let Err(error)=writeln!(file,"pid={} runtime={}",std::process::id(),RUNTIME_VERSION) {
            drop(file);let _=fs::remove_file(&path);return Err(error.into());
        }
        Ok(Self{path,file:Some(file)})
    }
}
impl Drop for WriterLock {
    fn drop(&mut self) {
        drop(self.file.take());let _=fs::remove_file(&self.path);
    }
}
fn publish(path:&Path,bytes:&[u8])->Result<()> {
    let parent=path.parent().filter(|p|!p.as_os_str().is_empty()).unwrap_or_else(||Path::new("."));fs::create_dir_all(parent)?;
    let nonce=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|_|Error::invalid("host clock predates epoch"))?.as_nanos();
    let temp=suffix(path,&format!(".tmp-{}-{nonce}",std::process::id()));
    let result=(||{
        let mut f=OpenOptions::new().write(true).create_new(true).open(&temp)?;f.write_all(bytes)?;f.sync_all()?;drop(f);
        // The other generation remains intact even on platforms without rename-overwrite.
        if path.exists() {fs::remove_file(path)?;}fs::rename(&temp,path)?;
        #[cfg(unix)] {File::open(parent)?.sync_all()?;}
        Ok::<_,Error>(())
    })();
    if result.is_err() {let _=fs::remove_file(&temp);}result
}
#[derive(Debug,Clone)]
pub struct ReplayTape {pub base:Vec<u8>,pub actions:Vec<RecordedAction>,pub final_tick:u64,pub final_checksum:u64}
impl Binary for ReplayTape {
    fn encode(&self,out:&mut Vec<u8>) {
        (self.base.len() as u64).encode(out);out.extend_from_slice(&self.base);
        self.actions.encode(out);self.final_tick.encode(out);self.final_checksum.encode(out);
    }
    fn decode(r:&mut Reader<'_>)->Result<Self> {
        let len=usize::try_from(u64::decode(r)?).map_err(|_|Error::invalid("replay base length overflow"))?;
        if len>MAX_SAVE_BYTES {return Err(Error::invalid("replay base exceeds size budget"));}
        let base=r.take(len)?.to_vec();let actions=Vec::<RecordedAction>::decode(r)?;
        if actions.len()>crate::game::MAX_ACTIONS {return Err(Error::invalid("too many replay commands"));}
        Ok(Self{base,actions,final_tick:u64::decode(r)?,final_checksum:u64::decode(r)?})
    }
}
#[derive(Debug,Clone,Copy)]
pub struct ReplayBudget {pub ticks:u64,pub actions:usize,pub cell_steps:u64}
impl Default for ReplayBudget {fn default()->Self {Self{ticks:1_000_000,actions:100_000,cell_steps:1_000_000_000}}}
impl ReplayTape {
    pub fn capture(base:Vec<u8>,start_sequence:u64,game:&Game)->Result<Self> {
        let origin=from_snapshot(&base)?;
        if origin.next_sequence!=start_sequence||origin.tick>game.tick {return Err(Error::invalid("recording base does not match the action segment"));}
        let actions=game.actions.iter().filter(|a|a.sequence>=start_sequence).cloned().collect();
        Ok(Self{base,actions,final_tick:game.tick,final_checksum:game.checksum()})
    }
    pub fn play(&self,budget:ReplayBudget)->Result<Game> {
        let mut game=from_snapshot(&self.base)?;
        let elapsed=self.final_tick.checked_sub(game.tick).ok_or_else(||Error::invalid("replay ends before its base"))?;
        if elapsed>budget.ticks||self.actions.len()>budget.actions {return Err(Error::invalid("replay time or action budget exceeded"));}
        let cells=((u64::from(game.settings.active_radius)*2+1).pow(2))*4096;
        let work=u128::from(elapsed/6)*u128::from(cells)+(self.actions.len() as u128)*(game.atlas.cells.len() as u128+u128::from(cells));
        if work>u128::from(budget.cell_steps) {return Err(Error::invalid("replay cell-work budget exceeded"));}
        for event in &self.actions {
            if event.tick<game.tick||event.tick>self.final_tick||event.sequence!=game.next_sequence {return Err(Error::invalid("replay action ordering is invalid"));}
            advance_to(&mut game,event.tick)?;game.command(event.action.clone())?;
        }
        advance_to(&mut game,self.final_tick)?;game.validate()?;
        if game.checksum()!=self.final_checksum {return Err(Error::invalid("replay final state differs from recorded state"));}Ok(game)
    }
    pub fn write(&self,path:&Path)->Result<()> {let mut data=Vec::new();self.encode(&mut data);publish(path,&pack(REPLAY_MAGIC,0,&data)?) }
    pub fn read(path:&Path)->Result<Self> {
        let bytes=read_bounded(path)?;let (_,payload)=unpack(&bytes,REPLAY_MAGIC)?;
        let mut r=Reader::new(payload)?;let replay=Self::decode(&mut r)?;r.finish()?;Ok(replay)
    }
}
pub fn advance_to(game:&mut Game,tick:u64)->Result<()> {
    if tick<game.tick {return Err(Error::invalid("cannot advance backwards"));}
    while game.tick<tick {game.advance((tick-game.tick).min(60_000))?;}Ok(())
}

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn envelope_rejects_corruption_and_trailing_bytes() {
        let mut bytes=pack(SAVE_MAGIC,1,b"payload").unwrap();assert_eq!(unpack(&bytes,SAVE_MAGIC).unwrap().1,b"payload");
        *bytes.last_mut().unwrap()^=1;assert!(unpack(&bytes,SAVE_MAGIC).is_err());
        let mut bytes=pack(SAVE_MAGIC,1,b"payload").unwrap();bytes.push(0);assert!(unpack(&bytes,SAVE_MAGIC).is_err());
    }
}

/// The worker owns serialized bytes, not a mutable world. At most one save is in flight.
/// Capturing/validating the snapshot is synchronous; filesystem work is off the render loop.
pub struct SaveOutcome {pub tick:u64,pub result:Result<u64>}
struct SaveRequest {path:PathBuf,tick:u64,payload:Vec<u8>}
pub struct AsyncSaver {
    requests:Option<std::sync::mpsc::SyncSender<SaveRequest>>,
    replies:std::sync::mpsc::Receiver<SaveOutcome>,
    worker:Option<std::thread::JoinHandle<()>>,
    pending:bool,
}
impl AsyncSaver {
    pub fn new()->Result<Self> {
        let (requests,inbox)=std::sync::mpsc::sync_channel::<SaveRequest>(1);
        let (outbox,replies)=std::sync::mpsc::channel();
        let worker=std::thread::Builder::new().name("lpw-save-writer".into()).spawn(move || {
            while let Ok(request)=inbox.recv() {
                let result=save_payload(&request.path,&request.payload);
                if outbox.send(SaveOutcome{tick:request.tick,result}).is_err() {break;}
            }
        })?;
        Ok(Self{requests:Some(requests),replies,worker:Some(worker),pending:false})
    }
    pub fn is_pending(&self)->bool {self.pending}
    pub fn request(&mut self,path:PathBuf,game:&Game)->Result<()> {
        if self.pending {return Err(Error::invalid("a save is already in flight; consume its result first"));}
        let request=SaveRequest{path,tick:game.tick,payload:snapshot_bytes(game)?};
        self.requests.as_ref().ok_or_else(||Error::invalid("save worker is closed"))?.try_send(request)
            .map_err(|_|Error::invalid("save worker is busy or disconnected"))?;
        self.pending=true;Ok(())
    }
    pub fn poll(&mut self)->Result<Option<SaveOutcome>> {
        if !self.pending {return Ok(None);}
        match self.replies.try_recv() {
            Ok(outcome)=>{self.pending=false;Ok(Some(outcome))},
            Err(std::sync::mpsc::TryRecvError::Empty)=>Ok(None),
            Err(std::sync::mpsc::TryRecvError::Disconnected)=>{self.pending=false;Err(Error::invalid("save worker exited before acknowledging the write"))},
        }
    }
    pub fn wait(&mut self)->Result<Option<SaveOutcome>> {
        if !self.pending {return Ok(None);}
        let result=self.replies.recv().map_err(|_|Error::invalid("save worker exited before acknowledging the write"));
        self.pending=false;result.map(Some)
    }
    /// Call explicitly before loading or leaving. Dropping the worker is not evidence of success.
    pub fn flush(&mut self)->Result<()> {
        if let Some(outcome)=self.wait()? {outcome.result?;}Ok(())
    }
}
impl Drop for AsyncSaver {
    fn drop(&mut self) {
        drop(self.requests.take());
        if let Some(worker)=self.worker.take() {let _=worker.join();}
    }
}

/// Explicit conversion of the complete v6 schema. Replays require the original runtime.
/// This keeps the original files untouched and starts a new command-recording segment.
pub fn migrate_v6_snapshot(bytes:&[u8])->Result<Game> {migrate_old_snapshot(bytes,6)}
pub fn migrate_v7_snapshot(bytes:&[u8])->Result<Game> {migrate_old_snapshot(bytes,7)}
fn migrate_old_snapshot(bytes:&[u8],version:u32)->Result<Game> {
    let mut r=Reader::new(bytes)?;
    if r.take(8)?!=SNAPSHOT_MAGIC||u32::decode(&mut r)?!=version {
        return Err(Error::invalid("migration input does not match the explicitly selected legacy schema"));
    }
    let mut game=match version {6=>Game::decode_v6(&mut r)?,7=>Game::decode_v7(&mut r)?,_=>return Err(Error::invalid("unsupported migration source"))};
    r.finish()?;
    for event in &game.actions {
        let mut encoded=Vec::new();event.action.encode(&mut encoded);
        let max_tag=if version==6{48}else{58};
        if encoded.first().is_none_or(|tag|*tag>max_tag)||matches!(event.action,crate::Action::Talk{topic:crate::civic::Topic::Promises,..}) {
            return Err(Error::invalid("legacy snapshot contains a newer command"));
        }
    }
    game.validate()?;game.actions.clear();game.validate()?;Ok(game)
}
#[derive(Debug)]
pub struct MigrationReport {pub source:PathBuf,pub source_generation:u64,pub recovered:bool,pub new_generation:u64}

pub fn migrate_v6_save(source:&Path,destination:&Path)->Result<MigrationReport> {migrate_old_save(source,destination,6)}
pub fn migrate_v7_save(source:&Path,destination:&Path)->Result<MigrationReport> {migrate_old_save(source,destination,7)}
fn migrate_old_save(source:&Path,destination:&Path,version:u32)->Result<MigrationReport> {
    if source==destination{return Err(Error::invalid("migration needs a different destination path"));}
    let mut valid=Vec::new();let mut invalid=0;
    for path in slots(source) {
        if !path.exists(){continue;}
        let parsed=(||{
            let bytes=read_bounded(&path)?;
            let (generation,payload)=unpack_version(&bytes,SAVE_MAGIC,version)?;
            Ok::<_,Error>((generation,migrate_old_snapshot(payload,version)?))
        })();
        match parsed {Ok((generation,game))=>valid.push((generation,game,path)),Err(_)=>invalid+=1}
    }
    valid.sort_by_key(|(generation,_,_)|*generation);
    let Some((generation,game,path))=valid.pop()else{return Err(Error::invalid("no valid selected-version save generation to migrate"));};
    let payload=snapshot_bytes(&game)?;
    let _lock=WriterLock::acquire(destination)?;
    let names=slots(destination);
    if names.iter().any(|p|p.exists()){return Err(Error::invalid("migration destination must have no existing save slots"));}
    let bytes=pack(SAVE_MAGIC,1,&payload)?;
    publish(&names[0],&bytes)?;
    Ok(MigrationReport{source:path,source_generation:generation,recovered:invalid>0,new_generation:1})
}
