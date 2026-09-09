use std::sync::OnceLock;
use world_runtime::{Game,Settings,Pos,Position,activity::{ActorRef,ActivityKind},targets::TargetRef};
use world_view::{actors::{ActorAnimator,Facing},experience_ui::{self,UiEffect},Frame,Panel,UiState};
fn world()->Game{
    static BASE:OnceLock<Game>=OnceLock::new();
    BASE.get_or_init(||Game::new_scenario(Settings{seed:42,size_m:1024,active_radius:0,sandbox:false},"dry-fields").unwrap()).clone()
}
#[test] fn opening_context_is_not_an_implicit_gameplay_action(){
    let g=world();let mut ui=UiState::default();let hash=g.checksum();let n=g.actions.len();experience_ui::open_context(&g,&mut ui);
    assert_eq!(ui.panel,Panel::Context);assert!(ui.focus.is_some());assert_eq!(g.checksum(),hash);assert_eq!(g.actions.len(),n);
}
#[test] fn explicit_target_selection_never_falls_back_to_nearest_person(){
    let mut g=world();let id=g.society.people[0].id;let mut ui=UiState::default();experience_ui::select_target(&g,&mut ui,TargetRef::Person(id));g.society.people.remove(0);
    experience_ui::open_context(&g,&mut ui);assert_eq!(ui.focus,Some(TargetRef::Person(id)));
    assert!(world_view::menu_entries(&g,&ui).iter().all(|e|e.action.is_none()));
}
#[test] fn market_panel_keeps_the_selected_market_identity(){
    let g=world();let mut ui=UiState::default();let id=g.economy.settlements[1].id;
    experience_ui::select_target(&g,&mut ui,TargetRef::Market(id));ui.panel=Panel::Market;
    let rows=world_view::menu_entries(&g,&ui);assert!(!rows.is_empty());assert!(rows.iter().all(|r|r.detail.contains(&g.economy.settlements[1].name)||r.action.is_none()));
    for row in rows{if let Some(world_runtime::Action::Buy{town,..})=row.action{assert_eq!(town,1);}}
}
#[test] fn distant_tile_is_not_silently_replaced_by_the_player_tile(){
    let g=world();let p=g.player.position.tile().offset(15,0);let ui=UiState{panel:Panel::Gather,inspect:Some(p),..Default::default()};
    for row in world_view::menu_entries(&g,&ui){assert!(row.action.is_none(),"far resource offer must not become a local action");}
}
#[test] fn cycle_is_a_presentation_change_only(){
    let g=world();let mut ui=UiState::default();let before=g.checksum();for _ in 0..80{experience_ui::cycle_target(&g,&mut ui);}assert_eq!(g.checksum(),before);
}
#[test] fn context_guide_and_time_panels_render_read_only(){
    let g=world();let before=g.checksum();let mut ui=UiState::default();experience_ui::cycle_target(&g,&mut ui);let mut f=Frame::new();
    for panel in [Panel::Context,Panel::Guide,Panel::Time]{ui.panel=panel;ui.sync_time();world_view::render(&g,&ui,&mut f);assert_eq!(g.checksum(),before);assert!(!world_view::menu_entries(&g,&ui).is_empty());}
}
#[test] fn wait_selection_emits_a_host_request_not_a_world_mutation(){
    let g=world();let mut ui=UiState{panel:Panel::Time,..Default::default()};let before=g.checksum();
    ui.selection=world_view::menu_entries(&g,&ui).iter().position(|r|r.label=="Wait 5 game minutes").unwrap();
    assert!(matches!(experience_ui::activate(&g,&mut ui),UiEffect::Wait(_)));assert_eq!(g.checksum(),before);
}
#[test] fn menu_preference_changes_do_not_unpause_manual_pause(){
    let g=world();let mut ui=UiState{panel:Panel::Time,..Default::default()};ui.clock.manual_pause=true;ui.selection=1;
    experience_ui::activate(&g,&mut ui);assert!(!ui.clock.pause_in_menus);assert!(ui.paused);
}
#[test] fn ui_reset_clears_stale_selection_and_pauses_after_load(){
    let mut ui=UiState{focus:Some(TargetRef::Person(999)),waypoint:Some(TargetRef::Tile(Pos::new(1,1))),..Default::default()};ui.reset_for_loaded_world();assert!(ui.focus.is_none());assert!(ui.waypoint.is_none());assert!(ui.paused);assert!(ui.reset_visuals);
}
#[test] fn gait_requires_observed_displacement_not_work_intent(){
    let g=world();let mut s=g.actor_activity(ActorRef::Player).unwrap();s.kind=ActivityKind::Working;s.wants_motion=true;let mut a=ActorAnimator::default();
    assert!(!a.sample(&s,100).moving);assert!(!a.sample(&s,110).moving);
    s.position.x+=256;let p=a.sample(&s,111);assert!(p.moving);assert_ne!(p.foot,0);
}
#[test] fn paused_redraw_has_identical_pose_and_pixels(){
    let g=world();let mut s=g.actor_activity(ActorRef::Player).unwrap();let mut a=ActorAnimator::default();a.sample(&s,100);s.position.x+=256;let pose=a.sample(&s,101);assert_eq!(a.sample(&s,101),pose);
    let mut f=Frame::new();let ui=UiState::default();world_view::render(&g,&ui,&mut f);let pixels=f.pixels.clone();world_view::render(&g,&ui,&mut f);assert_eq!(pixels,f.pixels);
}
#[test] fn moving_redraw_preserves_displacement_facing_for_player_and_npcs(){
    let g=world();
    for actor in [ActorRef::Player,ActorRef::Person(g.society.people[0].id)] {
        for (dx,dy,facing) in [(256,0,Facing::East),(-256,0,Facing::West),(0,-256,Facing::North),(0,256,Facing::South)] {
            let mut s=g.actor_activity(actor).unwrap();s.facing=Pos::new(0,-1);
            let mut a=ActorAnimator::default();a.sample(&s,100);
            s.position.x+=dx;s.position.y+=dy;let pose=a.sample(&s,101);
            assert!(pose.moving);assert_eq!(pose.facing,facing);
            for _ in 0..5{assert_eq!(a.sample(&s,101),pose);}
        }
    }
}
#[test] fn stopping_resumes_reported_facing_and_stationary_turns_remain_visible(){
    let g=world();let mut s=g.actor_activity(ActorRef::Player).unwrap();s.facing=Pos::new(0,1);
    let mut a=ActorAnimator::default();a.sample(&s,100);s.position.x+=256;
    assert_eq!(a.sample(&s,101).facing,Facing::East);
    let stopped=a.sample(&s,102);assert!(!stopped.moving);assert_eq!(stopped.facing,Facing::South);
    s.facing=Pos::new(-1,0);let turned=a.sample(&s,102);
    assert!(!turned.moving);assert_eq!(turned.facing,Facing::West);assert_eq!(a.sample(&s,102),turned);
}
#[test] fn teleport_and_long_sampling_gaps_do_not_create_running_animation(){
    let g=world();let mut s=g.actor_activity(ActorRef::Player).unwrap();let mut a=ActorAnimator::default();a.sample(&s,10);
    s.position.x+=3000;assert!(!a.sample(&s,11).moving);s.position.x+=40;assert!(!a.sample(&s,1000).moving);
}
#[test] fn animation_cache_is_bounded_and_can_be_discarded(){
    let g=world();let mut state=g.actor_activity(ActorRef::Player).unwrap();let mut a=ActorAnimator::default();
    for id in 0..300{state.actor=ActorRef::Person(id);a.sample(&state,id+100);}assert!(a.len()<=256);a.clear();assert!(a.is_empty());
}
#[test] fn back_and_side_views_are_distinct_without_changing_authority(){
    let mut g=world();let mut f=Frame::new();let ui=UiState{guide_visible:false,..Default::default()};
    g.player.facing=Pos::new(0,-1);world_view::render(&g,&ui,&mut f);let back=f.pixels.clone();g.player.facing=Pos::new(1,0);f.clear_presentation();let before=g.checksum();world_view::render(&g,&ui,&mut f);assert_ne!(back,f.pixels);assert_eq!(g.checksum(),before);
}
#[test] fn hit_testing_uses_visible_body_above_feet(){
    let mut g=world();let at=g.player.position.tile().offset(3,0);let id=g.society.people[0].id;
    for p in &mut g.society.people{p.position=Position::at(at.offset(200,200));}
    g.society.people[0].position=Position::at(at);
    let (x,y)=world_view::world_to_screen(&g,Position::at(at));assert_eq!(experience_ui::pick(&g,x,y-38),TargetRef::Person(id));
}

#[test] fn overlays_capture_pointer_instead_of_operating_on_the_world_behind_them(){
    let mut ui=UiState::default();assert!(experience_ui::captures_pointer(&ui,20,100));
    assert!(!experience_ui::captures_pointer(&ui,480,300));ui.guide_visible=false;
    assert!(!experience_ui::captures_pointer(&ui,20,100));ui.focus=Some(TargetRef::Person(1));
    assert!(experience_ui::captures_pointer(&ui,600,90));ui.panel=Panel::Guide;
    assert!(experience_ui::captures_pointer(&ui,480,300));
}
#[test] fn a_subtile_person_is_selected_at_the_actual_render_position(){
    let mut g=world();let at=g.player.position.tile().offset(3,0);let id=g.society.people[0].id;
    for p in &mut g.society.people{p.position=Position::at(at.offset(200,200));}
    g.society.people[0].position=Position{ x:at.x*256+253, y:at.y*256+253 };
    let (x,y)=world_view::world_to_screen(&g,g.society.people[0].position);
    assert_eq!(experience_ui::pick(&g,x+8,y-38),TargetRef::Person(id));
}
