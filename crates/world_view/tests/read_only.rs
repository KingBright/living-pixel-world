use world_runtime::{Game,Settings};
use world_view::{Frame,UiState,Panel,WIDTH,HEIGHT};
#[test]
fn every_panel_renders_without_advancing_authoritative_state() {
    let game=Game::new(Settings{seed:42,size_m:1024,active_radius:0,sandbox:false}).unwrap();
    let before=game.checksum();let mut frame=Frame::new();
    for panel in [Panel::None,Panel::Inventory,Panel::Gather,Panel::Crafting,Panel::Market,Panel::Journal,Panel::Storage,Panel::Map,Panel::Help] {
        let ui=UiState{panel,..UiState::default()};world_view::render(&game,&ui,&mut frame);
        assert_eq!(game.checksum(),before);assert_eq!(frame.pixels.len(),WIDTH*HEIGHT);
    }
}
