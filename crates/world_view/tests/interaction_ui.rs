use world_runtime::{Game,Settings,Action,Position};
use world_view::{UiState,Panel,Frame};
#[test] fn market_menu_disables_the_same_invalid_offer_as_the_runtime() {
    let mut g=Game::new(Settings{seed:42,size_m:1024,active_radius:0,sandbox:false}).unwrap();g.player.position=Position::at(g.economy.settlements[0].center);
    g.economy.settlements[0].treasury+=g.player.coins;g.player.coins=0;
    let ui=UiState{panel:Panel::Market,..Default::default()};let entries=world_view::menu_entries(&g,&ui);
    assert!(!entries.is_empty());assert!(entries.iter().all(|e|e.action.is_none()));
    assert!(entries.iter().any(|e|e.detail.contains("money")));
}
#[test] fn goals_are_read_only_journal_rows_not_reward_commands() {
    let g=Game::new_scenario(Settings{seed:42,size_m:1024,active_radius:0,sandbox:false},"dry-fields").unwrap();let before=g.checksum();
    let ui=UiState{panel:Panel::Journal,chinese:true,..Default::default()};let e=world_view::menu_entries(&g,&ui);
    assert!(e[..g.objectives.entries.len()].iter().all(|e|e.action.is_none()));let mut frame=Frame::new();world_view::render(&g,&ui,&mut frame);assert_eq!(before,g.checksum());
}
#[test] fn shared_work_offer_is_the_one_used_for_start_menu_rows() {
    let g=Game::new_scenario(Settings{seed:42,size_m:1024,active_radius:0,sandbox:false},"dry-fields").unwrap();let ui=UiState{panel:Panel::Work,..Default::default()};
    let action=g.scenario_action().unwrap();let p=g.interaction_preview(action).unwrap();
    let entries=world_view::menu_entries(&g,&ui);let e=entries.iter().find(|e|e.action==Some(action)).unwrap();assert_eq!(p.detail(&g,false),e.detail);assert!(matches!(action,Action::StartWork{..}));
}
