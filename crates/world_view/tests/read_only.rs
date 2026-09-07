use world_runtime::{Game,Settings};
use world_view::{Frame,UiState,Panel,WIDTH,HEIGHT};
#[test]
fn every_panel_renders_without_advancing_authoritative_state() {
    let game=Game::new(Settings{seed:42,size_m:1024,active_radius:0,sandbox:false}).unwrap();
    let before=game.checksum();let mut frame=Frame::new();
    for panel in [Panel::None,Panel::Inventory,Panel::Gather,Panel::Crafting,Panel::Market,Panel::Journal,Panel::Storage,Panel::Map,Panel::Help,Panel::Dialogue,Panel::Council,Panel::Gardening,Panel::Use] {
        let ui=UiState{panel,speaker:Some(game.society.people[0].id),..UiState::default()};world_view::render(&game,&ui,&mut frame);
        assert_eq!(game.checksum(),before);assert_eq!(frame.pixels.len(),WIDTH*HEIGHT);
    }
}
#[test]
fn night_light_changes_pixels_without_mutating_the_world() {
    let mut game=Game::new(Settings{seed:42,size_m:1024,active_radius:0,sandbox:false}).unwrap();game.tick=0;
    let mut dark=Frame::new();world_view::render(&game,&UiState::default(),&mut dark);
    game.player.light_until=1000;let before=game.checksum();let mut lit=Frame::new();world_view::render(&game,&UiState::default(),&mut lit);
    assert_eq!(game.checksum(),before);assert_ne!(dark.pixels,lit.pixels);
}
