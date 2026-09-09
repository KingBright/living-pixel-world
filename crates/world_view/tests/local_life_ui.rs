use world_runtime::{Action,Game,Settings,scenarios::ScenarioDefinition};
use world_view::{UiState,Panel,menu_entries,experience_ui::{activate,UiEffect}};
fn world()->Game {ScenarioDefinition::parse(include_str!("../../../assets/scenarios/autumn-orders.tsv")).unwrap().instantiate(Settings{seed:42,size_m:1024,active_radius:0,sandbox:false},world_runtime::content::Catalog::builtin().unwrap()).unwrap()}
fn ui(g:&Game)->UiState{UiState{panel:Panel::Orders,order_focus:Some(world_runtime::life_protocol::resolve(g,"supply:0:firewood").unwrap()),..UiState::default()}}
#[test] fn agreement_panel_and_activation_navigation_are_read_only(){let g=world();let mut u=ui(&g);let hash=g.checksum();assert!(!menu_entries(&g,&u).is_empty());u.selection=0;activate(&g,&mut u);assert!(u.order_focus.is_none());assert_eq!(hash,g.checksum());}
#[test] fn reduced_quantity_uses_an_authoritative_action(){
    let g=world();let mut u=ui(&g);let id=u.order_focus.unwrap();let a=Action::AcceptQuantity{contract:id,quantity:1};
    u.selection=menu_entries(&g,&u).iter().position(|e|e.action==Some(a)).unwrap();assert!(matches!(activate(&g,&mut u),UiEffect::Action(x) if x==a));
}
#[test] fn invalid_delivery_explains_failure_without_execution(){
    let mut g=world();let mut u=ui(&g);let id=u.order_focus.unwrap();g.command(Action::AcceptQuantity{contract:id,quantity:2}).unwrap();
    let entries=menu_entries(&g,&u);u.selection=entries.iter().position(|e|e.label.contains("Deliver")).unwrap();assert!(entries[u.selection].action.is_none());
    let hash=g.checksum();assert!(matches!(activate(&g,&mut u),UiEffect::None));assert!(!u.message.is_empty());assert_eq!(hash,g.checksum());
}
#[test] fn cancellation_requires_a_separate_review_step(){
    let mut g=world();let mut u=ui(&g);let id=u.order_focus.unwrap();g.command(Action::AcceptQuantity{contract:id,quantity:2}).unwrap();
    u.selection=menu_entries(&g,&u).iter().position(|e|e.label.contains("Discuss cancelling")).unwrap();assert!(matches!(activate(&g,&mut u),UiEffect::None));assert_eq!(u.cancel_order_confirm,Some(id));
    u.selection=menu_entries(&g,&u).iter().position(|e|e.action==Some(Action::Abandon{contract:id})).unwrap();assert!(matches!(activate(&g,&mut u),UiEffect::Action(Action::Abandon{contract}) if contract==id));
}
#[test] fn loading_clears_old_agreement_selection_and_confirmation(){let g=world();let mut u=ui(&g);u.cancel_order_confirm=u.order_focus;u.reset_for_loaded_world();assert!(u.order_focus.is_none()&&u.cancel_order_confirm.is_none());}
#[test] fn original_journal_still_maps_each_contract_to_its_own_action(){let g=world();let u=UiState{panel:Panel::Journal,..UiState::default()};for row in menu_entries(&g,&u){if let Some(Action::Accept{contract})=row.action{assert!(g.quests.find(contract).is_some());}}}
