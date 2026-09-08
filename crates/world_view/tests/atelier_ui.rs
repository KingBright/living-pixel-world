use world_runtime::{Action,Game,Settings,targets::TargetRef,autonomy::Arrival};
use world_view::{Frame,UiState,Panel,experience_ui::{self,UiEffect}};
fn world()->Game{Game::new(Settings{seed:42,size_m:1024,active_radius:0,sandbox:false}).unwrap()}
#[test] fn no_workshop_selection_is_not_redirected_to_a_nearby_building(){
    let g=world();let ui=UiState{panel:Panel::Atelier,..Default::default()};
    assert!(world_view::menu_entries(&g,&ui).iter().all(|r|r.action.is_none()));
}
#[test] fn selected_workshop_page_and_context_are_read_only(){
    let g=world();let mut ui=UiState::default();experience_ui::select_target(&g,&mut ui,TargetRef::Building(10008));assert_eq!(ui.workshop,Some(10008));
    let before=g.checksum();ui.panel=Panel::Atelier;let mut frame=Frame::new();world_view::render(&g,&ui,&mut frame);assert_eq!(g.checksum(),before);
    assert!(world_view::menu_entries(&g,&ui).iter().any(|r|matches!(r.action,Some(Action::RentWorkshop{building:10008,..}))));
}
#[test] fn context_approach_is_an_explicit_action_not_a_purchase(){
    let g=world();let mut ui=UiState::default();experience_ui::select_target(&g,&mut ui,TargetRef::Building(10008));ui.panel=Panel::Context;
    let rows=world_view::menu_entries(&g,&ui);ui.selection=rows.iter().position(|r|r.label.contains("Walk")||r.label.contains("走近")).unwrap();let before=g.checksum();
    assert!(matches!(experience_ui::activate(&g,&mut ui),UiEffect::Action(Action::Approach{arrival:Arrival::Inspect,..})));assert_eq!(g.checksum(),before);
}
#[test] fn loading_clears_presentation_selection_without_destroying_authoritative_jobs(){
    let g=world();let before=g.checksum();let mut ui=UiState{workshop:Some(10008),workshop_page:2,..Default::default()};ui.reset_for_loaded_world();assert!(ui.workshop.is_none());assert_eq!(ui.workshop_page,0);assert_eq!(g.checksum(),before);
}
