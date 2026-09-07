//! Shared interaction/goal JSON. Parsing invokes the existing action parser, never a shell.
use crate::{Action, Game, Error, Result, protocol::{self, Request, quote}, objectives::{Condition,Evidence}};
pub fn structured(name:&str)->bool {matches!(name,"offer"|"goals")}
pub fn offer_action(game:&Game,args:&[String])->Result<Action> {
    if args.len()<2||!matches!(args[1].as_str(),"buy"|"sell"|"gather"|"work"|"build"|"repair") {
        return Err(Error::invalid("offer requires buy, sell, gather, work, build or repair followed by normal arguments"));
    }
    // Only these action families can recurse once into parse; nested offer/query is disallowed.
    let line=args[1..].iter().map(|s|quote(s)).collect::<Vec<_>>().join(" ");
    let Some(Request::Action(action))=protocol::parse(game,&line)? else {return Err(Error::invalid("offer expects an executable action"));};
    if game.interaction_preview(action).is_none() {return Err(Error::invalid("this action has no shared offer yet"));}
    Ok(action)
}
fn inventory(game:&Game,bag:&crate::types::Inventory)->String {
    format!("[{}]",bag.stacks.iter().map(|(&id,&quantity)|format!("{{\"item\":{},\"key\":{},\"quantity\":{}}}",id,quote(&game.catalog.items[id as usize].key),quantity)).collect::<Vec<_>>().join(","))
}
pub fn preview_json(game:&Game,action:Action)->Result<String> {
    let p=game.interaction_preview(action).ok_or_else(||Error::invalid("no shared offer for this action"))?;
    let issues=p.issues.iter().map(|i|format!("{{\"code\":{},\"message\":{},\"message_zh\":{},\"item\":{},\"missing\":{}}}",
        quote(i.code.key()),quote(&i.message),quote(&i.describe(true)),i.item.map_or("null".into(),|id|id.to_string()),i.missing)).collect::<Vec<_>>().join(",");
    Ok(format!("{{\"observed_tick\":{},\"observed_sequence\":{},\"allowed\":{},\"title\":{},\"action\":{},\"at\":{{\"x\":{},\"y\":{}}},\"consumes\":{},\"receives\":{},\"coins_paid\":{},\"coins_received\":{},\"labor_ticks\":{},\"issues\":[{}],\"detail\":{},\"detail_zh\":{}}}",
        p.observed_tick,p.observed_sequence,p.allowed(),quote(&p.title),quote(&format!("{action:?}")),p.at.x,p.at.y,inventory(game,&p.consumes),inventory(game,&p.receives),p.coins_paid,p.coins_received,p.labor_ticks,issues,quote(&p.detail(game,false)),quote(&p.detail(game,true))))
}
pub fn query_json(game:&Game,args:&[String])->Result<String> {
    match args.first().map(String::as_str) {
        Some("offer")=>preview_json(game,offer_action(game,args)?),
        Some("goals") if args.len()==1=>{
            let goals=game.objectives.entries.iter().map(|o| {
                let evidence=match o.evidence {
                    None=>"null".into(),Some(Evidence::Work{job,result})=>format!("{{\"kind\":\"work\",\"job\":{job},\"result\":{result}}}"),
                    Some(Evidence::Delivery{sequence,caravan})=>format!("{{\"kind\":\"delivery\",\"sequence\":{sequence},\"caravan\":{caravan}}}"),
                    Some(Evidence::Irrigation{channel,total_l})=>format!("{{\"kind\":\"irrigation\",\"channel\":{channel},\"total_l\":{total_l}}}"),
                    Some(Evidence::Contract{id})=>format!("{{\"kind\":\"contract\",\"id\":{id}}}"),
                };
                format!("{{\"key\":{},\"title\":{},\"kind\":{},\"progress\":{},\"target\":{},\"created_tick\":{},\"completed_tick\":{},\"hint\":{},\"hint_zh\":{},\"evidence\":{}}}",
                    quote(&o.key),quote(&o.title),quote(o.condition.kind()),o.progress,o.condition.target(),o.created_tick,o.completed_tick.map_or("null".into(),|n|n.to_string()),quote(&goal_hint(game,o,false)),quote(&goal_hint(game,o,true)),evidence)
            }).collect::<Vec<_>>().join(",");
            Ok(format!("{{\"tick\":{},\"all_complete\":{},\"delivery_cursor\":{},\"goals\":[{}]}}",game.tick,game.objectives.all_complete(),game.objectives.delivery_cursor,goals))
        },_=>Err(Error::invalid("unknown interaction query")),
    }
}
/// Explanation describes observations, not a claim that one factor is the sole causal bottleneck.
pub fn goal_hint(game:&Game,o:&crate::objectives::Objective,chinese:bool)->String {
    let tr=|en:&str,zh:&str|if chinese{zh.to_owned()}else{en.to_owned()};
    if o.completed_tick.is_some() {return tr("Observed and saved. Later history eviction will not undo completion.","已记录实际结果；历史收据淘汰不会撤销完成状态。");}
    match o.condition {
        Condition::Work{spec}=>{
            if let Some(j)=game.work.orders.values().rev().find(|j|j.spec==spec&&!j.status.terminal()) {
                let block=game.work_block(j.id).map_or("Ready".into(),|i|format!("{:?}: {}",i.code,i.message));
                format!("{} {}/{} | {:?} | {}",tr("Work","工程"),j.progress_ticks,j.labor_ticks,j.status,block)
            }else{let p=game.interaction_preview(Action::StartWork{spec}).expect("work offers exist");p.detail(game,chinese)}
        }
        Condition::Delivery{road,to,item,..}=>{
            let blocked=game.economy.roads.iter().find(|r|r.id==road).is_none_or(|r|r.condition==0);
            let incoming:u64=game.economy.caravans.iter().filter(|c|game.economy.roads.get(c.road).is_some_and(|r|r.id==road)&&c.to==to&&c.item==item).map(|c|u64::from(c.quantity)).sum();
            format!("{} {} | {} {} | {}",tr("Road closed:","道路封闭："),blocked,tr("Matching goods in transit:","对应在途货物："),incoming,
                tr("Only settled deliveries count; repaired roads and dispatched caravans do not. Supply, demand, funds and travel time still matter.","只统计实际到货，不把修路或发车当作到货。库存、需求、采购资金和运输时间仍会影响结果。"))
        }
        Condition::Irrigation{at,..}=>{
            let Some(i)=game.atlas.index(at) else{return tr("Target is outside the world.","目标位于世界之外。");};
            let Some(c)=game.waterworks.at_cell(&game.atlas,at) else{return tr("Build the irrigation channel first. Rain does not count as channel work.","先建成灌溉设施。自然降雨不计入设施的工作量。");};
            let cell=&game.atlas.cells[i];
            format!("{} {} | {} {} L | {} {} L | {}",tr("Enabled:","已启用："),c.enabled,tr("Surface source:","地表水源："),cell.surface_l,tr("Last transfer:","上次转移："),c.last_transfer_l,
                tr("Transfer requires source water, soil capacity and no fire. Only the channel's own water ledger counts.","转移需要水源、土壤容量并且没有火灾。只读取设施自身的水量账本。"))
        }
        Condition::Contract{id}=>format!("{} {id}",tr("Complete the existing contract through its normal settlement rules:","按原有交付与结算规则完成契约：")),
    }
}
