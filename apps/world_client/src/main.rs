//! Native frontend. Gameplay commands and simulation time are owned by world_runtime.
#![forbid(unsafe_code)]
mod fonts;
mod smoke;
use std::{env,fs,path::{Path,PathBuf},time::{Duration,Instant}};
use minifb::{Key,KeyRepeat,MouseButton,MouseMode,Scale,Window,WindowOptions};
use world_runtime::{Action,BuildKind,Game,Settings,Pos,Result,Error,storage::{self,ReplayTape}};
use world_view::{Frame,Panel,UiState,WIDTH,HEIGHT};

#[cfg(feature="audio")]
struct Audio { _stream:rodio::OutputStream, sink:rodio::Sink, synth:world_view::audio::Synth }
#[cfg(feature="audio")]
impl Audio {
    fn new()->Option<Self> {
        let (stream,handle)=rodio::OutputStream::try_default().map_err(|e|eprintln!("Audio device: {e}")).ok()?;
        let sink=rodio::Sink::try_new(&handle).map_err(|e|eprintln!("Audio mixer: {e}")).ok()?;
        Some(Self{_stream:stream,sink,synth:Default::default()})
    }
    fn update(&mut self,game:&Game,paused:bool) {
        if paused {self.sink.pause();return;}self.sink.play();
        while self.sink.len()<2 {self.sink.append(rodio::buffer::SamplesBuffer::new(2,world_view::audio::RATE,self.synth.samples(game)));}
    }
}
struct Recording {base:Vec<u8>,sequence:u64}
impl Recording {
    fn new(game:&Game)->Result<Self> {Ok(Self{base:storage::snapshot_bytes(game)?,sequence:game.next_sequence})}
    fn write(&self,game:&Game,path:&Path)->Result<()> {ReplayTape::capture(self.base.clone(),self.sequence,game)?.write(path)}
}
struct Config {settings:Settings,save:PathBuf,load:Option<PathBuf>,fresh:bool,scale:Scale,scenario:Option<String>,font:Option<PathBuf>,english:bool,smoke:Option<PathBuf>}
fn config()->Result<Config> {
    let mut c=Config{settings:Settings::default(),save:PathBuf::from("saves/valley"),load:None,fresh:false,scale:Scale::X1,scenario:None,font:None,english:false,smoke:None};
    let mut args=env::args().skip(1);
    while let Some(arg)=args.next() {
        match arg.as_str() {
            "--smoke"=>c.smoke=Some(PathBuf::from(args.next().ok_or_else(||Error::invalid("missing smoke output directory"))?)),
            "--english"=>c.english=true,"--font"=>c.font=Some(PathBuf::from(args.next().ok_or_else(||Error::invalid("missing font file path"))?)),
            "--new"=>c.fresh=true,"--sandbox"=>c.settings.sandbox=true,"--scale2"=>c.scale=Scale::X2,
            "--seed"=>c.settings.seed=args.next().ok_or_else(||Error::invalid("missing seed"))?.parse().map_err(|_|Error::invalid("invalid seed"))?,
            "--size"=>c.settings.size_m=args.next().ok_or_else(||Error::invalid("missing size"))?.parse().map_err(|_|Error::invalid("invalid size"))?,
            "--radius"=>c.settings.active_radius=args.next().ok_or_else(||Error::invalid("missing radius"))?.parse().map_err(|_|Error::invalid("invalid radius"))?,
            "--scenario"=>c.scenario=Some(args.next().ok_or_else(||Error::invalid("missing scenario name or TSV path"))?),
            "--save"=>c.save=PathBuf::from(args.next().ok_or_else(||Error::invalid("missing save path"))?),
            "--load"=>c.load=Some(PathBuf::from(args.next().ok_or_else(||Error::invalid("missing load path"))?)),
            "--help"=>{println!("world_client [--new --seed 42 --size 8000 --radius 1 --sandbox] [--save saves/valley] [--load SAVE_BASE] [--scale2] [--font LOCAL_CJK_FONT | --english] [--smoke NEW_OUTPUT_DIR] [--scenario river-crossing|dry-fields|FILE.tsv]\nExisting save slots are loaded automatically. --new requires an unused save path. V opens projects; H opens controls.");std::process::exit(0);}
            _=>return Err(Error::invalid(format!("unknown option {arg}"))),
        }
    }
    if c.fresh&&c.load.is_some(){return Err(Error::invalid("--new and --load are mutually exclusive"));}
    if c.scenario.is_some()&&c.load.is_some(){return Err(Error::invalid("--scenario only configures a new world"));}
    if c.fresh&&slot_exists(&c.save) {return Err(Error::invalid("--new requires an unused save path; existing worlds are not overwritten"));}
    Ok(c)
}
fn slot_exists(base:&Path)->bool {let mut p=base.as_os_str().to_os_string();p.push(".slot0");let mut q=base.as_os_str().to_os_string();q.push(".slot1");PathBuf::from(p).exists()||PathBuf::from(q).exists()}
fn apply(game:&mut Game,ui:&mut UiState,action:Action) {
    if let Some(p)=game.interaction_preview(action) {if !p.allowed(){ui.message=p.detail(game,ui.chinese);return;}}
    ui.message=match game.command(action) {Ok(s)=>s,Err(e)=>format!("Cannot: {e}")};
}
fn panel(ui:&mut UiState,target:Panel) {ui.panel=if ui.panel==target {Panel::None}else{target};ui.selection=0;}
fn inspect(game:&Game,ui:&mut UiState,at:Pos) {
    ui.inspect=Some(at);
    let args=vec!["inspect".to_owned(),at.x.to_string(),at.y.to_string()];
    ui.message=world_runtime::protocol::query(game,&args).unwrap_or_else(|e|e.to_string());
}
fn interact(game:&mut Game,ui:&mut UiState) {
    let at=game.player.position.tile();
    if game.work.orders.values().any(|j|!j.status.terminal()&&j.at.distance2(at)<=144) {panel(ui,Panel::Work);return;}
    if let Some((&id,_))=game.loot.iter().find(|(_,l)|l.at.distance2(at)<=4) {apply(game,ui,Action::Loot{id});return;}
    if let Some((&id,_))=game.structures.iter().find(|(_,s)|s.kind==BuildKind::Gate&&s.at.distance2(at)<=16) {apply(game,ui,Action::ToggleGate{id});return;}
    if let Some((&id,_))=game.structures.iter().find(|(_,s)|s.kind==BuildKind::Chest&&s.at.distance2(at)<=9) {
        ui.chest=Some(id);ui.selling=false;panel(ui,Panel::Storage);return;
    }
    if game.economy.roads.iter().any(|r|r.condition<1000&&r.bridge_cell.is_some_and(|i|game.atlas.centre(i).distance2(at)<=144)) {panel(ui,Panel::Work);return;}
    if game.atlas.index(at).is_some_and(|i|game.atlas.cells[i].pollutant_g>0) {apply(game,ui,Action::CleanWater{at});return;}
    if let Some(person)=game.society.people.iter().filter(|p|p.hp>0&&p.position.tile().distance2(at)<=16).min_by_key(|p|p.position.tile().distance2(at)) {
        let id=person.id;ui.speaker=Some(id);panel(ui,Panel::Dialogue);
        apply(game,ui,Action::Talk{npc:id,topic:world_runtime::civic::Topic::Greeting});return;
    }
    ui.message="No person, loot, gate, chest, damaged crossing or pollution within reach.".into();
}
fn key(game:&mut Game,ui:&mut UiState,key:Key,save:&Path,recording:&mut Recording,saver:&mut storage::AsyncSaver)->Result<()> {
    match key {
        Key::I=>panel(ui,Panel::Inventory),Key::C=>panel(ui,Panel::Crafting),Key::T=>panel(ui,Panel::Market),
        Key::J=>panel(ui,Panel::Journal),Key::M=>panel(ui,Panel::Map),Key::H=>panel(ui,Panel::Help),
        Key::V=>panel(ui,Panel::Work),
        Key::O=>panel(ui,Panel::Council),Key::U=>panel(ui,Panel::Use),Key::K=>panel(ui,Panel::Gardening),
        Key::L=>{let at=game.player.position.tile();apply(game,ui,Action::Survey{at});},
        Key::Escape=>{ui.panel=Panel::None;ui.build=None;},
        Key::P=>ui.paused=!ui.paused,
        Key::N=>{ui.paused=true;game.advance(1)?;},
        Key::Equal=>ui.speed=(ui.speed*2).min(16),Key::Minus=>ui.speed=(ui.speed/2).max(1),
        Key::Up=>ui.selection=ui.selection.saturating_sub(1),
        Key::Down=>{let len=world_view::menu_entries(game,ui).len();ui.selection=(ui.selection+1).min(len.saturating_sub(1));},
        Key::Tab=>{if matches!(ui.panel,Panel::Market|Panel::Storage) {ui.selling=!ui.selling;ui.selection=0;}},
        Key::Enter=>{
            if game.player.hp==0 {apply(game,ui,Action::Respawn);}
            else if let Some(entry)=world_view::menu_entries(game,ui).get(ui.selection) {if let Some(action)=entry.action {apply(game,ui,action);}else{ui.message=entry.detail.clone();}}
        }
        Key::Backspace=>{
            if ui.panel==Panel::Journal {if let Some(Action::Claim{contract})=world_view::menu_entries(game,ui).get(ui.selection).and_then(|e|e.action) {apply(game,ui,Action::Abandon{contract});}}
            else if !game.player.crafting.is_empty() {apply(game,ui,Action::CancelCraft{slot:0});}
        }
        Key::F5=>{
            saver.request(save.to_path_buf(),game)?;ui.message="Snapshot captured. Disk write pending; not yet confirmed saved.".into();
        }
        Key::F9=>{
            saver.flush()?;
            let report=storage::load_report(save)?;*game=report.game;*recording=Recording::new(game)?;
            ui.message=format!("Loaded generation {}. Recovered: {}.",report.generation,report.recovered);ui.selection=0;ui.panel=Panel::None;
        }
        Key::F6=>{fs::create_dir_all("captures")?;recording.write(game,Path::new("captures/session.lpwr"))?;ui.message="Recording written to captures/session.lpwr.".into();}
        Key::F12=>{}, // The event loop captures the actual framebuffer, including the active font adapter.
        _ if ui.panel!=Panel::None=>{},
        Key::Space=>apply(game,ui,Action::Attack),Key::LeftShift|Key::RightShift=>apply(game,ui,Action::Dodge),
        Key::G=>panel(ui,Panel::Gather),
        Key::E=>interact(game,ui),Key::R=>{let sleeping=!game.player.sleeping;apply(game,ui,Action::Rest{sleeping});},
        Key::B=>{ui.build=if ui.build.is_some(){None}else{Some(BuildKind::Campfire)};ui.message="Build 1 fire, 2 gate, 3 bridge, 4 wall, 5 farm, 6 well, 7 chest. Click nearby.".into();},
        Key::Key1=>ui.build=Some(BuildKind::Campfire),Key::Key2=>ui.build=Some(BuildKind::Gate),Key::Key3=>ui.build=Some(BuildKind::Bridge),
        Key::Key4=>ui.build=Some(BuildKind::Wall),Key::Key5=>ui.build=Some(BuildKind::Farm),Key::Key6=>ui.build=Some(BuildKind::Well),Key::Key7=>ui.build=Some(BuildKind::Chest),
        _=>{}
    }
    Ok(())
}
fn run()->std::result::Result<(),Box<dyn std::error::Error>> {
    let cfg=config()?;
    if let Some(directory)=&cfg.smoke {if cfg.load.is_some(){return Err(Box::new(Error::invalid("smoke uses a new world, never a user save")));}return smoke::run(&cfg,directory);}
    let mut game=if let Some(path)=&cfg.load {storage::load(path)?}else if !cfg.fresh&&slot_exists(&cfg.save){if cfg.scenario.is_some(){return Err(Box::new(Error::invalid("existing save found: load without --scenario or choose an unused path")));}storage::load(&cfg.save)?}else{
        if let Some(scenario)=&cfg.scenario {Game::new_scenario(cfg.settings,scenario)?}else{Game::new(cfg.settings)?}
    };
    let mut recording=Recording::new(&game)?;
    let mut saver=storage::AsyncSaver::new()?;
    let mut ui=UiState::default();let mut frame=Frame::new();
    if !cfg.english {if let Some(font)=fonts::load(cfg.font.as_deref())? {frame.set_text_rasterizer(Box::new(font));ui.chinese=true;ui.message="WASD 移动；E 交互；V 工程；J 查看目标与实际结果。菜单不暂停时间；P 暂停。".into();}else{eprintln!("No CJK font found. English hints enabled. Use --font PATH to supply a local font.");}}
    if let Some(s)=&game.scenario {ui.message=format!("{} | {}",s.title,s.briefing);}
    let mut window=Window::new("Living Pixel World | Source candidate 0.6",WIDTH,HEIGHT,WindowOptions{resize:false,scale:cfg.scale,..WindowOptions::default()})?;
    window.set_target_fps(60);
    let mut previous=Instant::now();let mut accumulator=Duration::ZERO;let step=Duration::from_nanos(1_000_000_000/60);
    let mut left_was_down=false;let mut right_was_down=false;let mut autosave_tick=game.tick;
    #[cfg(feature="audio")] let mut audio=Audio::new();
    while window.is_open() {
        match saver.poll() {
            Ok(Some(outcome))=>ui.message=match outcome.result {Ok(generation)=>format!("Saved generation {generation} at tick {}.",outcome.tick),Err(e)=>format!("Save failed: {e}")},
            Err(e)=>{ui.message=e.to_string();ui.paused=true;},_=>{},
        }
        let now=Instant::now();let elapsed=now.duration_since(previous);previous=now;
        let old_tick=game.tick;let was_paused=ui.paused;let mut screenshot=false;
        for pressed in window.get_keys_pressed(KeyRepeat::No) {
            if pressed==Key::F12 {screenshot=true;}
            if let Err(error)=key(&mut game,&mut ui,pressed,&cfg.save,&mut recording,&mut saver) {ui.message=format!("Operation failed: {error}");}
        }
        if game.tick<old_tick||was_paused!=ui.paused {accumulator=Duration::ZERO;}
        let left=window.get_mouse_down(MouseButton::Left);let right=window.get_mouse_down(MouseButton::Right);
        if ui.panel==Panel::None {if let Some((x,y))=window.get_mouse_pos(MouseMode::Discard) {
            if y>=38.0&&y<(HEIGHT-42) as f32 {
                let target=world_view::screen_to_world(&game,x,y);
                if left&&!left_was_down {if let Some(kind)=ui.build {apply(&mut game,&mut ui,Action::Build{kind,at:target});}else{inspect(&game,&mut ui,target);}}
                if right&&!right_was_down {apply(&mut game,&mut ui,Action::Fire{target});}
            }
        }}
        left_was_down=left;right_was_down=right;
        let can_walk=ui.panel==Panel::None&&!ui.paused&&game.player.hp>0&&window.is_active();
        let dx=if can_walk {window.is_key_down(Key::D) as i8-window.is_key_down(Key::A) as i8}else{0};
        let dy=if can_walk {window.is_key_down(Key::S) as i8-window.is_key_down(Key::W) as i8}else{0};
        if game.player.hp>0&&(dx!=game.player.dx||dy!=game.player.dy) {if let Err(e)=game.command(Action::Move{dx,dy}) {ui.message=e.to_string();ui.paused=true;}}
        if !window.is_active(){ui.paused=true;accumulator=Duration::ZERO;}
        if !ui.paused {
            // Preserve accumulated simulation debt. Work is bounded per rendered frame, not skipped.
            // A suspended host is explicitly paused instead of attempting hours of hidden catch-up.
            if elapsed>Duration::from_secs(2) {ui.paused=true;accumulator=Duration::ZERO;ui.message="Host resumed after suspension. P resumes the simulation.".into();}
            else {accumulator=accumulator.saturating_add(elapsed.saturating_mul(ui.speed));}
            let mut performed=0;
            while accumulator>=step&&performed<8&&!ui.paused {
                if let Err(error)=game.advance(1) {ui.paused=true;ui.message=format!("Simulation stopped: {error}");break;}
                accumulator-=step;performed+=1;
            }
        }
        if game.actions.len()>90_000 {
            let checkpoint=(||->Result<()>{saver.flush()?;fs::create_dir_all("captures")?;recording.write(&game,Path::new(&format!("captures/segment-{}.lpwr",game.next_sequence)))?;storage::save(&cfg.save,&game)?;Ok(())})();
            match checkpoint {Ok(())=>{game.actions.clear();recording=Recording::new(&game)?;},Err(e)=>{ui.paused=true;ui.message=format!("Checkpoint failed: {e}");}}
        }
        if game.tick.saturating_sub(autosave_tick)>=36_000&&!saver.is_pending() {
            autosave_tick=game.tick;
            if let Err(e)=saver.request(cfg.save.clone(),&game) {ui.message=format!("Autosave could not start: {e}");}
        }
        #[cfg(feature="audio")] if let Some(a)=&mut audio {a.update(&game,ui.paused);}
        world_view::render(&game,&ui,&mut frame);
        window.update_with_buffer(&frame.pixels,WIDTH,HEIGHT)?;
        if screenshot {fs::create_dir_all("captures")?;frame.write_bmp(format!("captures/frame-{}.bmp",game.tick))?;ui.message="Saved the displayed framebuffer.".into();}
    }
    // Wait for the previous generation before writing a newer one. Surface failures.
    saver.flush()?;
    storage::save(&cfg.save,&game)?;
    fs::create_dir_all("captures")?;recording.write(&game,Path::new("captures/last-session.lpwr"))?;
    Ok(())
}
fn main(){if let Err(error)=run(){eprintln!("Living Pixel World: {error}");std::process::exit(1);}}
