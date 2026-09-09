//! Thin navigation and presentation over the runtime's shared target/activity/guide queries.
use crate::{Frame,MenuEntry,Panel,UiState,WIDTH,HEIGHT,INK,PAPER,ACCENT,point};
use world_runtime::{Action,Game,activity::ActorRef,session::WaitFor,targets::{TargetRef,TargetUse}};

#[derive(Debug,Clone)]
pub enum UiEffect { None, Action(Action), Wait(WaitFor) }
#[derive(Debug,Clone)]
enum Route { None, Open(Panel), Select(TargetRef), Pin(TargetRef), Wait(WaitFor), CancelWait, MenuPause, GuideToggle, ClearPin }
struct Choice { entry:MenuEntry, route:Route }
fn text(zh:bool,en:&str,cn:&str)->String {if zh{cn.into()}else{en.into()}}
fn row(label:impl Into<String>,detail:impl Into<String>,action:Option<Action>,route:Route)->Choice {
    Choice{entry:MenuEntry{label:label.into(),detail:detail.into(),action},route}
}
fn choices(game:&Game,ui:&UiState)->Vec<Choice> {
    let zh=ui.chinese;let mut rows=Vec::new();
    match ui.panel {
        Panel::Context=>{
            let Some(target)=ui.focus else{return vec![row(text(zh,"No selected object","尚未选中对象"),text(zh,"Q cycles nearby objects; click to select.","Q 切换附近对象，鼠标单击选择。"),None,Route::None)];};
            let Some(t)=game.target_details(target)else{return vec![row(text(zh,"Selected object is gone","选中对象已不存在"),text(zh,"No other object was substituted. Close this panel and select again.","不会自动替换成另一个对象。关闭面板后重新选择。"),None,Route::None)];};
            rows.push(row(t.title.clone(),t.summary.clone(),None,Route::None));
            rows.push(row(text(zh,"Pin this location / person","标记这个位置或人物"),text(zh,"Bearing only. It does not teleport or calculate a safe route.","只提供方向，不传送，也不计算安全路径。"),None,Route::Pin(target)));
            rows.push(row(text(zh,"Walk to interaction range","走近交互位置"),text(zh,"Uses a bounded collision-checked route. At arrival nothing is purchased automatically.","沿有界路径行走并检查碰撞，到达后不会自动购买。"),Some(Action::Approach{target,arrival:world_runtime::autonomy::Arrival::Inspect}),Route::None));
            if let TargetRef::Tile(at)=target {
                rows.push(row(text(zh,"Walk and gather one","走近并采集一次"),text(zh,"Rechecks tools, quantities and capacity on arrival.","到达后重新检查工具、资源与携重。"),Some(Action::Approach{target:TargetRef::Tile(at),arrival:world_runtime::autonomy::Arrival::Gather{item:None,quantity:1}}),Route::None));
            }
            let in_reach=t.in_reach();
            for use_ in t.uses {
                let (label,action,route)=match use_ {
                    TargetUse::Workshop(_)=>(text(zh,"Rent / manage workshop","租用或管理作坊"),None,Route::Open(Panel::Atelier)),
                    TargetUse::Production(id)=>{
                        if game.ateliers.orders.get(&id).is_some_and(|j|j.stage.terminal()&&!j.recovered){
                            (text(zh,"Recover remaining property","取回剩余财物"),Some(Action::ClaimProduction{id}),Route::None)
                        }else{(text(zh,"Inspect physical production","查看真实生产"),None,Route::Open(Panel::Atelier))}
                    },
                    TargetUse::Talk(_)=>(text(zh,"Speak / offer a gift","交谈或赠礼"),None,Route::Open(Panel::Dialogue)),
                    TargetUse::Trade(_)=>(text(zh,"View live buy / sell offers","查看实时买卖报价"),None,Route::Open(Panel::Market)),
                    TargetUse::Craft=>(text(zh,"Use the crafting menu","查看工作站配方"),None,Route::Open(Panel::Crafting)),
                    TargetUse::Gather=>(text(zh,"Gather at this location","采集此处资源"),None,Route::Open(Panel::Gather)),
                    TargetUse::Garden=>(text(zh,"Sow a crop here","在此播种"),None,Route::Open(Panel::Gardening)),
                    TargetUse::UseItem=>(text(zh,"Use an item here","在此使用物品"),None,Route::Open(Panel::Use)),
                    TargetUse::Work=>(text(zh,"Inspect work and live costs","查看工程与实时成本"),None,Route::Open(Panel::Work)),
                    TargetUse::Store(_)=>(text(zh,"Open storage","打开容器"),None,Route::Open(Panel::Storage)),
                    TargetUse::Loot(id)=>(text(zh,"Collect this bag","拾取此背包"),Some(Action::Loot{id}),Route::None),
                    TargetUse::Gate(id)=>(text(zh,"Toggle this gate","开关此闸门"),Some(Action::ToggleGate{id}),Route::None),
                    TargetUse::Irrigation(id)=>(text(zh,"Toggle this channel","启停此水渠"),Some(Action::ToggleIrrigation{id}),Route::None),
                    TargetUse::Survey=>(text(zh,"Survey this location","勘查此处"),Some(Action::Survey{at:t.at}),Route::None),
                };
                let detail=format!("{} {},{} | {} {} m | {}",text(zh,"At","位置"),t.at.x,t.at.y,text(zh,"Group reach","交互范围"),t.interaction_radius,
                    text(zh,"Every command checks current conditions; opening a menu is not permission.","每次执行仍校验当前条件，打开菜单不代表获得操作权限。"));
                // Read-only menus remain available from far away; direct mutations do not.
                if action.is_some()&&!in_reach{rows.push(row(format!("{} {label}",text(zh,"OUT OF REACH","距离过远")),detail,None,Route::None));}
                else{rows.push(row(label,detail,action,route));}
            }
        }
        Panel::Guide=>{
            rows.push(row(text(zh,"Open agreements and local life (F3)","订单与地方生活（F3）"),text(zh,"Partial delivery, recorded payments and people who remember agreements.","分批交付、真实结算和人物合作记录。"),None,Route::Open(Panel::Orders)));
            let g=game.field_guide(zh);
            rows.push(row(g.title,g.advice,None,Route::None));
            if let Some(target)=g.anchor {
                rows.push(row(text(zh,"Select suggested target","选中建议目标"),game.target_details(target).map_or_else(||target.key(),|d|d.title),None,Route::Select(target)));
                rows.push(row(text(zh,"Pin suggested target","标记建议目标方向"),text(zh,"Directional aid, not automatic walking.","方向提示，不是自动寻路行走。"),None,Route::Pin(target)));
            }
            if let Some(action)=g.suggested_action {
                let mut choice=row(text(zh,"Inspect / perform suggested action","查看或执行建议操作"),text(zh,"Live rules are checked again when you submit.","提交时会再次检查实时条件。"),Some(action),Route::None);
                if let Some(p)=game.interaction_preview(action){choice.entry.detail=p.detail(game,zh);if !p.allowed(){choice.entry.action=None;}}
                rows.push(choice);
            }
            rows.push(row(text(zh,"Open time controls","打开时间控制"),text(zh,"Wait with a bound and interruption conditions.","选择有预算和中断条件的等待。"),None,Route::Open(Panel::Time)));
            rows.push(row(text(zh,"Review objectives and settled results","查看目标与真实结算结果"),text(zh,"This log never issues a second reward.","此日志不会额外发放一次奖励。"),None,Route::Open(Panel::Journal)));
            for s in g.observations{rows.push(row(text(zh,"Observed condition","当前观察"),s,None,Route::None));}
            for c in g.contacts{rows.push(row(format!("{} | {}",c.name,c.occupation),format!("{} {},{}",text(zh,"Current position","当前位置"),c.at.x,c.at.y),None,Route::Select(TargetRef::Person(c.person))));}
            rows.push(row(text(zh,"Toggle compact guide hints","开关简短引导提示"),text(zh,"Hints are optional; hiding them does not change world objectives.","提示可关闭，不影响世界目标。"),None,Route::GuideToggle));
        }
        Panel::Time=>{
            if game.autonomy.approach.is_some() {
                rows.push(row(text(zh,"Wait until arrival (10 min limit)","等待到达，最多十分钟"),text(zh,"The same world runs step by step; danger stops waiting.","同一世界逐步运行，危险会中断等待。"),None,Route::Wait(WaitFor::Approach{max_minutes:10})));
            }
            let production=ui.workshop.and_then(|b|game.ateliers.orders.values().rev().find(|j|j.building==b&&!j.stage.terminal()))
                .or_else(||game.ateliers.active_for(ActorRef::Player));
            if let Some(j)=production {
                rows.push(row(text(zh,"Wait for delivered production (120 min limit)","等待生产实际交付，最多两小时"),text(zh,"Needs and schedules still apply. Waiting adds no free labour.","仍遵守需求和作息，等待不会增加免费工时。"),None,Route::Wait(WaitFor::Production{id:j.id,max_minutes:120})));
            }
            let state=ui.clock.pause_reason(true).map_or_else(||text(zh,"World running","世界运行中"),|p|p.label(zh).into());
            rows.push(row(text(zh,"Time and waiting","时间与等待"),format!("{state}. {}",text(zh,"Waiting advances the normal world and pauses at its outcome. It does not put your character to sleep.","等待推进正常世界，并在停止条件触发后暂停。等待不等于让角色睡觉。")),None,Route::None));
            rows.push(row(format!("{} {}",text(zh,"Pause in menus:","菜单自动暂停："),if ui.clock.pause_in_menus{"ON"}else{"OFF"}),text(zh,"A host preference, not world state. Closing a menu does not clear a manual or safety pause.","这是宿主偏好，不是世界状态。关闭菜单不会清除手动或安全暂停。"),None,Route::MenuPause));
            if let Some(w)=&ui.clock.wait{rows.push(row(text(zh,"Cancel current wait","取消当前等待"),format!("{:?} | deadline tick {}",w.for_,w.deadline_tick),None,Route::CancelWait));}
            for minutes in [5,30,120]{rows.push(row(format!("{} {minutes} {}",text(zh,"Wait","等待"),text(zh,"game minutes","游戏分钟")),text(zh,"Damage, hunger, threats, fire and dangerous weather interrupt. Esc cancels.","受伤、饥饿、威胁、火灾和危险天气会中断。Esc 取消。"),None,Route::Wait(WaitFor::Minutes(minutes))));}
            for j in game.work.orders.values().rev().filter(|j|!j.status.terminal()).take(4){rows.push(row(format!("{} #{}",text(zh,"Wait for work","等待工程完成"),j.id),text(zh,"At most 120 game minutes. A blocked or paused order stops the wait with its reason.","最多 120 游戏分钟。工程阻塞或暂停时会停止等待并说明原因。"),None,Route::Wait(WaitFor::Work{id:j.id,max_minutes:120})));}
            for o in game.objectives.entries.iter().filter(|o|o.completed_tick.is_none()).take(8){rows.push(row(format!("{} {}",text(zh,"Wait for goal:","等待目标："),o.title),text(zh,"At most 120 game minutes. Cargo may never arrive if supply or demand conditions are not met.","最多 120 游戏分钟。供需条件不成立时，货物可能不会到达。"),None,Route::Wait(WaitFor::Objective{key:o.key.clone(),max_minutes:120})));}
            if let Some((tick,stop))=&ui.clock.last_wait{rows.push(row(text(zh,"Last wait outcome","上次等待结果"),format!("{} | tick {tick}",stop.describe(zh)),None,Route::None));}
        }
        _=>{}
    }
    if ui.panel==Panel::Guide&&ui.waypoint.is_some(){rows.push(row(text(zh,"Clear pinned target","清除标记目标"),"",None,Route::ClearPin));}
    rows
}
pub(crate) fn entries(game:&Game,ui:&UiState)->Vec<MenuEntry>{choices(game,ui).into_iter().map(|c|c.entry).collect()}
pub fn select_target(game:&Game,ui:&mut UiState,target:TargetRef){
    ui.workshop=None;ui.workshop_page=0;
    ui.focus=Some(target);ui.work_focus=None;ui.market=None;ui.speaker=None;ui.chest=None;
    if let Some(t)=game.target_details(target){ui.inspect=Some(t.at);ui.message=format!("{} | {}",t.title,t.summary);
        for use_ in t.uses{match use_{TargetUse::Talk(id)=>ui.speaker=Some(id),TargetUse::Store(id)=>ui.chest=Some(id),TargetUse::Trade(index)=>ui.market=game.economy.settlements.get(index as usize).map(|s|s.id),_=>{}}}
        if let TargetRef::Work(id)=target{ui.work_focus=Some(id);}
        if let TargetRef::Building(id)=target{ui.workshop=Some(id);}
        if let TargetRef::Production(id)=target{ui.workshop=game.ateliers.orders.get(&id).map(|j|j.building);}
    }else{ui.message=text(ui.chinese,"Selected target no longer exists; it was not replaced.","选中目标已不存在，没有替换为其他对象。");}
}
pub fn cycle_target(game:&Game,ui:&mut UiState){
    let targets=game.nearby_targets(12);
    let next=targets.iter().position(|t|Some(t.target)==ui.focus).map_or(0,|i|(i+1)%targets.len().max(1));
    let target=targets.get(next).map_or(TargetRef::Tile(game.player.position.tile()),|t|t.target);select_target(game,ui,target);
}
pub fn open_context(game:&Game,ui:&mut UiState){
    if ui.focus.is_none(){cycle_target(game,ui);}
    if let Some(target)=ui.focus{select_target(game,ui,target);}ui.panel=Panel::Context;ui.selection=0;
}
pub fn activate(game:&Game,ui:&mut UiState)->UiEffect {
    if ui.panel==Panel::Orders{return crate::local_life_ui::activate(game,ui);}
    if !matches!(ui.panel,Panel::Context|Panel::Guide|Panel::Time){
        return crate::menu_entries(game,ui).get(ui.selection).map_or(UiEffect::None,|e|{
            if let Some(a)=e.action{UiEffect::Action(a)}else{ui.message=e.detail.clone();UiEffect::None}
        });
    }
    let Some(c)=choices(game,ui).into_iter().nth(ui.selection)else{return UiEffect::None;};
    if let Some(a)=c.entry.action{return UiEffect::Action(a);}
    match c.route{
        Route::None=>ui.message=c.entry.detail,
        Route::Open(p)=>{ui.panel=p;ui.selection=0;},
        Route::Select(t)=>{select_target(game,ui,t);ui.panel=Panel::Context;ui.selection=0;},
        Route::Pin(t)=>{ui.waypoint=Some(t);ui.panel=Panel::None;ui.selection=0;ui.message=text(ui.chinese,"Pinned bearing; use the map to plan a route.","已标记方向，可打开地图规划路线。");},
        Route::Wait(w)=>return UiEffect::Wait(w),
        Route::CancelWait=>{ui.clock.cancel_wait();ui.clock.manual_pause=true;ui.message=text(ui.chinese,"Waiting cancelled.","等待已取消。");},
        Route::MenuPause=>ui.clock.pause_in_menus=!ui.clock.pause_in_menus,
        Route::GuideToggle=>ui.guide_visible=!ui.guide_visible,
        Route::ClearPin=>ui.waypoint=None,
    }
    ui.sync_time();UiEffect::None
}
/// UI overlays consume pointer input. World actions cannot pass through visible panels or hints.
pub fn captures_pointer(ui:&UiState,x:i32,y:i32)->bool {
    if ui.panel!=Panel::None{return true;}
    if !(64..HEIGHT as i32-66).contains(&y)||!(0..WIDTH as i32).contains(&x){return true;}
    if ui.guide_visible&&(8..358).contains(&x)&&(72..158).contains(&y){return true;}
    if ui.focus.is_some()&&(584..952).contains(&x)&&(70..140).contains(&y){return true;}
    ui.clock.wait.is_some()&&(280..680).contains(&x)&&(178..223).contains(&y)
}
fn target_point(game:&Game,target:TargetRef,at:world_runtime::Pos)->(i32,i32) {
    if let TargetRef::Person(id)=target {
        if let Some(p)=game.society.person(id){return crate::world_to_screen(game,p.position);}
    }
    point(game,at)
}
/// Sprite-aware hit testing; people are selected by their visible body, not only their feet.
pub fn pick(game:&Game,x:i32,y:i32)->TargetRef {
    let targets=game.nearby_targets(32);
    let mut hits=Vec::new();
    for t in targets{
        let (px,py)=target_point(game,t.target,t.at);
        let hit=match t.target{
            TargetRef::Person(_)=>x>=px-16&&x<=px+16&&y>=py-49&&y<=py+5,
            TargetRef::Building(id)=>game.economy.buildings.iter().find(|b|b.id==id).is_some_and(|b|{
                let (ox,oy)=point(game,b.origin);x>=ox-22&&x<=ox+i32::from(b.width)*32&&y>=oy-49&&y<=oy+i32::from(b.height)*32
            }),_=>x>=px-18&&x<=px+18&&y>=py-32&&y<=py+16,
        };
        if hit{let priority=match t.target{TargetRef::Person(_)=>0,TargetRef::Work(_)|TargetRef::Loot(_)|TargetRef::Irrigation(_)=>1,TargetRef::Building(_)=>3,_=>2};hits.push((priority,-py,(x-px).abs()+(y-py).abs(),t.target));}
    }
    hits.sort();hits.first().map_or_else(||TargetRef::Tile(crate::screen_to_world(game,x as f32,y as f32)),|h|h.3)
}
pub(crate) fn overlay(game:&Game,ui:&UiState,f:&mut Frame){
    if let Some(target)=ui.focus{
        if let Some(t)=game.target_details(target){
            let (x,y)=target_point(game,t.target,t.at);let h=if matches!(target,TargetRef::Person(_)){52}else{37};
            let color=if t.in_reach(){ACCENT}else{0xd8b477};f.outline(x-18,y-h,36,h+6,color);
            if ui.panel==Panel::None {
                let label=crate::text::fit(&format!("{} | {}",t.title,if t.in_reach(){if ui.chinese{"E 查看操作"}else{"E ACTIONS"}}else{if ui.chinese{"需要靠近"}else{"APPROACH"}}),360);
                f.rect(584,70,368,27,INK);f.text(591,76,&label,color,1);
                if let TargetRef::Person(id)=target{if let Some(a)=game.actor_activity(ActorRef::Person(id)){f.rect(584,99,368,41,INK);f.wrapped(591,104,&format!("{} | {}",a.kind.label(ui.chinese),a.reason),59,2,PAPER);}}
            }
        }else if ui.panel==Panel::None{f.rect(584,70,368,24,INK);f.text(591,75,if ui.chinese{"选中对象已不存在；Q 重新选择"}else{"TARGET GONE | Q TO SELECT AGAIN"},0xd9ac84,1);}
    }
    if ui.panel!=Panel::None{return;}
    let cue=ui.guide_visible.then(||game.field_guide(ui.chinese));
    if let Some(c)=&cue{
        f.rect(8,72,350,86,INK);f.text(16,79,&crate::text::fit(&format!("F1 | {}",c.title),333),ACCENT,1);f.wrapped(16,101,&c.advice,54,3,PAPER);
    }
    let waypoint=ui.waypoint.or_else(||cue.as_ref().and_then(|g|g.anchor));
    if let Some(t)=waypoint.and_then(|t|game.target_details(t)){
        let (wx,wy)=point(game,t.at);let cx=WIDTH as i32/2;let cy=HEIGHT as i32/2;
        let dx=wx-cx;let dy=wy-cy;let maxdx=WIDTH as i32/2-42;let maxdy=HEIGHT as i32/2-110;
        let factor=1000.max(dx.abs()*1000/maxdx).max(dy.abs()*1000/maxdy);
        let x=cx+dx*1000/factor;let y=cy+dy*1000/factor;
        f.outline(x-7,y-7,14,14,0xe0c27c);f.line(x,y,x-dx.signum()*10,y-dy.signum()*10,0xe0c27c);
        let distance=game.player.position.tile().manhattan(t.at);
        f.text((x-26).clamp(8,WIDTH as i32-115),(y+13).clamp(160,HEIGHT as i32-65),&format!("~{distance}m"),0xe7d39b,1);
    }
    if let Some(w)=&ui.clock.wait{
        f.rect(280,178,400,45,INK);f.text(292,185,if ui.chinese{"有限等待中；Esc 取消"}else{"BOUNDED WAIT | ESC CANCELS"},ACCENT,1);
        f.text(292,202,&format!("{} / {} ticks",game.tick.saturating_sub(w.start_tick),w.deadline_tick-w.start_tick),PAPER,1);
    }
    if let Some(a)=game.actor_activity(ActorRef::Player){f.rect(8,HEIGHT as i32-66,270,19,INK);f.text(16,HEIGHT as i32-61,&format!("{} | Y {}",a.kind.label(ui.chinese),if ui.chinese{"时间控制"}else{"TIME CONTROLS"}),ACCENT,1);}
}
pub(crate) fn map_pin(game:&Game,ui:&UiState,f:&mut Frame){
    let target=ui.waypoint.or_else(||ui.guide_visible.then(||game.field_guide(ui.chinese).anchor).flatten());
    if let Some(t)=target.and_then(|t|game.target_details(t)){
        let x=285+t.at.x*384/game.atlas.size_m;let y=92+t.at.y*384/game.atlas.size_m;
        f.outline(x-5,y-5,11,11,0xe8c979);f.text(688,113,if ui.chinese{"标记目标"}else{"PINNED TARGET"},ACCENT,1);f.wrapped(688,137,&t.title,30,4,PAPER);
    }
}
