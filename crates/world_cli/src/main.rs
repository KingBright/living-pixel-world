//! Headless runner and line-oriented agent interface. All mutations go through Game::command.
#![forbid(unsafe_code)]
use std::{collections::{BTreeMap,BTreeSet},env,fs,io::{self,BufRead,Write},path::Path,time::Instant};
use world_runtime::{Game,Settings,Error,Result};
use world_runtime::{content::Catalog,protocol::{self,Request},storage::{self,ReplayTape,ReplayBudget}};
use world_view::{Frame,UiState};

const USAGE:&str="Living Pixel World 0.9 source candidate\n\nworld_cli new [--seed 42 --size 8000 --radius 1 --save saves/valley]\nworld_cli shell [--load saves/valley] [world options]\nworld_cli run examples/smoke.lpw [world options]\nworld_cli render saves/valley frame.bmp\nworld_cli replay recording.lpwr [--ticks 1000000 --work 1000000000]\nworld_cli soak --days 1 [world options] [--save saves/soak]\nworld_cli content [assets/catalog]\nworld_cli migrate-v6 OLD_SAVE_BASE NEW_SAVE_BASE\nworld_cli migrate-v7 OLD_SAVE_BASE NEW_SAVE_BASE\n\nWorld options: --seed N --size METRES --radius 0|1|2 --sandbox --catalog DIR --scenario NAME_OR_TSV\nAll query/mutation replies are one JSON object per line. No shell execution.\nRead-only targets, activity, guide, offer ACTION and goals explain decisions. wait-safe / wait-work-safe / wait-goal-safe share the native safety-wait policy. until-goal KEY MAX_MINUTES advances with a finite budget. Use the in-session help command for the command language. Paths are local.\nSnapshots use PATH.slot0 and PATH.slot1. The CLI never silently chooses a new seed.";

#[derive(Default)]
struct Arguments {positional:Vec<String>,values:BTreeMap<String,String>,flags:BTreeSet<String>}
impl Arguments {
    fn parse()->Result<Self> {
        let mut args=env::args().skip(1);let mut result=Self::default();
        while let Some(arg)=args.next() {
            if ["--sandbox","--help"].contains(&arg.as_str()) {result.flags.insert(arg);}
            else if arg.starts_with("--") {
                if !["--seed","--size","--radius","--save","--load","--catalog","--days","--ticks","--work","--scenario"].contains(&arg.as_str()) {return Err(Error::invalid(format!("unknown option {arg}")));}
                let value=args.next().ok_or_else(||Error::invalid(format!("missing value after {arg}")))?;
                if result.values.insert(arg.clone(),value).is_some() {return Err(Error::invalid(format!("duplicate option {arg}")));}
            }else{result.positional.push(arg);}
        }
        Ok(result)
    }
    fn value<T:std::str::FromStr>(&self,key:&str,default:T)->Result<T> {
        self.values.get(key).map(|s|s.parse().map_err(|_|Error::invalid(format!("invalid value for {key}")))).unwrap_or(Ok(default))
    }
    fn world(&self)->Result<Game> {
        if let Some(path)=self.values.get("--load") {if self.values.contains_key("--scenario") {return Err(Error::invalid("--scenario configures a new world; it cannot reset a loaded save"));}return storage::load(Path::new(path));}
        let settings=Settings{seed:self.value("--seed",42)?,size_m:self.value("--size",8000)?,active_radius:self.value("--radius",1)?,sandbox:self.flags.contains("--sandbox")};
        let catalog=match self.values.get("--catalog") {Some(p)=>Catalog::from_directory(Path::new(p))?,None=>Catalog::builtin()?};
        if let Some(scenario)=self.values.get("--scenario") {world_runtime::scenarios::ScenarioDefinition::select(scenario)?.instantiate(settings,catalog)}else{Game::with_catalog(settings,catalog)}
    }
}
struct Session {game:Game,base:Vec<u8>,start_sequence:u64}
impl Session {
    fn new(game:Game)->Result<Self> {let base=storage::snapshot_bytes(&game)?;let start_sequence=game.next_sequence;Ok(Self{game,base,start_sequence})}
    fn checkpoint(&mut self,path:&Path)->Result<String> {
        // Save the old segment before compacting. A failed write leaves the live log intact.
        let generation=storage::save(path,&self.game)?;
        self.game.actions.clear();self.base=storage::snapshot_bytes(&self.game)?;self.start_sequence=self.game.next_sequence;
        Ok(format!("Saved generation {generation}; started a new in-memory recording segment."))
    }
    fn execute(&mut self,request:Request)->Result<String> {
        match request {
            Request::SafeWait(spec)=>{
                let mut wait=world_runtime::session::BoundedWait::begin(&self.game,spec)?;
                while wait.stop.is_none(){wait.pump(&mut self.game,240);}
                let stop=wait.stop.as_ref().expect("wait ended");
                let message=format!("{} | elapsed ticks {} | world tick {}",stop.describe(false),self.game.tick.saturating_sub(wait.start_tick),self.game.tick);
                if stop.success(){Ok(message)}else{Err(Error::invalid(message))}
            }
            Request::Action(action)=>self.game.command(action),
            Request::Advance(ticks)=>{
                if ticks>1_000_000 {return Err(Error::invalid("per-command tick budget is 1000000; use soak for long runs"));}
                let target=self.game.tick.checked_add(ticks).ok_or_else(||Error::invalid("tick overflow"))?;
                storage::advance_to(&mut self.game,target)?;Ok(format!("Advanced {ticks} ticks."))
            }
            Request::AwaitGoal{key,ticks}=>{
                let target=self.game.tick.checked_add(ticks).ok_or_else(||Error::invalid("tick overflow"))?;
                loop {
                    if self.game.objectives.entries.iter().any(|o|o.key==key&&o.completed_tick.is_some()) {return Ok(format!("Observed goal {key} at tick {}.",self.game.tick));}
                    if self.game.tick>=target {
                        let hint=self.game.objectives.entries.iter().find(|o|o.key==key).map_or("Goal missing".into(),|o|world_runtime::interaction_protocol::goal_hint(&self.game,o,false));
                        return Err(Error::invalid(format!("goal {key} not reached within the explicit budget; world remains at tick {}. {hint}",self.game.tick)));
                    }
                    self.game.advance((target-self.game.tick).min(120))?;
                }
            }
            Request::Query(args)=>protocol::query(&self.game,&args),
            Request::Save(path)=>Ok(format!("Saved generation {}.",storage::save(Path::new(&path),&self.game)?)),
            Request::Load(path)=>{
                let report=storage::load_report(Path::new(&path))?;let message=format!("Loaded generation {}. Recovered: {}.",report.generation,report.recovered);
                *self=Session::new(report.game)?;Ok(message)
            }
            Request::Checkpoint(path)=>self.checkpoint(Path::new(&path)),
            Request::Render(path)=>{let mut frame=Frame::new();world_view::render(&self.game,&UiState::default(),&mut frame);frame.write_bmp(path)?;Ok("Wrote the current game frame.".into())}
            Request::Replay(path)=>{ReplayTape::capture(self.base.clone(),self.start_sequence,&self.game)?.write(Path::new(&path))?;Ok("Wrote bounded recording with its starting snapshot.".into())}
            Request::Verify=>{self.game.validate()?;Ok("Structural, water and currency invariants hold for this state.".into())}
            Request::Assert(condition)=>{
                let holds=match condition.as_str() {"water"=>self.game.water.residual(self.game.atlas.total_water())==0,"coins"=>self.game.coin_total()==self.game.initial_coins,"goals"=>self.game.objectives.all_complete(),"alive"=>self.game.player.hp>0,"work"=>!self.game.work.orders.is_empty()&&self.game.work.orders.values().all(|j|j.status==world_runtime::work::WorkStatus::Completed),"irrigation"=>self.game.waterworks.channels.values().any(|c|c.transferred_l>0),key if key.starts_with("goal:")=>self.game.objectives.entries.iter().any(|o|o.key==&key[5..]&&o.completed_tick.is_some()),
                    key if key.starts_with("pending:")=>self.game.objectives.entries.iter().any(|o|o.key==&key[8..]&&o.completed_tick.is_none()),
                    _=>return Err(Error::invalid("unknown assertion"))};
                if !holds {return Err(Error::invalid(format!("assertion failed: {condition}")));}Ok(format!("Assertion holds: {condition}"))
            }
        }
    }
    fn line(&mut self,line:&str)->Result<()> {
        let Some(request)=protocol::parse(&self.game,line)? else {return Ok(());};
        if let Request::Query(args)=&request {if args.first().is_some_and(|x|x=="status") {println!("{{\"ok\":true,\"state\":{}}}",protocol::status(&self.game));return Ok(());}}
        if let Request::Query(args)=&request {if args.first().is_some_and(|x|protocol::structured(x)) {
            let data=protocol::query(&self.game,args)?;
            println!("{{\"ok\":true,\"tick\":{},\"data\":{}}}",self.game.tick,data);return Ok(());
        }}
        let response=self.execute(request)?;
        println!("{{\"ok\":true,\"tick\":{},\"message\":{}}}",self.game.tick,protocol::quote(&response));Ok(())
    }
}
fn run()->Result<()> {
    let args=Arguments::parse()?;
    if args.flags.contains("--help")||args.positional.is_empty() {println!("{USAGE}");return Ok(());}
    let command=args.positional[0].as_str();
    match command {
        "new"=>{
            if args.positional.len()!=1 {return Err(Error::invalid("new does not take positional arguments"));}
            let game=args.world()?;
            if let Some(path)=args.values.get("--save") {let generation=storage::save(Path::new(path),&game)?;eprintln!("Saved generation {generation}.");}
            println!("{}",protocol::status(&game));
        }
        "shell"|"run"=>{
            let mut session=Session::new(args.world()?)?;
            if command=="run" {
                if args.positional.len()!=2 {return Err(Error::invalid("run requires one .lpw scenario file"));}
                let path=&args.positional[1];let metadata=fs::metadata(path)?;
                if metadata.len()>2*1024*1024 {return Err(Error::invalid("scenario exceeds 2 MiB"));}
                let script=fs::read_to_string(path)?;
                for (index,line) in script.lines().enumerate() {session.line(line).map_err(|e|Error::invalid(format!("{path}:{}: {e}",index+1)))?;}
            }else{
                if args.positional.len()!=1 {return Err(Error::invalid("shell does not take positional arguments"));}
                eprintln!("Living Pixel World command session. help lists commands; quit ends the session.");
                // A byte-limited line reader prevents a pipe from allocating an unbounded command.
                let input=io::stdin();let mut reader=input.lock();
                loop {
                    let mut bytes=Vec::new();let mut overflow=false;
                    loop {
                        let available=reader.fill_buf()?;if available.is_empty(){break;}
                        let end=available.iter().position(|&b|b==b'\n').map(|i|i+1).unwrap_or(available.len());
                        if bytes.len()+end<=65536 {bytes.extend_from_slice(&available[..end]);}else{overflow=true;}
                        let newline=available[end-1]==b'\n';reader.consume(end);if newline{break;}
                    }
                    if overflow {println!("{{\"ok\":false,\"error\":\"command exceeds 64 KiB\"}}");continue;}
                    if bytes.is_empty(){break;}
                    let line=match std::str::from_utf8(&bytes){Ok(v)=>v,Err(_)=>{println!("{{\"ok\":false,\"error\":\"command must be UTF-8\"}}");continue;}};
                    if line.trim()=="quit" {break;}
                    if let Err(error)=session.line(line) {println!("{{\"ok\":false,\"error\":{}}}",protocol::quote(&error.to_string()));}
                    io::stdout().flush()?;
                }
            }
            if let Some(path)=args.values.get("--save") {storage::save(Path::new(path),&session.game)?;}
        }
        "migrate-v6"|"migrate-v7"=>{
            if args.positional.len()!=3{return Err(Error::invalid("migration requires OLD_SAVE_BASE NEW_SAVE_BASE"));}
            let source_version=if command=="migrate-v6"{6}else{7};
            let migrate=if source_version==6{storage::migrate_v6_save}else{storage::migrate_v7_save};
            let result=migrate(Path::new(&args.positional[1]),Path::new(&args.positional[2]))?;
            println!("{{\"migrated\":true,\"from_version\":{},\"to_version\":8,\"source_generation\":{},\"recovered\":{},\"new_generation\":{}}}",source_version,result.source_generation,result.recovered,result.new_generation);
        }
        "render"=>{
            if args.positional.len()!=3 {return Err(Error::invalid("render requires SAVE_BASE FRAME.bmp"));}
            let game=storage::load(Path::new(&args.positional[1]))?;let mut frame=Frame::new();
            world_view::render(&game,&UiState::default(),&mut frame);frame.write_bmp(&args.positional[2])?;
        }
        "replay"=>{
            if args.positional.len()!=2 {return Err(Error::invalid("replay requires a recording file"));}
            let tape=ReplayTape::read(Path::new(&args.positional[1]))?;
            let game=tape.play(ReplayBudget{ticks:args.value("--ticks",1_000_000)?,actions:100_000,cell_steps:args.value("--work",1_000_000_000)?})?;
            println!("{{\"replay_matched\":true,\"state\":{}}}",protocol::status(&game));
        }
        "content"=>{
            if args.positional.len()>2 {return Err(Error::invalid("content accepts one optional directory"));}
            let c=if let Some(path)=args.positional.get(1) {Catalog::from_directory(Path::new(path))?}else{Catalog::builtin()?};c.validate()?;
            println!("{{\"items\":{},\"recipes\":{},\"plants\":{},\"animals\":{},\"anchors\":{},\"fingerprint\":\"{:016x}\"}}",c.items.len(),c.recipes.len(),c.plants.len(),c.animals.len(),c.anchors.len(),c.fingerprint);
        }
        "soak"=>{
            if args.positional.len()!=1 {return Err(Error::invalid("soak uses named options"));}
            let days:u64=args.value("--days",1)?;if days==0||days>2400 {return Err(Error::invalid("days must be 1..=2400 (twenty 120-day game years)"));}
            let mut game=args.world()?;let start_tick=game.tick;
            let target=game.tick.checked_add(days*1440*world_runtime::types::TICKS_PER_MINUTE).ok_or_else(||Error::invalid("tick overflow"))?;
            let started=Instant::now();let mut next_report=game.minute()/1440+1;
            while game.tick<target {
                game.advance((target-game.tick).min(600))?;
                if game.minute()/1440>=next_report {game.validate()?;println!("{}",protocol::status(&game));io::stdout().flush()?;next_report+=1;}
            }
            game.validate()?;if let Some(path)=args.values.get("--save") {storage::save(Path::new(path),&game)?;}
            eprintln!("Executed {} ticks in {:.3} host seconds. No simulated steps were skipped.",game.tick-start_tick,started.elapsed().as_secs_f64());
            println!("{}",protocol::status(&game));
        }
        _=>return Err(Error::invalid(format!("unknown mode {command}; use --help"))),
    }
    Ok(())
}
fn main() {if let Err(error)=run() {eprintln!("{error}");std::process::exit(1);}}
