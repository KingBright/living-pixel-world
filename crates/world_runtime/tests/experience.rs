//! Consolidated 0.7 regression cases. Fixture state edits below are not production shortcuts.
use std::{sync::OnceLock,time::Duration};
use world_runtime::{Action,Game,Settings,Position,Pos,activity::{ActorRef,ActivityKind},targets::TargetRef,
    field_guide::GuideStage,session::{SessionClock,PauseCause,BoundedWait,WaitFor,WaitStop}};
fn world()->Game{
    static BASE:OnceLock<Game>=OnceLock::new();
    BASE.get_or_init(||Game::new_scenario(Settings{seed:42,size_m:1024,active_radius:0,sandbox:false},"dry-fields").unwrap()).clone()
}
#[test] fn target_keys_roundtrip_and_bad_forms_fail(){
    for t in [TargetRef::Person(1),TargetRef::Work(2),TargetRef::Market(100),TargetRef::Building(4),TargetRef::Road(5),TargetRef::Structure(6),TargetRef::Irrigation(7),TargetRef::Loot(8),TargetRef::Tile(Pos::new(-2,30))]{assert_eq!(TargetRef::parse(&t.key()),Some(t));}
    for key in ["person","person:x","tile:1","tile:1:2:3","door:3"]{assert_eq!(TargetRef::parse(key),None);}
}
#[test] fn all_experience_queries_are_read_only(){
    let g=world();let hash=g.checksum();let actions=g.actions.len();
    for line in ["targets","guide","activity player"]{let words=line.split_whitespace().map(String::from).collect::<Vec<_>>();world_runtime::protocol::query(&g,&words).unwrap();}
    g.field_guide(true);g.nearby_targets(u32::MAX);g.actor_activity(ActorRef::Player);
    assert_eq!(g.checksum(),hash);assert_eq!(g.actions.len(),actions);
}
#[test] fn target_identity_survives_people_reordering(){
    let mut g=world();let id=g.society.people[0].id;let before=g.target_details(TargetRef::Person(id)).unwrap();
    g.society.people.reverse();assert_eq!(g.target_details(TargetRef::Person(id)),Some(before));
}
#[test] fn removed_target_does_not_resolve_to_another_person(){
    let mut g=world();let id=g.society.people[0].id;g.society.people.remove(0);assert!(g.target_details(TargetRef::Person(id)).is_none());
}
#[test] fn target_position_tracks_person_not_original_tile(){
    let mut g=world();let id=g.society.people[0].id;let next=g.society.people[0].position.tile().offset(2,1);
    g.society.people[0].position=Position::at(next);assert_eq!(g.target_details(TargetRef::Person(id)).unwrap().at,next);
}
#[test] fn nearby_targets_are_bounded_sorted_and_repeatable(){
    let g=world();let a=g.nearby_targets(10000);assert!(a.len()<=64);assert!(a.iter().all(|t|t.distance2<=4096));
    assert!(a.windows(2).all(|p|(p[0].distance2,p[0].target)<=(p[1].distance2,p[1].target)));assert_eq!(a,g.nearby_targets(10000));
}
#[test] fn activity_does_not_confuse_work_intent_with_displacement(){
    let mut g=world();let p=&mut g.society.people[0];p.intent=world_runtime::society::Intent::Work;p.position=Position::at(p.workplace);p.destination=p.workplace;let id=p.id;
    let state=g.actor_activity(ActorRef::Person(id)).unwrap();assert!(!state.wants_motion);assert_eq!(state.kind,ActivityKind::Working);
}
#[test] fn player_rest_and_death_have_explicit_states(){
    let mut g=world();g.player.sleeping=true;assert_eq!(g.actor_activity(ActorRef::Player).unwrap().kind,ActivityKind::Resting);
    g.player.hp=0;assert_eq!(g.actor_activity(ActorRef::Player).unwrap().kind,ActivityKind::Incapacitated);
}
#[test] fn work_activity_exposes_real_order_progress(){
    let mut g=world();g.command(g.scenario_action().unwrap()).unwrap();let id=g.work.player_active.unwrap();
    let s=g.actor_activity(ActorRef::Player).unwrap();assert_eq!(s.work,Some(id));assert_eq!(s.progress,Some((0,g.work.orders[&id].labor_ticks)));
}
#[test] fn guide_uses_conditions_not_scenario_key(){
    let mut g=world();let before=g.field_guide(false);g.scenario.as_mut().unwrap().key="different-label".into();assert_eq!(g.field_guide(false),before);
}
#[test] fn guide_reports_paused_order_without_spawning_work(){
    let mut g=world();g.command(g.scenario_action().unwrap()).unwrap();let id=g.work.player_active.unwrap();g.command(Action::PauseWork{id}).unwrap();
    let hash=g.checksum();let guide=g.field_guide(false);assert_eq!(guide.stage,GuideStage::Paused);assert_eq!(guide.suggested_action,Some(Action::ResumeWork{id}));assert_eq!(g.checksum(),hash);
}
#[test] fn material_preparation_route_does_not_grant_supplies(){
    let settings=Settings{seed:42,size_m:1024,active_radius:0,sandbox:false};
    let g=world_runtime::scenarios::ScenarioDefinition::parse(include_str!("../../../assets/scenarios/river-journey.tsv")).unwrap().instantiate(settings,world_runtime::content::Catalog::builtin().unwrap()).unwrap();
    assert_eq!(g.player.inventory.count(g.catalog.item_id("plank").unwrap()),0);
    let before=g.checksum();assert_eq!(g.field_guide(false).stage,GuideStage::Supplies);assert_eq!(g.checksum(),before);
}
#[test] fn guide_text_has_every_stage_in_both_languages(){
    let source=include_str!("../../../assets/guides/field-guide.tsv");
    for stage in ["explore","supplies","approach","ready","labor","paused","blocked","transport","water","contract","debrief"]{
        let row=source.lines().find(|line|line.starts_with(&format!("{stage}\t"))).unwrap();let fields:Vec<_>=row.split('\t').collect();assert_eq!(fields.len(),5);assert!(fields.iter().all(|s|!s.is_empty()));
    }
}
#[test] fn menu_pause_and_manual_pause_are_independent(){
    let mut c=SessionClock::default();assert_eq!(c.pause_reason(true),Some(PauseCause::Menu));assert_eq!(c.pause_reason(false),None);
    c.toggle_pause();assert_eq!(c.pause_reason(false),Some(PauseCause::Manual));c.pause_in_menus=false;assert_eq!(c.pause_reason(true),Some(PauseCause::Manual));
}
#[test] fn focus_return_never_silently_resumes(){
    let mut c=SessionClock::default();c.set_focus(false);c.set_focus(true);assert_eq!(c.pause_reason(false),Some(PauseCause::FocusLost));assert_eq!(c.frame_budget(Duration::from_secs(1),false),0);c.toggle_pause();assert_eq!(c.pause_reason(false),None);
}
#[test] fn sixty_hz_accumulator_is_exact_for_one_second(){
    let mut c=SessionClock::default();let mut ticks=0;for _ in 0..1000{ticks+=c.frame_budget(Duration::from_millis(1),false);}assert_eq!(ticks,60);
}
#[test] fn frame_debt_is_carried_and_bounded_not_silently_dropped(){
    let mut c=SessionClock::default();c.speed=16;
    assert_eq!(c.frame_budget(Duration::from_secs(1),false),64);let mut total=64;
    for _ in 0..14{total+=c.frame_budget(Duration::ZERO,false);}assert_eq!(total,960);
}
#[test] fn suspended_host_requires_resume_instead_of_catchup(){
    let mut c=SessionClock::default();assert_eq!(c.frame_budget(Duration::from_secs(3),false),0);assert_eq!(c.pause_reason(false),Some(PauseCause::Suspension));
}
#[test] fn menu_elapsed_time_is_not_accumulated_for_later(){
    let mut c=SessionClock::default();assert_eq!(c.frame_budget(Duration::from_secs(2),true),0);assert_eq!(c.frame_budget(Duration::ZERO,false),0);
}
#[test] fn loaded_world_resets_host_time_without_changing_game(){
    let g=world();let before=g.checksum();let mut c=SessionClock::default();c.speed=16;c.reset_after_load();assert!(c.manual_pause);assert!(c.wait.is_none());assert_eq!(g.checksum(),before);
}
#[test] fn invalid_wait_budget_never_changes_the_world(){
    let g=world();let before=g.checksum();assert!(BoundedWait::begin(&g,WaitFor::Minutes(0)).is_err());assert!(BoundedWait::begin(&g,WaitFor::Minutes(1441)).is_err());assert_eq!(g.checksum(),before);
}
#[test] fn unknown_wait_target_is_rejected_without_advancing(){
    let g=world();let before=g.tick;assert!(BoundedWait::begin(&g,WaitFor::Objective{key:"unknown".into(),max_minutes:5}).is_err());assert!(BoundedWait::begin(&g,WaitFor::Work{id:99,max_minutes:5}).is_err());assert_eq!(g.tick,before);
}
// Wait evaluation tests deliberately remove only local hazard observations in a controlled fixture.
fn calm()->Game{
    let mut g=world();g.ecology.active.clear();g.player.wanted=0;
    for c in &mut g.atlas.cells{c.fire=0;}
    for w in &mut g.weather.cells{w.kind=world_runtime::weather::WeatherKind::Clear;}
    g
}
#[test] fn movement_blocks_wait_before_any_simulation(){
    let mut g=calm();g.player.dx=1;let before=g.tick;let mut w=BoundedWait::begin(&g,WaitFor::Minutes(5)).unwrap();assert_eq!(w.stop,Some(WaitStop::Movement));assert_eq!(w.pump(&mut g,200),0);assert_eq!(g.tick,before);
}
#[test] fn damage_interrupts_a_wait_immediately(){
    let mut g=calm();let mut w=BoundedWait::begin(&g,WaitFor::Minutes(5)).unwrap();assert!(w.stop.is_none());g.player.hp-=1;w.observe(&g);assert_eq!(w.stop,Some(WaitStop::Damaged));
}
#[test] fn hunger_interrupts_without_consuming_food_for_player(){
    let mut g=calm();let inventory=g.player.inventory.clone();let mut w=BoundedWait::begin(&g,WaitFor::Minutes(5)).unwrap();g.player.hunger=850;w.observe(&g);assert_eq!(w.stop,Some(WaitStop::CriticalHunger));assert_eq!(g.player.inventory,inventory);
}
#[test] fn deadline_returns_failure_without_inventing_progress(){
    let mut g=calm();let mut w=BoundedWait::begin(&g,WaitFor::Objective{key:"watering".into(),max_minutes:1}).unwrap();assert!(w.stop.is_none());let water=g.water.clone();g.tick=w.deadline_tick;w.observe(&g);assert_eq!(w.stop,Some(WaitStop::BudgetExpired));assert_eq!(g.objectives.entries.iter().find(|o|o.key=="watering").unwrap().progress,0);assert_eq!(g.water,water);
}
#[test] fn paused_work_returns_its_obstruction(){
    let mut g=calm();g.command(g.scenario_action().unwrap()).unwrap();let id=g.work.player_active.unwrap();g.command(Action::PauseWork{id}).unwrap();let w=BoundedWait::begin(&g,WaitFor::Work{id,max_minutes:5}).unwrap();assert!(matches!(w.stop,Some(WaitStop::WorkBlocked(_))));
}
#[test] fn cancel_wait_retains_elapsed_time_and_is_idempotent(){
    let g=calm();let mut w=BoundedWait::begin(&g,WaitFor::Minutes(5)).unwrap();w.cancel();w.cancel();assert_eq!(w.stop,Some(WaitStop::Cancelled));assert_eq!(w.last_tick,g.tick);
}
#[test] fn rendering_time_policy_cannot_change_canonical_snapshot_format(){
    let g=world();let bytes=world_runtime::storage::snapshot_bytes(&g).unwrap();
    let mut clock=SessionClock::default();clock.speed=16;clock.pause_in_menus=false;
    assert_eq!(world_runtime::storage::snapshot_bytes(&g).unwrap(),bytes);
    // Host settings remain outside the canonical schema, including after new domain fields were added.
    let loaded=world_runtime::storage::from_snapshot(&bytes).unwrap();assert_eq!(loaded.checksum(),g.checksum());
}

#[test] fn inactive_host_rejects_wait_without_unpausing_or_advancing(){
    let g=calm();let tick=g.tick;let mut c=SessionClock::default();c.set_focus(false);
    assert!(c.start_wait(&g,WaitFor::Minutes(5)).is_err());assert!(c.wait.is_none());
    assert_eq!(c.pause_reason(false),Some(PauseCause::FocusLost));assert_eq!(g.tick,tick);
}
#[test] fn reset_load_discards_old_wait_outcome_and_speed(){
    let mut c=SessionClock::default();c.speed=16;c.last_wait=Some((20,WaitStop::Cancelled));
    c.reset_after_load();assert_eq!(c.speed,1);assert!(c.last_wait.is_none());assert!(c.manual_pause);
}
