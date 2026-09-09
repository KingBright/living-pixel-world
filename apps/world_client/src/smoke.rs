//! Bounded native-window smoke path. Synthetic host input is not physical keyboard testing.
use super::*;
fn ensure(condition:bool,message:&str)->Result<()> {if condition{Ok(())}else{Err(Error::invalid(message))}}
fn present(window:&mut Window,game:&Game,ui:&UiState,frame:&mut Frame)->std::result::Result<(),Box<dyn std::error::Error>> {
    world_view::render(game,ui,frame);window.update_with_buffer(&frame.pixels,WIDTH,HEIGHT)?;Ok(())
}
pub(super) fn run(cfg:&Config,dir:&Path)->std::result::Result<(),Box<dyn std::error::Error>> {
    // Exclusive directory creation prevents overwriting a prior report or touching normal saves.
    if let Some(parent)=dir.parent(){if !parent.as_os_str().is_empty(){fs::create_dir_all(parent)?;}}
    fs::create_dir(dir)?;
    let mut game=Game::new_scenario(cfg.settings.clone(),cfg.scenario.as_deref().unwrap_or("dry-fields"))?;
    let mut window=Window::new("Living Pixel World native acceptance smoke",WIDTH,HEIGHT,WindowOptions{resize:false,scale:cfg.scale,..Default::default()})?;
    window.set_target_fps(60);let mut ui=UiState::default();let mut frame=Frame::new();
    if !cfg.english {if let Some(font)=fonts::load(cfg.font.as_deref())? {ui.chinese=true;frame.set_text_rasterizer(Box::new(font));}}
    let mut recording=Recording::new(&game)?;let mut saver=storage::AsyncSaver::new()?;let save=dir.join("world");
    present(&mut window,&game,&ui,&mut frame)?;frame.write_bmp(dir.join("01-world.bmp"))?;
    let before_context=game.checksum();
    key(&mut game,&mut ui,Key::Q,&save,&mut recording,&mut saver)?;
    key(&mut game,&mut ui,Key::E,&save,&mut recording,&mut saver)?;
    ensure(ui.panel==Panel::Context && ui.focus.is_some(),"Q/E did not establish a selected-target context")?;
    ensure(game.checksum()==before_context,"selection changed world authority")?;
    ensure(ui.clock.frame_budget(std::time::Duration::from_millis(100),true)==0,"default menu pause accrued ticks")?;
    present(&mut window,&game,&ui,&mut frame)?;frame.write_bmp(dir.join("02-context.bmp"))?;
    key(&mut game,&mut ui,Key::Escape,&save,&mut recording,&mut saver)?;
    key(&mut game,&mut ui,Key::F1,&save,&mut recording,&mut saver)?;
    present(&mut window,&game,&ui,&mut frame)?;frame.write_bmp(dir.join("03-guide.bmp"))?;
    key(&mut game,&mut ui,Key::Escape,&save,&mut recording,&mut saver)?;
    let initial=game.player.position;let mut moved=false;
    for (dx,dy) in [(1,0),(0,1),(-1,0),(0,-1)] {
        game.command(Action::Move{dx,dy})?;game.advance(2)?;game.command(Action::Move{dx:0,dy:0})?;
        if game.player.position!=initial {moved=true;break;}
    }
    ensure(moved,"native smoke: all four movement directions were blocked")?;
    key(&mut game,&mut ui,Key::V,&save,&mut recording,&mut saver)?;
    let action=game.scenario_action()?;
    ui.selection=world_view::menu_entries(&game,&ui).iter().position(|e|e.action==Some(action)).ok_or_else(||Error::invalid("native smoke: scenario start row is not enabled"))?;
    present(&mut window,&game,&ui,&mut frame)?;frame.write_bmp(dir.join("04-offer.bmp"))?;
    key(&mut game,&mut ui,Key::Enter,&save,&mut recording,&mut saver)?;
    let id=*game.work.orders.keys().next_back().ok_or_else(||Error::invalid("native smoke: Enter did not create work"))?;
    key(&mut game,&mut ui,Key::Escape,&save,&mut recording,&mut saver)?;
    for _ in 0..12 {
        let ticks=ui.clock.frame_budget(std::time::Duration::from_millis(17),false);
        ui.clock.advance_frame(&mut game,ticks)?;ui.sync_time();present(&mut window,&game,&ui,&mut frame)?;
    }
    frame.write_bmp(dir.join("05-labor.bmp"))?;
    ensure(game.work.orders[&id].progress_ticks>0,"native smoke: manual work did not advance")?;
    key(&mut game,&mut ui,Key::P,&save,&mut recording,&mut saver)?;ensure(ui.paused,"native smoke: P did not pause")?;
    let tick=game.tick;for _ in 0..3 {present(&mut window,&game,&ui,&mut frame)?;}ensure(game.tick==tick,"rendering advanced authority")?;
    key(&mut game,&mut ui,Key::N,&save,&mut recording,&mut saver)?;ensure(ui.paused&&game.tick==tick+1,"single-step changed more than one tick")?;
    key(&mut game,&mut ui,Key::F5,&save,&mut recording,&mut saver)?;saver.flush()?;
    let saved=game.checksum();game.advance(2)?;
    key(&mut game,&mut ui,Key::F9,&save,&mut recording,&mut saver)?;ensure(game.checksum()==saved,"native smoke: save/load state mismatch")?;
    frame.clear_presentation();
    key(&mut game,&mut ui,Key::Y,&save,&mut recording,&mut saver)?;
    present(&mut window,&game,&ui,&mut frame)?;frame.write_bmp(dir.join("06-time.bmp"))?;
    key(&mut game,&mut ui,Key::J,&save,&mut recording,&mut saver)?;
    present(&mut window,&game,&ui,&mut frame)?;frame.write_bmp(dir.join("07-goals.bmp"))?;
    let before_workshop=game.checksum();
    let workshop=game.economy.buildings.iter().find(|b|b.kind=="workshop").ok_or_else(||Error::invalid("missing workshop for native panel smoke"))?.id;
    world_view::experience_ui::select_target(&game,&mut ui,world_runtime::targets::TargetRef::Building(workshop));
    key(&mut game,&mut ui,Key::Z,&save,&mut recording,&mut saver)?;
    ensure(ui.panel==Panel::Atelier,"Z did not open the selected workshop")?;
    present(&mut window,&game,&ui,&mut frame)?;frame.write_bmp(dir.join("08-workshop.bmp"))?;
    ensure(game.checksum()==before_workshop,"opening workshop panel changed the world")?;
    let at=game.player.position.tile();let coins=game.player.coins;let bag=game.player.inventory.clone();
    world_view::experience_ui::select_target(&game,&mut ui,world_runtime::targets::TargetRef::Tile(at));
    key(&mut game,&mut ui,Key::F2,&save,&mut recording,&mut saver)?;
    ensure(game.autonomy.approach.is_some(),"F2 did not dispatch an explicit approach")?;
    game.advance(3)?;
    ensure(game.autonomy.outcome.as_ref().is_some_and(|o|o.status==world_runtime::autonomy::ApproachStatus::Arrived),"approach did not arrive")?;
    ensure(game.player.coins==coins&&game.player.inventory==bag,"inspection spent money or material")?;
    present(&mut window,&game,&ui,&mut frame)?;frame.write_bmp(dir.join("09-approach.bmp"))?;
    let before_orders=game.checksum();
    key(&mut game,&mut ui,Key::F3,&save,&mut recording,&mut saver)?;
    ensure(ui.panel==Panel::Orders,"F3 did not open the agreement board")?;
    present(&mut window,&game,&ui,&mut frame)?;frame.write_bmp(dir.join("10-agreements.bmp"))?;
    ensure(game.checksum()==before_orders,"reading local agreements changed authority")?;
    game.validate()?;
    // F9 starts a new segment. Advance and capture it explicitly to check normal replay integration.
    game.advance(3)?;let tape=ReplayTape::capture(recording.base.clone(),recording.sequence,&game)?;
    let replay=tape.play(storage::ReplayBudget::default())?;ensure(replay.checksum()==game.checksum(),"native replay diverged")?;
    tape.write(&dir.join("smoke.lpwr"))?;
    fs::write(dir.join("report.json"),format!("{{\"passed\":true,\"native_window\":true,\"synthetic_host_input\":true,\"physical_keyboard_tested\":false,\"visual_quality_approved\":false,\"chinese_font_loaded\":{},\"agreement_panel\":true,\"contract_settlement_native_tested\":false,\"workshop_panel\":true,\"approach_action\":true,\"production_lifecycle_native_tested\":false,\"target_selection\":true,\"guide_panel\":true,\"menu_pause\":true,\"time_panel\":true,\"movement\":true,\"menu_submit\":true,\"pause_and_step\":true,\"save_load\":true,\"replay\":true,\"checksum\":\"{:016x}\"}}",ui.chinese,game.checksum()))?;
    println!("Native smoke completed: {}",dir.display());Ok(())
}
