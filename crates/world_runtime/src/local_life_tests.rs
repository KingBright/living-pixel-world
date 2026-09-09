use super::*;
use crate::{Settings,scenarios::ScenarioDefinition,codec::Binary,storage,protocol,storylets};
fn fuel()->Game {
    ScenarioDefinition::parse(include_str!("../../../assets/scenarios/autumn-orders.tsv")).unwrap()
        .instantiate(Settings{seed:42,size_m:1024,active_radius:0,sandbox:false},crate::content::Catalog::builtin().unwrap()).unwrap()
}
fn supply(g:&Game)->u64 {crate::life_protocol::resolve(g,"supply:0:firewood").unwrap()}
/// Controlled unit-test ownership setup; no extra goods or money are created.
fn stock_player(g:&mut Game,n:u32) {
    let item=g.catalog.item_id("firewood").unwrap();
    g.economy.settlements[1].inventory.transfer(&mut g.player.inventory,item,n).unwrap();
}
fn accepted(n:u32)->(Game,u64) {let mut g=fuel();let id=supply(&g);g.command(Action::AcceptQuantity{contract:id,quantity:n}).unwrap();(g,id)}
#[test] fn accepting_funds_the_entire_reduced_promise_without_minting_coins(){
    let mut g=fuel();let id=supply(&g);let treasury=g.economy.settlements[0].treasury;let coins=g.coin_total();let minute=g.minute();
    g.command(Action::AcceptQuantity{contract:id,quantity:4}).unwrap();let c=g.quests.find(id).unwrap();
    assert_eq!(c.quantity,4);assert_eq!(c.escrow,c.reward);assert_eq!(g.economy.settlements[0].treasury,treasury-c.reward);
    assert_eq!(c.deadline_minute,Some(minute+2880));assert_eq!(g.coin_total(),coins);g.validate().unwrap();
}
#[test] fn instalments_pay_the_same_total_as_one_delivery(){
    let (mut a,id)=accepted(4);stock_player(&mut a,4);let mut b=a.clone();let coins=a.coin_total();
    for _ in 0..4{a.command(Action::DeliverContract{contract:id,quantity:1}).unwrap();}
    b.command(Action::DeliverContract{contract:id,quantity:4}).unwrap();
    assert_eq!(a.player.coins,b.player.coins);assert_eq!(a.player.inventory,b.player.inventory);
    assert_eq!(a.quests.find(id).unwrap().terms.paid,b.quests.find(id).unwrap().terms.paid);
    assert_eq!(a.quests.life.standing,b.quests.life.standing);assert_eq!(a.coin_total(),coins);a.validate().unwrap();
}
#[test] fn rounding_is_cumulative_including_u64_boundary(){
    for quantity in 1..100 {for total in [1,7,80,u64::MAX] {
        let mut sum=0u64;let mut previous=0;
        for n in 1..=quantity{let paid=cumulative_payment(total,quantity,n).unwrap();sum+=paid-previous;previous=paid;}
        assert_eq!(sum,total);
    }}
    assert!(cumulative_payment(1,0,0).is_err());assert!(cumulative_payment(1,2,3).is_err());
}
#[test] fn part_delivery_does_not_complete_a_goal_or_reward_trust(){
    let (mut g,id)=accepted(4);stock_player(&mut g,4);
    g.command(Action::DeliverContract{contract:id,quantity:1}).unwrap();
    assert_eq!(g.quests.find(id).unwrap().status,ContractStatus::Accepted);
    assert_eq!(g.quests.life.standing[&0].completed,0);assert!(g.objectives.entries[0].completed_tick.is_none());
    assert_eq!(g.quests.life.receipts.last().unwrap().event,PromiseEvent::Delivery);
}
#[test] fn repeated_full_delivery_is_rejected_without_change(){
    let (mut g,id)=accepted(1);stock_player(&mut g,2);g.command(Action::DeliverContract{contract:id,quantity:1}).unwrap();
    let hash=g.checksum();assert!(g.command(Action::DeliverContract{contract:id,quantity:1}).is_err());assert_eq!(g.checksum(),hash);
}
#[test] fn missing_goods_fail_before_any_payment_or_receipt(){
    let (mut g,id)=accepted(2);let hash=g.checksum();assert!(g.command(Action::DeliverContract{contract:id,quantity:1}).is_err());assert_eq!(g.checksum(),hash);
}
#[test] fn a_stale_preview_never_authorizes_missing_goods(){
    let (mut g,id)=accepted(2);stock_player(&mut g,2);let action=Action::DeliverContract{contract:id,quantity:2};
    assert!(g.interaction_preview(action).unwrap().allowed());let item=g.catalog.item_id("firewood").unwrap();
    g.player.inventory.transfer(&mut g.economy.settlements[1].inventory,item,2).unwrap();
    let hash=g.checksum();assert!(g.command(action).is_err());assert_eq!(g.checksum(),hash);
}
#[test] fn destination_capacity_failure_is_atomic(){
    let (mut g,id)=accepted(1);stock_player(&mut g,1);let item=g.catalog.item_id("firewood").unwrap();
    // Deliberate invalid-capacity fixture to exercise a rejection, not a gameplay supply source.
    g.economy.settlements[0].inventory.stacks.insert(item,u32::MAX);
    let hash=g.checksum();assert!(g.command(Action::DeliverContract{contract:id,quantity:1}).is_err());assert_eq!(g.checksum(),hash);
}
#[test] fn wallet_overflow_is_atomic(){
    let (mut g,id)=accepted(1);stock_player(&mut g,1);g.player.coins=u64::MAX;
    let hash=g.checksum();assert!(g.command(Action::DeliverContract{contract:id,quantity:1}).is_err());assert_eq!(g.checksum(),hash);
}
#[test] fn cancellation_returns_only_unspent_funding(){
    let (mut g,id)=accepted(4);stock_player(&mut g,2);g.command(Action::DeliverContract{contract:id,quantity:2}).unwrap();
    let c=g.quests.find(id).unwrap().clone();let treasury=g.economy.settlements[0].treasury;let bag=g.player.inventory.clone();let stock=g.economy.settlements[0].inventory.clone();let wallet=g.player.coins;
    g.command(Action::Abandon{contract:id}).unwrap();
    assert_eq!(g.economy.settlements[0].treasury,treasury+c.escrow);assert_eq!(g.player.coins,wallet);assert_eq!(g.player.inventory,bag);assert_eq!(g.economy.settlements[0].inventory,stock);
    assert_eq!(g.quests.find(id).unwrap().terms.paid,c.terms.paid);assert_eq!(g.quests.life.standing[&0].reliability,-2);g.validate().unwrap();
    let hash=g.checksum();assert!(g.command(Action::Abandon{contract:id}).is_err());assert_eq!(g.checksum(),hash);
}
#[test] fn cancelled_procurement_cannot_be_reaccepted_to_reset_progress(){
    let (mut g,id)=accepted(4);g.command(Action::Abandon{contract:id}).unwrap();let hash=g.checksum();
    assert!(g.command(Action::Accept{contract:id}).is_err());assert_eq!(g.checksum(),hash);
}
#[test] fn authored_cancellation_can_resume_without_repaying_deliveries(){
    let mut g=fuel();let id=1001;g.quests.find_mut(id).unwrap().status=ContractStatus::Available;
    let wallet=g.player.coins;g.command(Action::Accept{contract:id}).unwrap();g.command(Action::DeliverContract{contract:id,quantity:2}).unwrap();
    g.command(Action::Abandon{contract:id}).unwrap();g.command(Action::Accept{contract:id}).unwrap();g.command(Action::DeliverContract{contract:id,quantity:4}).unwrap();
    assert_eq!(g.player.coins,wallet+80);assert_eq!(g.quests.find(id).unwrap().terms.paid,80);g.validate().unwrap();
}
#[test] fn signed_price_does_not_follow_later_market_prices(){
    let (mut g,id)=accepted(2);stock_player(&mut g,2);let c=g.quests.find(id).unwrap().clone();
    g.economy.settlements[0].prices.insert(c.item,9999);g.command(Action::DeliverContract{contract:id,quantity:2}).unwrap();
    assert_eq!(g.quests.find(id).unwrap().terms.paid,c.reward);
}
#[test] fn external_supply_closes_unsigned_notices_not_accepted_obligations(){
    let mut g=fuel();let id=supply(&g);let mut signed=g.clone();signed.command(Action::Accept{contract:id}).unwrap();
    for w in [&mut g,&mut signed] {
        let item=w.catalog.item_id("firewood").unwrap();let mut source=w.economy.settlements[1].inventory.clone();
        source.transfer(&mut w.economy.settlements[0].inventory,item,20).unwrap();w.economy.settlements[1].inventory=source;
        w.tick+=120;w.update_contracts().unwrap();
    }
    assert_eq!(g.quests.find(id).unwrap().status,ContractStatus::Withdrawn);assert!(g.quests.life.standing.is_empty());
    assert_eq!(signed.quests.find(id).unwrap().status,ContractStatus::Accepted);assert!(signed.quests.find(id).unwrap().escrow>0);
}
#[test] fn active_promises_prevent_duplicate_notice_generation(){
    let (mut g,id)=accepted(3);let demand=g.quests.find(id).unwrap().terms.demand;
    for n in 1..=5 {g.tick+=120;g.update_contracts().unwrap();assert_eq!(g.quests.contracts.iter().filter(|c|c.terms.demand==demand&&matches!(c.status,ContractStatus::Available|ContractStatus::Accepted)).count(),1,"pass {n}");}
    assert_eq!(g.quests.life.demands[&demand.unwrap()].promised,3);
}
#[test] fn unsigned_expiry_imposes_no_social_penalty(){
    let mut g=fuel();let id=supply(&g);let due=g.quests.find(id).unwrap().deadline_minute.unwrap();g.tick=(due+1)*120;g.update_contracts().unwrap();
    assert_eq!(g.quests.find(id).unwrap().status,ContractStatus::Expired);assert!(g.quests.life.receipts.is_empty());assert!(g.quests.life.standing.is_empty());g.validate().unwrap();
}
#[test] fn missed_promise_refunds_remaining_budget_and_records_failure_once(){
    let (mut g,id)=accepted(2);stock_player(&mut g,1);g.command(Action::DeliverContract{contract:id,quantity:1}).unwrap();
    let escrow=g.quests.find(id).unwrap().escrow;let treasury=g.economy.settlements[0].treasury;let due=g.quests.find(id).unwrap().deadline_minute.unwrap();
    g.tick=(due+1)*120;g.update_contracts().unwrap();assert_eq!(g.economy.settlements[0].treasury,treasury+escrow);
    assert_eq!(g.quests.life.standing[&0].expired,1);let hash=g.checksum();g.update_contracts().unwrap();assert_eq!(hash,g.checksum());g.validate().unwrap();
}
#[test] fn cancelling_after_deadline_cannot_dodge_failure_consequences(){
    let (mut g,id)=accepted(1);g.tick=(g.quests.find(id).unwrap().deadline_minute.unwrap()+1)*120;
    g.command(Action::Abandon{contract:id}).unwrap();assert_eq!(g.quests.find(id).unwrap().status,ContractStatus::Expired);assert_eq!(g.quests.life.standing[&0].expired,1);
}
#[test] fn extension_needs_evidence_and_is_granted_only_once(){
    let (mut g,id)=accepted(2);let hash=g.checksum();assert!(g.command(Action::ExtendContract{contract:id}).is_err());assert_eq!(g.checksum(),hash);
    stock_player(&mut g,1);g.command(Action::DeliverContract{contract:id,quantity:1}).unwrap();let due=g.quests.find(id).unwrap().deadline_minute.unwrap();let coins=g.coin_total();
    g.command(Action::ExtendContract{contract:id}).unwrap();assert_eq!(g.quests.find(id).unwrap().deadline_minute,Some(due+720));assert_eq!(g.coin_total(),coins);
    let hash=g.checksum();assert!(g.command(Action::ExtendContract{contract:id}).is_err());assert_eq!(g.checksum(),hash);
}
#[test] fn established_completion_unlocks_extension_on_the_next_order(){
    let (mut g,id)=accepted(1);stock_player(&mut g,1);g.command(Action::DeliverContract{contract:id,quantity:1}).unwrap();
    // A real second shortage is arranged with an existing ownership transfer.
    let item=g.catalog.item_id("plank").unwrap();let mut stock=g.economy.settlements[0].inventory.clone();stock.transfer(&mut g.economy.settlements[1].inventory,item,16).unwrap();g.economy.settlements[0].inventory=stock;
    g.tick+=120;g.update_contracts().unwrap();let second=crate::life_protocol::resolve(&g,"supply:0:plank").unwrap();
    g.command(Action::Accept{contract:second}).unwrap();g.command(Action::ExtendContract{contract:second}).unwrap();assert!(g.quests.find(second).unwrap().terms.extended);
}
#[test] fn deceased_contact_does_not_destroy_settlement_escrow(){
    let (mut g,id)=accepted(1);stock_player(&mut g,1);let contact=g.quests.find(id).unwrap().terms.contact.unwrap();g.society.person_mut(contact).unwrap().hp=0;
    let trust=g.society.person(contact).unwrap().player_trust;g.command(Action::DeliverContract{contract:id,quantity:1}).unwrap();
    assert_eq!(g.society.person(contact).unwrap().player_trust,trust);assert_eq!(g.quests.find(id).unwrap().status,ContractStatus::Completed);g.validate().unwrap();
}
#[test] fn migrated_contact_does_not_move_the_buyers_delivery_location(){
    let (mut g,id)=accepted(1);stock_player(&mut g,1);let contact=g.quests.find(id).unwrap().terms.contact.unwrap();g.society.person_mut(contact).unwrap().settlement=1;
    let desc=g.contract_contact_description(g.quests.find(id).unwrap(),false);assert!(desc.contains("settlement remains"));g.command(Action::DeliverContract{contract:id,quantity:1}).unwrap();assert_eq!(g.quests.find(id).unwrap().town,0);
}
#[test] fn remote_market_queries_do_not_create_player_knowledge(){
    let mut g=fuel();let item=g.catalog.item_id("firewood").unwrap();let hash=g.checksum();
    assert!(g.command(Action::ObserveMarket{town:4,item}).is_err());assert_eq!(g.checksum(),hash);
}
#[test] fn reports_keep_their_original_time_stock_and_source(){
    let mut g=fuel();let item=g.catalog.item_id("firewood").unwrap();let npc=g.society.people.iter().find(|p|p.settlement==0&&p.adult(g.minute()/1440)).unwrap().id;
    g.society.person_mut(npc).unwrap().position=g.player.position;
    g.command(Action::AskSupply{npc,item}).unwrap();let note=g.quests.life.notes[0].clone();g.command(Action::Buy{town:0,item,quantity:1}).unwrap();
    assert_eq!(g.quests.life.notes[0],note);assert_eq!(note.source,Some(npc));assert_ne!(g.economy.settlements[0].inventory.count(item),note.stock);
}
#[test] fn reviewing_an_agreement_does_not_farm_trust(){
    let (mut g,id)=accepted(1);let npc=g.quests.find(id).unwrap().terms.contact.unwrap();g.society.person_mut(npc).unwrap().position=g.player.position;
    let trust=g.society.person(npc).unwrap().player_trust;let coins=g.coin_total();
    for _ in 0..4{g.command(Action::Talk{npc,topic:crate::civic::Topic::Promises}).unwrap();}
    assert_eq!(g.society.person(npc).unwrap().player_trust,trust);assert_eq!(g.coin_total(),coins);
}
#[test] fn delivered_progress_survives_display_history_removal_and_snapshot(){
    let (mut g,id)=accepted(1);stock_player(&mut g,1);g.command(Action::DeliverContract{contract:id,quantity:1}).unwrap();g.quests.life.receipts.clear();
    let restored=storage::from_snapshot(&storage::snapshot_bytes(&g).unwrap()).unwrap();assert_eq!(restored.checksum(),g.checksum());
    assert_eq!(restored.quests.find(id).unwrap().terms.delivered,1);assert_eq!(restored.quests.life.standing[&0].completed,1);
}
#[test] fn replay_of_partial_delivery_and_extension_matches_state(){
    let (mut g,id)=accepted(3);stock_player(&mut g,3);let base=storage::snapshot_bytes(&g).unwrap();let seq=g.next_sequence;
    g.command(Action::DeliverContract{contract:id,quantity:1}).unwrap();g.command(Action::ExtendContract{contract:id}).unwrap();
    g.command(Action::DeliverContract{contract:id,quantity:2}).unwrap();let tape=storage::ReplayTape::capture(base,seq,&g).unwrap();
    assert_eq!(tape.play(storage::ReplayBudget::default()).unwrap().checksum(),g.checksum());
}
#[test] fn protocol_and_story_queries_are_read_only(){
    let g=fuel();let hash=g.checksum();
    for query in ["agreements","needs","local-stories","knowledge","promise-history","agreement supply:0:firewood","agreement-offer accept supply:0:firewood 2"] {
        let args:Vec<_>=query.split_whitespace().map(String::from).collect();let out=protocol::query(&g,&args).unwrap();assert!(!out.is_empty());assert_eq!(g.checksum(),hash);
    }
}
#[test] fn procurement_scenario_has_no_forced_construction_action(){
    let g=fuel();assert_eq!(g.season(),Season::Autumn);assert!(g.scenario.as_ref().unwrap().objective.is_none());assert!(g.scenario_action().is_err());
    assert!(g.player.inventory.count(g.catalog.item_id("firewood").unwrap())==0);
}
#[test] fn supply_and_material_use_same_contract_and_story_stages(){
    let g=fuel();let id=supply(&g);assert_eq!(g.local_story_kind(id),Some(NeedKind::Provision));
    let mut h=ScenarioDefinition::parse(include_str!("../../../assets/scenarios/repair-orders.tsv")).unwrap().instantiate(g.settings.clone(),g.catalog.clone()).unwrap();
    let hid=crate::life_protocol::resolve(&h,"supply:0:plank").unwrap();assert_eq!(h.local_story_kind(hid),Some(NeedKind::Material));
    h.command(Action::AcceptQuantity{contract:hid,quantity:1}).unwrap();assert_eq!(h.local_story(hid,true).unwrap().stage,storylets::StoryStage::Promised);
}
#[test] fn unknown_narrative_placeholders_and_duplicate_rules_are_rejected(){
    storylets::validate_builtin().unwrap();let source=include_str!("../../../assets/stories/local-life.tsv");
    assert!(storylets::validate_templates(&source.replace("{buyer}","{execute}" )).is_err());
    let c=crate::content::Catalog::builtin().unwrap();let rules=include_str!("../../../assets/needs/local-needs.tsv");assert!(DemandRule::parse(&format!("{rules}{rules}"),&c).is_err());
}
#[test] fn insufficient_issuer_funding_cannot_accept_or_partially_debit(){
    let mut g=fuel();let id=supply(&g);g.economy.settlements[0].treasury=0;let hash=g.checksum();assert!(g.command(Action::Accept{contract:id}).is_err());assert_eq!(g.checksum(),hash);
}
#[test] fn exhausted_receipt_identity_rejects_before_settlement(){
    let (mut g,id)=accepted(1);stock_player(&mut g,1);g.quests.life.next_receipt=u64::MAX;let hash=g.checksum();assert!(g.command(Action::DeliverContract{contract:id,quantity:1}).is_err());assert_eq!(g.checksum(),hash);
}
#[test] fn positive_reliability_is_capped_per_game_day(){
    let mut s=LocalStanding::default();for _ in 0..20{s.observe(PromiseEvent::Completed,1,480);}
    assert_eq!(s.reliability,16);assert_eq!(s.completed,20);s.observe(PromiseEvent::Completed,1,1920);assert_eq!(s.reliability,24);
}
#[test] fn new_action_tags_round_trip_without_reusing_legacy_tags(){
    use crate::codec::Reader;
    for (tag,a) in [(59,Action::DeliverContract{contract:1,quantity:2}),(60,Action::AcceptQuantity{contract:1,quantity:2}),
        (61,Action::ExtendContract{contract:1}),(62,Action::AskSupply{npc:1,item:2}),(63,Action::ObserveMarket{town:0,item:2})] {
        let mut out=Vec::new();a.encode(&mut out);assert_eq!(out[0],tag);let mut r=Reader::new(&out).unwrap();assert_eq!(Action::decode(&mut r).unwrap(),a);r.finish().unwrap();
    }
}

#[test] fn inbound_owned_cargo_reduces_uncovered_need_but_is_not_delivered_stock(){
    let mut g=fuel();let id=supply(&g);let demand=g.quests.find(id).unwrap().terms.demand.unwrap();let item=g.catalog.item_id("firewood").unwrap();
    // A dispatched unit-test shipment: debit existing source, retain its actual cargo separately.
    g.economy.settlements[1].inventory.remove(item,2).unwrap();
    let cid=999_999;
    g.economy.caravans.push(crate::economy::Caravan{id:cid,road:0,from:1,to:0,item,quantity:2,escrow:0,remaining_minutes:30,waiting:false});
    g.tick+=120;g.update_contracts().unwrap();let d=&g.quests.life.demands[&demand];
    assert_eq!(d.stock,4);assert_eq!(d.inbound,2);assert_eq!(d.uncovered,d.desired-6);
    assert_eq!(g.quests.find(id).unwrap().terms.delivered,0);
    g.economy.caravans.last_mut().unwrap().waiting=true;g.tick+=120;g.update_contracts().unwrap();assert_eq!(g.quests.life.demands[&demand].inbound,0);
}
#[test] fn contract_settlement_rejects_future_or_forged_lifecycle_fields(){
    let (mut g,id)=accepted(2);let future=g.minute()+1;g.quests.find_mut(id).unwrap().terms.accepted_at=Some(future);assert!(g.validate().is_err());
    g.quests.find_mut(id).unwrap().terms.accepted_at=None;assert!(g.validate().is_err());
}
#[test] fn settlement_at_deadline_is_allowed_but_after_it_is_rejected(){
    let (mut g,id)=accepted(1);stock_player(&mut g,1);let due=g.quests.find(id).unwrap().deadline_minute.unwrap();g.tick=due*120;
    let mut late=g.clone();g.command(Action::DeliverContract{contract:id,quantity:1}).unwrap();
    late.tick+=120;let hash=late.checksum();assert!(late.command(Action::DeliverContract{contract:id,quantity:1}).is_err());assert_eq!(hash,late.checksum());
}
#[test] fn expired_notice_cannot_be_signed_without_a_refresh_tick(){
    let mut g=fuel();let id=supply(&g);g.tick=(g.quests.find(id).unwrap().deadline_minute.unwrap()+1)*120;
    let hash=g.checksum();assert!(g.command(Action::Accept{contract:id}).is_err());assert_eq!(hash,g.checksum());
}
#[test] fn a_failed_deferred_result_does_not_partially_settle(){
    let mut g=fuel();let id=1003;g.quests.find_mut(id).unwrap().status=ContractStatus::Available;g.economy.roads[0].condition=0;
    g.command(Action::Accept{contract:id}).unwrap();let hash=g.checksum();assert!(g.command(Action::Claim{contract:id}).is_err());assert_eq!(hash,g.checksum());
}
