//! Line protocol for the existing QuestBook, fixed quotes and dated knowledge.
use crate::{Action, Game, Error, Result, protocol::{Request, quote}, quests::ContractStatus};
fn number<T:std::str::FromStr>(s:&str)->Result<T>{s.parse().map_err(|_|Error::invalid(format!("invalid number: {s}")))}
pub fn resolve(game:&Game,key:&str)->Result<u64>{
    if let Some(rest)=key.strip_prefix("supply:") {
        let (town,item)=rest.split_once(':').ok_or_else(||Error::invalid("use supply:TOWN:ITEM"))?;
        let town:usize=number(town)?;let item=game.catalog.item_id(item)?;
        let mut candidates:Vec<_>=game.quests.contracts.iter().filter(|c|c.town==town&&c.item==item&&c.terms.demand.is_some()).collect();
        candidates.sort_by_key(|c|(match c.status{ContractStatus::Accepted=>0,ContractStatus::Available=>1,_=>2},std::cmp::Reverse(c.id)));
        return candidates.first().map(|c|c.id).ok_or_else(||Error::invalid("no procurement notice for this buyer and item"));
    }
    number(key)
}
pub fn structured(name:&str)->bool{matches!(name,"agreements"|"agreement"|"agreement-offer"|"needs"|"promise-history"|"knowledge"|"local-stories")}
pub fn parse(game:&Game,w:&[&str])->Result<Option<Request>>{
    let r=match w {
        ["accept",id,n]=>Request::Action(Action::AcceptQuantity{contract:resolve(game,id)?,quantity:number(n)?}),
        ["accept",id] if id.starts_with("supply:")=>Request::Action(Action::Accept{contract:resolve(game,id)?}),
        ["deliver",id,n]=>Request::Action(Action::DeliverContract{contract:resolve(game,id)?,quantity:number(n)?}),
        ["extend",id]=>Request::Action(Action::ExtendContract{contract:resolve(game,id)?}),
        ["abandon",id] if id.starts_with("supply:")=>Request::Action(Action::Abandon{contract:resolve(game,id)?}),
        ["claim",id] if id.starts_with("supply:")=>Request::Action(Action::Claim{contract:resolve(game,id)?}),
        ["ask-supply",npc,item]=>Request::Action(Action::AskSupply{npc:number(npc)?,item:game.catalog.item_id(item)?}),
        ["observe-market",town,item]=>Request::Action(Action::ObserveMarket{town:number(town)?,item:game.catalog.item_id(item)?}),
        [name,..] if structured(name)=>Request::Query(w.iter().map(|s|(*s).into()).collect()),
        _=>return Ok(None),
    };Ok(Some(r))
}
fn agreement(game:&Game,id:u64)->Result<String>{
    let c=game.quests.find(id).ok_or_else(||Error::invalid("unknown agreement"))?;
    Ok(format!(concat!("{{\"id\":{},\"town\":{},\"item\":{},\"status\":{},\"quantity\":{},\"delivered\":{},\"remaining\":{},",
        "\"fixed_reward\":{},\"paid\":{},\"escrow\":{},\"deadline_minute\":{},\"extended\":{},\"contact\":{},\"detail\":{},\"read_only\":true}}"),
        c.id,c.town,quote(&game.catalog.items[c.item as usize].key),quote(&format!("{:?}",c.status)),c.quantity,c.terms.delivered,c.remaining(),
        c.reward,c.terms.paid,c.escrow,c.deadline_minute.map_or("null".into(),|n|n.to_string()),c.terms.extended,
        c.terms.contact.map_or("null".into(),|id|id.to_string()),quote(&game.contract_progress_text(id,false)?)))
}
pub fn query(game:&Game,args:&[String])->Result<String>{
    let words:Vec<_>=args.iter().map(String::as_str).collect();
    match words.as_slice(){
        ["agreements"]=>Ok(format!("{{\"tick\":{},\"agreements\":[{}],\"read_only\":true}}",game.tick,
            game.quests.contracts.iter().map(|c|agreement(game,c.id)).collect::<Result<Vec<_>>>()?.join(","))),
        ["agreement",id]=>agreement(game,resolve(game,id)?),
        ["agreement-offer",rest @ ..]=>{
            let Some(Request::Action(action))=crate::protocol::parse(game,&rest.join(" "))? else {return Err(Error::invalid("agreement-offer needs an acceptance, delivery, extension or cancellation command"));};
            let p=game.contract_offer(action).ok_or_else(||Error::invalid("not a contract action"))?;
            Ok(format!("{{\"allowed\":{},\"payment\":{},\"detail\":{},\"read_only\":true}}",p.allowed(),p.coins_received,quote(&p.detail(game,false))))
        }
        ["needs"]=>Ok(format!("{{\"demands\":[{}],\"history_full\":{},\"read_only\":true}}",game.quests.life.demands.values().map(|d|
            format!("{{\"id\":{},\"town\":{},\"item\":{},\"kind\":{},\"desired\":{},\"observed_stock\":{},\"inbound\":{},\"promised\":{},\"uncovered\":{},\"observed_minute\":{}}}",
                d.id,d.town,quote(&game.catalog.items[d.item as usize].key),quote(d.kind.key()),d.desired,d.stock,d.inbound,d.promised,d.uncovered,d.observed_minute)).collect::<Vec<_>>().join(","),game.quests.contracts.len()>=crate::promises::MAX_CONTRACTS)),
        ["promise-history"]=>Ok(format!("{{\"receipts\":[{}],\"standing\":[{}],\"read_only\":true}}",game.quests.life.receipts.iter().map(|r|
            format!("{{\"sequence\":{},\"contract\":{},\"town\":{},\"minute\":{},\"event\":{},\"delivered\":{},\"paid\":{}}}",r.sequence,r.contract,r.town,r.minute,quote(r.event.key()),r.delivered,r.paid)).collect::<Vec<_>>().join(","),
            game.quests.life.standing.iter().map(|(town,s)|format!("{{\"town\":{},\"reliability\":{},\"completed\":{},\"cancelled\":{},\"expired\":{}}}",town,s.reliability,s.completed,s.cancelled,s.expired)).collect::<Vec<_>>().join(","))),
        ["knowledge"]=>Ok(format!("{{\"notes\":[{}],\"read_only\":true}}",game.quests.life.notes.iter().map(|n|
            format!("{{\"town\":{},\"item\":{},\"source_person\":{},\"observed_minute\":{},\"age_minutes\":{},\"reported_stock\":{},\"reported_price\":{},\"live\":false}}",
                n.town,quote(&game.catalog.items[n.item as usize].key),n.source.map_or("null".into(),|id|id.to_string()),n.minute,game.minute().saturating_sub(n.minute),n.stock,n.price)).collect::<Vec<_>>().join(","))),
        ["local-stories"]=>Ok(format!("{{\"cards\":[{}],\"read_only\":true}}",game.quests.contracts.iter().filter_map(|c|game.local_story(c.id,false)).map(|c|
            format!("{{\"contract\":{},\"stage\":{},\"title\":{},\"body\":{}}}",c.contract,quote(c.stage.key()),quote(&c.title),quote(&c.body))).collect::<Vec<_>>().join(","))),
        _=>Err(Error::invalid("invalid local life query")),
    }
}
