//! Native frontend. Gameplay commands and simulation time are owned by world_runtime.
#![forbid(unsafe_code)]
mod fonts;
mod smoke;
use std::{env,fs,path::{Path,PathBuf},time::Instant};
use minifb::{Key,KeyRepeat,MouseButton,MouseMode,Scale,Window,WindowOptions};
use world_runtime::{Action,BuildKind,Game,Settings,Result,Error,storage::{self,ReplayTape}};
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
struct Config {live_menus:bool,no_guide:bool,settings:Settings,save:PathBuf,load:Option<PathBuf>,fresh:bool,scale:Scale,scenario:Option<String>,font:Option<PathBuf>,english:bool,smoke:Option<PathBuf>}
fn config()->Result<Config> {
    let mut c=Config{live_menus:false,no_guide:false,settings:Settings::default(),save:PathBuf::from("saves/valley"),load:None,fresh:false,scale:Scale::X1,scenario:None,font:None,english:false,smoke:None};
    let mut args=env::args().skip(1);
    while let Some(arg)=args.next() {
        match arg.as_str() {
            "--live-menus"=>c.live_menus=true,"--no-guide"=>c.no_guide=true,
            "--smoke"=>c.smoke=Some(PathBuf::from(args.next().ok_or_else(||Error::invalid("missing smoke output directory"))?)),
            "--english"=>c.english=true,"--font"=>c.font=Some(PathBuf::from(args.next().ok_or_else(||Error::invalid("missing font file path"))?)),
            "--new"=>c.fresh=true,"--sandbox"=>c.settings.sandbox=true,"--scale2"=>c.scale=Scale::X2,
            "--seed"=>c.settings.seed=args.next().ok_or_else(||Error::invalid("missing seed"))?.parse().map_err(|_|Error::invalid("invalid seed"))?,
            "--size"=>c.settings.size_m=args.next().ok_or_else(||Error::invalid("missing size"))?.parse().map_err(|_|Error::invalid("invalid size"))?,
            "--radius"=>c.settings.active_radius=args.next().ok_or_else(||Error::invalid("missing radius"))?.parse().map_err(|_|Error::invalid("invalid radius"))?,
            "--scenario"=>c.scenario=Some(args.next().ok_or_else(||Error::invalid("missing scenario name or TSV path"))?),
            "--save"=>c.save=PathBuf::from(args.next().ok_or_else(||Error::invalid("missing save path"))?),
            "--load"=>c.load=Some(PathBuf::from(args.next().ok_or_else(||Error::invalid("missing load path"))?)),
            "--help"=>{println!("world_client [--new --seed 42 --size 8000 --radius 1 --sandbox] [--save saves/valley] [--load SAVE_BASE] [--scale2] [--font LOCAL_CJK_FONT | --english] [--smoke NEW_OUTPUT_DIR] [--live-menus] [--no-guide] [--scenario river-crossing|dry-fields|FILE.tsv]\nExisting save slots are loaded automatically. --new requires an unused save path. F1 opens the field guide; Q selects; E opens target actions; Y controls time; F2 approaches; Z opens the selected workshop; Tab switches its pages. Menus pause by default.");std::process::exit(0);}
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
    ui.clock.cancel_wait();
    if let Some(p)=game.interaction_preview(action) {if !p.allowed(){ui.message=p.detail(game,ui.chinese);return;}}
    ui.message=match game.command(action) {
        Ok(s)=>{
            if matches!(action,Action::Approach{..}|Action::StartProduction{..}|Action::PauseProduction{paused:false,..}|Action::CancelProduction{..}) {
                ui.panel=Panel::None;ui.selection=0;
            }
            if matches!(action,Action::Approach{..}) {ui.route_notice=None;}
            s
        },Err(e)=>format!("Cannot: {e}")
    };
}
fn panel(ui:&mut UiState,target:Panel) {ui.panel=if ui.panel==target {Panel::None}else{target};ui.selection=0;}
fn interact(game:&mut Game,ui:&mut UiState) {
    world_view::experience_ui::open_context(game,ui);
}
fn activate(game:&mut Game,ui:&mut UiState) -> Result<()> {
    match world_view::experience_ui::activate(game,ui) {
        world_view::experience_ui::UiEffect::None=>{},
        world_view::experience_ui::UiEffect::Action(action)=>apply(game,ui,action),
        world_view::experience_ui::UiEffect::Wait(spec)=>{
            if game.player.dx!=0||game.player.dy!=0 {game.command(Action::Move{dx:0,dy:0})?;}
            ui.clock.start_wait(game,spec)?;ui.panel=Panel::None;ui.selection=0;
            ui.message=if let Some((_,stop))=&ui.clock.last_wait {stop.describe(ui.chinese)} else if ui.chinese {
                "有限等待开始。世界逐步运行；Esc 取消，受伤或危险会中断。".into()
            }else{"Bounded wait started. Esc cancels; damage and dangerous conditions interrupt.".into()};
        }
    }
    ui.sync_time();Ok(())
}
fn key(game:&mut Game,ui:&mut UiState,key:Key,save:&Path,recording:&mut Recording,saver:&mut storage::AsyncSaver)->Result<()> {
    match key {
        Key::I=>panel(ui,Panel::Inventory),Key::C=>panel(ui,Panel::Crafting),
        Key::T=>{ui.market=None;panel(ui,Panel::Market);},
        Key::J=>panel(ui,Panel::Journal),Key::M=>panel(ui,Panel::Map),Key::H=>panel(ui,Panel::Help),
        Key::F3=>{ui.order_focus=None;ui.cancel_order_confirm=None;panel(ui,Panel::Orders);},
        Key::F1=>panel(ui,Panel::Guide),Key::Y=>panel(ui,Panel::Time),
        Key::Z=>panel(ui,Panel::Atelier),
        Key::F2=>{if let Some(target)=ui.focus {apply(game,ui,Action::Approach{target,arrival:world_runtime::autonomy::Arrival::Inspect});}
            else{ui.message="Select a target with Q or the mouse before using F2.".into();}},
        Key::V=>{ui.work_focus=None;panel(ui,Panel::Work);},
        Key::O=>panel(ui,Panel::Council),Key::U=>panel(ui,Panel::Use),Key::K=>panel(ui,Panel::Gardening),
        Key::L=>{let at=ui.inspect.unwrap_or(game.player.position.tile());apply(game,ui,Action::Survey{at});},
        Key::Escape=>{
            if ui.panel==Panel::None {
                if game.autonomy.approach.is_some(){game.command(Action::StopApproach)?;}
                if let Some(id)=game.ateliers.active_for(world_runtime::activity::ActorRef::Player).map(|j|j.id){
                    game.command(Action::PauseProduction{id,paused:true})?;
                }
            }
            if ui.clock.wait.is_some(){ui.clock.cancel_wait();ui.clock.manual_pause=true;}
            ui.panel=Panel::None;ui.build=None;
        },
        Key::P=>ui.clock.toggle_pause(),
        Key::N=>{
            ui.clock.cancel_wait();ui.clock.manual_pause=true;ui.clock.clear_debt();
            if game.player.dx!=0||game.player.dy!=0{game.command(Action::Move{dx:0,dy:0})?;}
            game.advance(1)?;
        },
        Key::Equal=>ui.clock.speed=(ui.clock.speed*2).min(16),Key::Minus=>ui.clock.speed=(ui.clock.speed/2).max(1),
        Key::Up=>ui.selection=ui.selection.saturating_sub(1),
        Key::Down=>{let len=world_view::menu_entries(game,ui).len();ui.selection=(ui.selection+1).min(len.saturating_sub(1));},
        Key::Tab=>{
            if matches!(ui.panel,Panel::Market|Panel::Storage){ui.selling=!ui.selling;ui.selection=0;}
            if ui.panel==Panel::Atelier{ui.workshop_page=(ui.workshop_page+1)%3;ui.selection=0;}
        },
        Key::Enter=>{if game.player.hp==0{apply(game,ui,Action::Respawn);}else{activate(game,ui)?;}},
        Key::Backspace=>{
            if ui.panel==Panel::Journal {
                if let Some(Action::Claim{contract})=world_view::menu_entries(game,ui).get(ui.selection).and_then(|e|e.action){ui.order_focus=Some(contract);ui.cancel_order_confirm=None;ui.panel=Panel::Orders;ui.selection=0;}
            }else if !game.player.crafting.is_empty(){apply(game,ui,Action::CancelCraft{slot:0});}
        },
        Key::F5=>{saver.request(save.to_path_buf(),game)?;ui.message="Snapshot captured. Disk write pending; not yet confirmed saved.".into();},
        Key::F9=>{
            saver.flush()?;let report=storage::load_report(save)?;let next_recording=Recording::new(&report.game)?;
            *game=report.game;*recording=next_recording;ui.reset_for_loaded_world();
            ui.message=format!("Loaded generation {}. Recovered: {}. Paused; P resumes.",report.generation,report.recovered);
        },
        Key::F6=>{fs::create_dir_all("captures")?;recording.write(game,Path::new("captures/session.lpwr"))?;ui.message="Recording written to captures/session.lpwr.".into();},
        Key::F12=>{},
        _ if ui.panel!=Panel::None=>{},
        Key::Q=>world_view::experience_ui::cycle_target(game,ui),
        Key::Space=>apply(game,ui,Action::Attack),Key::LeftShift|Key::RightShift=>apply(game,ui,Action::Dodge),
        Key::G=>panel(ui,Panel::Gather),Key::E=>interact(game,ui),
        Key::R=>{let sleeping=!game.player.sleeping;apply(game,ui,Action::Rest{sleeping});},
        Key::B=>{ui.build=if ui.build.is_some(){None}else{Some(BuildKind::Campfire)};ui.message="Build 1 fire, 2 gate, 3 bridge, 4 wall, 5 farm, 6 well, 7 chest. Click nearby.".into();},
        Key::Key1=>ui.build=Some(BuildKind::Campfire),Key::Key2=>ui.build=Some(BuildKind::Gate),Key::Key3=>ui.build=Some(BuildKind::Bridge),
        Key::Key4=>ui.build=Some(BuildKind::Wall),Key::Key5=>ui.build=Some(BuildKind::Farm),Key::Key6=>ui.build=Some(BuildKind::Well),Key::Key7=>ui.build=Some(BuildKind::Chest),
        _=>{}
    }
    ui.sync_time();Ok(())
}
fn run()->std::result::Result<(),Box<dyn std::error::Error>> {
    let cfg=config()?;
    if let Some(directory)=&cfg.smoke{
        if cfg.load.is_some(){return Err(Box::new(Error::invalid("smoke uses a new world, never a user save")));}
        return smoke::run(&cfg,directory);
    }
    let loading=cfg.load.is_some()||!cfg.fresh&&slot_exists(&cfg.save);
    let mut game=if let Some(path)=&cfg.load{storage::load(path)?}
        else if !cfg.fresh&&slot_exists(&cfg.save){
            if cfg.scenario.is_some(){return Err(Box::new(Error::invalid("existing save: remove --scenario or choose an unused path")));}
            storage::load(&cfg.save)?
        }else if let Some(scenario)=&cfg.scenario{Game::new_scenario(cfg.settings,scenario)?}else{Game::new(cfg.settings)?};
    let mut recording=Recording::new(&game)?;let mut saver=storage::AsyncSaver::new()?;
    let mut ui=UiState::default();let mut frame=Frame::new();
    ui.clock.pause_in_menus=!cfg.live_menus;ui.guide_visible=!cfg.no_guide;
    if !cfg.english{
        if let Some(font)=fonts::load(cfg.font.as_deref())?{frame.set_text_rasterizer(Box::new(font));ui.chinese=true;}
        else{eprintln!("No CJK font found; English hints enabled. Use --font PATH for a local font.");}
    }
    if loading{ui.reset_for_loaded_world();ui.message="Loaded world paused. P resumes; waits are not resumed automatically.".into();}
    else if !cfg.no_guide{ui.panel=Panel::Guide;ui.message=if ui.chinese{"Esc 关闭手册；WASD 移动，Q 选对象，E 查看操作。"}else{"Esc closes the guide. WASD moves, Q selects, E shows actions."}.into();}
    ui.sync_time();
    let mut window=Window::new("Living Pixel World | Source candidate 0.9",WIDTH,HEIGHT,WindowOptions{resize:false,scale:cfg.scale,..WindowOptions::default()})?;
    window.set_target_fps(60);
    let mut previous=Instant::now();let mut left_was_down=false;let mut right_was_down=false;let mut autosave_tick=game.tick;
    let mut goal_notices:std::collections::BTreeSet<String>=game.objectives.entries.iter().filter(|o|o.completed_tick.is_some()).map(|o|o.key.clone()).collect();
    #[cfg(feature="audio")] let mut audio=Audio::new();
    while window.is_open(){
        match saver.poll(){
            Ok(Some(outcome))=>ui.message=match outcome.result{Ok(generation)=>format!("Saved generation {generation} at tick {}.",outcome.tick),Err(e)=>format!("Save failed: {e}")},
            Err(e)=>{ui.message=e.to_string();ui.clock.manual_pause=true;ui.clock.cancel_wait();},_=>{},
        }
        let now=Instant::now();let elapsed=now.duration_since(previous);previous=now;
        // Drain but never execute input while inactive. A sticky focus pause requires an explicit resume.
        ui.clock.set_focus(window.is_active());ui.sync_time();
        let mut screenshot=false;
        for pressed in window.get_keys_pressed(KeyRepeat::No){
            if !window.is_active(){continue;}
            if pressed==Key::F12{screenshot=true;}
            if let Err(error)=key(&mut game,&mut ui,pressed,&cfg.save,&mut recording,&mut saver){ui.message=format!("Operation failed: {error}");}
        }
        if ui.reset_visuals{
            frame.clear_presentation();ui.reset_visuals=false;autosave_tick=game.tick;
            goal_notices=game.objectives.entries.iter().filter(|o|o.completed_tick.is_some()).map(|o|o.key.clone()).collect();
        }
        let left=window.get_mouse_down(MouseButton::Left);let right=window.get_mouse_down(MouseButton::Right);
        if window.is_active()&&ui.panel==Panel::None{
            if let Some((x,y))=window.get_mouse_pos(MouseMode::Discard){
                if !world_view::experience_ui::captures_pointer(&ui,x as i32,y as i32){
                    let target=world_view::screen_to_world(&game,x,y);
                    if left&&!left_was_down{
                        if let Some(kind)=ui.build{apply(&mut game,&mut ui,Action::Build{kind,at:target});}
                        else{let target=world_view::experience_ui::pick(&game,x as i32,y as i32);world_view::experience_ui::select_target(&game,&mut ui,target);}
                    }
                    if right&&!right_was_down{apply(&mut game,&mut ui,Action::Fire{target});}
                }
            }
        }
        left_was_down=left;right_was_down=right;ui.sync_time();
        let can_walk=ui.panel==Panel::None&&!ui.paused&&game.player.hp>0&&window.is_active();
        let dx=if can_walk{window.is_key_down(Key::D) as i8-window.is_key_down(Key::A) as i8}else{0};
        let dy=if can_walk{window.is_key_down(Key::S) as i8-window.is_key_down(Key::W) as i8}else{0};
        if game.player.hp>0&&(dx!=game.player.dx||dy!=game.player.dy){
            if dx!=0||dy!=0{ui.clock.cancel_wait();}
            if let Err(e)=game.command(Action::Move{dx,dy}){ui.message=e.to_string();ui.clock.manual_pause=true;}
        }
        let was_waiting=ui.clock.wait.is_some();
        let budget=ui.clock.frame_budget(elapsed,ui.panel!=Panel::None);
        if let Err(error)=ui.clock.advance_frame(&mut game,budget){
            ui.clock.manual_pause=true;ui.clock.cancel_wait();ui.message=format!("Simulation stopped: {error}");
        }
        if let Some(outcome)=&game.autonomy.outcome {if ui.route_notice!=Some(outcome.tick){
            ui.message=outcome.message.clone();ui.route_notice=Some(outcome.tick);
        }}
        if was_waiting&&ui.clock.wait.is_none(){if let Some((_,stop))=&ui.clock.last_wait{ui.message=stop.describe(ui.chinese);}}
        for o in &game.objectives.entries{
            if o.completed_tick.is_some()&&goal_notices.insert(o.key.clone()){
                ui.message=format!("{} {} | J {}",if ui.chinese{"已观察到真实结果："}else{"Observed result:"},o.title,if ui.chinese{"查看证据"}else{"REVIEW EVIDENCE"});
            }
        }
        if game.actions.len()>90_000{
            let checkpoint=(||->Result<()>{
                saver.flush()?;fs::create_dir_all("captures")?;
                recording.write(&game,Path::new(&format!("captures/segment-{}.lpwr",game.next_sequence)))?;
                storage::save(&cfg.save,&game)?;Ok(())
            })();
            match checkpoint{
                Ok(())=>{game.actions.clear();recording=Recording::new(&game)?;},
                Err(e)=>{ui.clock.manual_pause=true;ui.clock.cancel_wait();ui.message=format!("Checkpoint failed: {e}");},
            }
        }
        if game.tick.saturating_sub(autosave_tick)>=36_000&&!saver.is_pending(){
            autosave_tick=game.tick;if let Err(e)=saver.request(cfg.save.clone(),&game){ui.message=format!("Autosave could not start: {e}");}
        }
        ui.sync_time();
        #[cfg(feature="audio")] if let Some(a)=&mut audio{a.update(&game,ui.paused);}
        world_view::render(&game,&ui,&mut frame);window.update_with_buffer(&frame.pixels,WIDTH,HEIGHT)?;
        if screenshot{fs::create_dir_all("captures")?;frame.write_bmp(format!("captures/frame-{}.bmp",game.tick))?;ui.message="Saved displayed framebuffer.".into();}
    }
    ui.clock.cancel_wait();saver.flush()?;storage::save(&cfg.save,&game)?;
    // Keep the pre-sync runtime-v3 recording intact during the v0.9 handoff.
    fs::create_dir_all("captures")?;recording.write(&game,Path::new("captures/last-session-v09.lpwr"))?;Ok(())
}
fn main(){if let Err(error)=run(){eprintln!("Living Pixel World: {error}");std::process::exit(1);}}
