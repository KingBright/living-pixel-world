use world_runtime::{Game,Settings};
use world_view::{Frame,Panel,UiState};
#[test]
fn project_panel_and_site_drawing_are_read_only() {
    let mut game=Game::new_scenario(Settings{seed:42,size_m:1024,active_radius:0,sandbox:false},"dry-fields").unwrap();
    let mut ui=UiState::default();ui.panel=Panel::Work;
    let before=game.checksum();let entries=world_view::menu_entries(&game,&ui);
    assert!(entries.iter().any(|e|e.label.starts_with("START")));
    let mut frame=Frame::new();world_view::render(&game,&ui,&mut frame);assert_eq!(before,game.checksum());
    game.command(game.scenario_action().unwrap()).unwrap();
    let before=game.checksum();world_view::render(&game,&ui,&mut frame);assert_eq!(before,game.checksum());
}
#[test]
fn unavailable_construction_is_visible_but_not_submittable_from_the_panel() {
    let mut game=Game::new_scenario(Settings{seed:42,size_m:1024,active_radius:0,sandbox:false},"dry-fields").unwrap();
    game.player.inventory.stacks.clear();let mut ui=UiState::default();ui.panel=Panel::Work;
    let entries=world_view::menu_entries(&game,&ui);
    assert!(entries.iter().any(|e|e.label.starts_with("BLOCKED")&&e.action.is_none()&&e.detail.contains("Need")));
}
