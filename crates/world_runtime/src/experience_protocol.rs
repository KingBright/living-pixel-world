//! Small structured queries for semantic targets, activity and optional field guidance.
use crate::{activity::ActorRef, protocol::{quote,Request}, session::WaitFor, targets::{TargetDetails,TargetRef}, Error, Game, Result};
pub fn structured(name:&str)->bool {matches!(name,"targets"|"target"|"activity"|"guide")}
fn target_json(t:&TargetDetails)->String {
    format!("{{\"key\":{},\"title\":{},\"x\":{},\"y\":{},\"distance2\":{},\"radius\":{},\"in_reach\":{},\"summary\":{},\"groups\":[{}]}}",quote(&t.target.key()),quote(&t.title),t.at.x,t.at.y,t.distance2,t.interaction_radius,t.in_reach(),quote(&t.summary),t.uses.iter().map(|u|quote(&format!("{u:?}"))).collect::<Vec<_>>().join(","))
}
pub fn query(game:&Game,args:&[String])->Result<String> {
    let words:Vec<_>=args.iter().map(String::as_str).collect();
    match words.as_slice(){
        ["targets"]|["targets",_]=>{
            let radius=words.get(1).map(|s|s.parse::<u32>()).transpose().map_err(|_|Error::invalid("invalid target radius"))?.unwrap_or(12);
            let targets=game.nearby_targets(radius);Ok(format!("{{\"tick\":{},\"limit\":64,\"radius\":{},\"targets\":[{}]}}",game.tick,radius.min(64),targets.iter().map(target_json).collect::<Vec<_>>().join(",")))
        },
        ["target",key]=>{
            let target=TargetRef::parse(key).ok_or_else(||Error::invalid("target expects a stable key, such as person:1000000 or tile:20:30"))?;
            let info=game.target_details(target).ok_or_else(||Error::invalid("target no longer exists"))?;Ok(target_json(&info))
        },
        ["activity"]|["activity",_]=>{
            let actor=match words.get(1).copied(){None|Some("player")=>ActorRef::Player,Some(id)=>ActorRef::Person(id.parse().map_err(|_|Error::invalid("activity expects player or NPC id"))?)};
            let a=game.actor_activity(actor).ok_or_else(||Error::invalid("unknown actor"))?;
            Ok(format!("{{\"tick\":{},\"actor\":{},\"activity\":{},\"activity_zh\":{},\"wants_motion\":{},\"x_units\":{},\"y_units\":{},\"work\":{},\"reason\":{}}}",game.tick,quote(&format!("{actor:?}")),quote(a.kind.key()),quote(a.kind.label(true)),a.wants_motion,a.position.x,a.position.y,a.work.map_or("null".into(),|id|id.to_string()),quote(&a.reason)))
        },
        ["guide"]=>{
            let g=game.field_guide(false);let z=game.field_guide(true);
            Ok(format!("{{\"tick\":{},\"stage\":{},\"title\":{},\"title_zh\":{},\"advice\":{},\"advice_zh\":{},\"anchor\":{},\"observations\":[{}],\"contacts\":[{}],\"read_only\":true}}",game.tick,quote(g.stage.key()),quote(&g.title),quote(&z.title),quote(&g.advice),quote(&z.advice),g.anchor.map_or("null".into(),|t|quote(&t.key())),g.observations.iter().map(|s|quote(s)).collect::<Vec<_>>().join(","),g.contacts.iter().map(|c|format!("{{\"id\":{},\"name\":{},\"role\":{},\"x\":{},\"y\":{}}}",c.person,quote(&c.name),quote(&c.occupation),c.at.x,c.at.y)).collect::<Vec<_>>().join(",")))
        },_=>Err(Error::invalid("invalid experience query arguments")),
    }
}
pub fn parse(game:&Game,words:&[&str])->Result<Option<Request>> {
    if words.first().is_some_and(|s|structured(s)){return Ok(Some(Request::Query(words.iter().map(|s|(*s).into()).collect())));}
    let number=|s:&str|s.parse::<u32>().map_err(|_|Error::invalid("invalid wait minute budget"));
    let wait=match words{
        ["wait-safe",n]=>WaitFor::Minutes(number(n)?),
        ["wait-goal-safe",key,n]=>WaitFor::Objective{key:(*key).into(),max_minutes:number(n)?},
        ["wait-work-safe",key,n]=>{
            let id=if *key=="latest"{*game.work.orders.keys().next_back().ok_or_else(||Error::invalid("no work order"))?}else{key.parse().map_err(|_|Error::invalid("invalid work id"))?};
            WaitFor::Work{id,max_minutes:number(n)?}
        },_=>return Ok(None),
    };
    // Validate arguments without advancing, stopping, or registering anything in the world.
    crate::session::BoundedWait::begin(game,wait.clone())?;
    Ok(Some(Request::SafeWait(wait)))
}
