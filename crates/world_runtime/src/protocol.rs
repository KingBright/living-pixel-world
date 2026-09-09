//! Line-oriented developer/agent protocol. Query responses are JSON; mutations share Action.
use crate::{Action,BuildKind,Game,Pos,Error,Result};

#[derive(Debug,Clone)]
pub enum Request {SafeWait(crate::session::WaitFor),Action(Action),Advance(u64),AwaitGoal{key:String,ticks:u64},Query(Vec<String>),Save(String),Load(String),Checkpoint(String),Render(String),Replay(String),Verify,Assert(String)}
fn number<T:std::str::FromStr>(s:&str)->Result<T> {s.parse().map_err(|_|Error::invalid(format!("invalid number: {s}")))}
fn arguments(line:&str)->Result<Vec<String>> {
    let mut out=Vec::new();let mut word=String::new();let mut quote=false;let mut escape=false;
    for c in line.chars() {
        if escape {word.push(c);escape=false;continue;}
        if c=='\\'&&quote {escape=true;continue;}
        if c=='"' {quote=!quote;continue;}
        if c=='#'&&!quote {break;}
        if c.is_whitespace()&&!quote {if !word.is_empty(){out.push(std::mem::take(&mut word));}}else{word.push(c);}
    }
    if quote||escape {return Err(Error::invalid("unterminated quoted argument"));}
    if !word.is_empty() {out.push(word);}Ok(out)
}
pub fn parse(game:&Game,line:&str)->Result<Option<Request>> {
    if line.len()>16_384 {return Err(Error::invalid("command exceeds 16 KiB"));}
    let args=arguments(line)?;if args.is_empty(){return Ok(None);}
    let v:Vec<&str>=args.iter().map(String::as_str).collect();
    if let Some(request)=crate::life_protocol::parse(game,&v)? {return Ok(Some(request));}
    if let Some(request)=crate::autonomy_protocol::parse(game,&v)? {return Ok(Some(request));}
    if let Some(request)=crate::experience_protocol::parse(game,&v)? {return Ok(Some(request));}
    if matches!(v.first().copied(),Some("offer")) {crate::interaction_protocol::offer_action(game,&args)?;return Ok(Some(Request::Query(args)));}
    if v.as_slice()==["goals"] {return Ok(Some(Request::Query(args)));}
    if let Some(request)=crate::work_protocol::parse(game,&v)? {return Ok(Some(request));}
    let request=match v.as_slice() {
        ["move",x,y]=>Request::Action(Action::Move{dx:number(x)?,dy:number(y)?}),
        ["gather"]=>Request::Action(Action::Gather{at:game.player.position.tile(),item:None,quantity:1}),
        ["gather",item,n]=>Request::Action(Action::Gather{at:game.player.position.tile(),item:Some(game.catalog.item_id(item)?),quantity:number(n)?}),
        ["gather",item,n,x,y]=>Request::Action(Action::Gather{at:Pos::new(number(x)?,number(y)?),item:Some(game.catalog.item_id(item)?),quantity:number(n)?}),
        ["craft",recipe,n]=>Request::Action(Action::Craft{recipe:game.catalog.recipe_id(recipe)?,batches:number(n)?}),
        ["cancel",slot]=>Request::Action(Action::CancelCraft{slot:number(slot)?}),
        ["buy",town,item,n]=>Request::Action(Action::Buy{town:number(town)?,item:game.catalog.item_id(item)?,quantity:number(n)?}),
        ["sell",town,item,n]=>Request::Action(Action::Sell{town:number(town)?,item:game.catalog.item_id(item)?,quantity:number(n)?}),
        ["eat",item]=>Request::Action(Action::Eat{item:game.catalog.item_id(item)?}),
        ["equip",item]=>Request::Action(Action::Equip{item:game.catalog.item_id(item)?}),
        ["talk",id]=>Request::Action(Action::Talk{npc:number(id)?,topic:crate::civic::Topic::Greeting}),
        ["talk",id,topic]=>Request::Action(Action::Talk{npc:number(id)?,topic:parse_topic(topic)?}),
        ["give",npc,item,n]=>Request::Action(Action::Give{npc:number(npc)?,item:game.catalog.item_id(item)?,quantity:number(n)?}),
        ["citizen",town]=>Request::Action(Action::Register{town:number(town)?}),
        ["faction",id]=>Request::Action(Action::JoinFaction{faction:number(id)?}),
        ["stand"]=>Request::Action(Action::StandForElection),["vote",id]=>Request::Action(Action::Vote{candidate:number(id)?}),
        ["tax",n]=>Request::Action(Action::SetTax{permille:number(n)?}),
        ["policy",kind,state]=>Request::Action(Action::SetPolicy{policy:match *kind {"relief"=>crate::civic::Policy::PublicRelief,"forest"=>crate::civic::Policy::ForestProtection,_=>return Err(Error::invalid("policy must be relief or forest"))},enabled:match *state {"on"=>true,"off"=>false,_=>return Err(Error::invalid("policy state must be on or off"))}}),
        ["donate",town,coins]=>Request::Action(Action::Donate{town:number(town)?,coins:number(coins)?}),
        ["use",item]=>Request::Action(Action::UseItem{item:game.catalog.item_id(item)?,at:game.player.position.tile()}),
        ["use",item,x,y]=>Request::Action(Action::UseItem{item:game.catalog.item_id(item)?,at:Pos::new(number(x)?,number(y)?)}),
        ["plant",species]=>Request::Action(Action::Plant{species:plant_id(game,species)?,at:game.player.position.tile()}),
        ["plant",species,x,y]=>Request::Action(Action::Plant{species:plant_id(game,species)?,at:Pos::new(number(x)?,number(y)?)}),
        ["repair-equipment"]=>Request::Action(Action::RepairEquipment),
        ["survey"]=>Request::Action(Action::Survey{at:game.player.position.tile()}),
        ["survey",x,y]=>Request::Action(Action::Survey{at:Pos::new(number(x)?,number(y)?)}),
        ["attack"]=>Request::Action(Action::Attack),["dodge"]=>Request::Action(Action::Dodge),
        ["shoot",x,y]=>Request::Action(Action::Fire{target:Pos::new(number(x)?,number(y)?)}),
        ["build",kind,x,y]=>{
            let kind=match *kind {"campfire"=>BuildKind::Campfire,"gate"=>BuildKind::Gate,"bridge"=>BuildKind::Bridge,"wall"=>BuildKind::Wall,"farm"=>BuildKind::Farm,"well"=>BuildKind::Well,"chest"=>BuildKind::Chest,_=>return Err(Error::invalid("unknown building type"))};
            Request::Action(Action::Build{kind,at:Pos::new(number(x)?,number(y)?)})
        }
        ["gate",id]=>Request::Action(Action::ToggleGate{id:number(id)?}),["repair",road]=>Request::Action(Action::RepairRoad{road:number(road)?}),
        ["clean",x,y]=>Request::Action(Action::CleanWater{at:Pos::new(number(x)?,number(y)?)}),
        ["accept",id]=>Request::Action(Action::Accept{contract:number(id)?}),["claim",id]=>Request::Action(Action::Claim{contract:number(id)?}),["abandon",id]=>Request::Action(Action::Abandon{contract:number(id)?}),
        ["deposit",chest,item,n]=>Request::Action(Action::Deposit{chest:number(chest)?,item:game.catalog.item_id(item)?,quantity:number(n)?}),
        ["withdraw",chest,item,n]=>Request::Action(Action::Withdraw{chest:number(chest)?,item:game.catalog.item_id(item)?,quantity:number(n)?}),
        ["loot",id]=>Request::Action(Action::Loot{id:number(id)?}),["rest"]=>Request::Action(Action::Rest{sleeping:true}),["wake"]=>Request::Action(Action::Rest{sleeping:false}),["respawn"]=>Request::Action(Action::Respawn),
        ["ignite",x,y]=>Request::Action(Action::Ignite{at:Pos::new(number(x)?,number(y)?)}),
        ["pour",x,y,n]=>Request::Action(Action::Pour{at:Pos::new(number(x)?,number(y)?),litres:number(n)?}),
        ["rain",n]=>Request::Action(Action::Rain{millimetres:number(n)?}),
        ["teleport","town",id]=>{
            let i:usize=number(id)?;let s=game.economy.settlements.get(i).ok_or_else(||Error::invalid("unknown town"))?;Request::Action(Action::Teleport{at:s.center})
        }
        ["teleport","quest",id]=>{
            let q=game.quests.find(number(id)?).ok_or_else(||Error::invalid("unknown contract"))?;Request::Action(Action::Teleport{at:q.target})
        }
        ["teleport",x,y]=>Request::Action(Action::Teleport{at:Pos::new(number(x)?,number(y)?)}),
        ["height",x,y,e]=>Request::Action(Action::EditHeight{at:Pos::new(number(x)?,number(y)?),elevation_dm:number(e)?}),
        ["until-goal",key,minutes]=>{
            if !game.objectives.entries.iter().any(|o|o.key==*key) {return Err(Error::invalid("unknown goal key"));}
            let ticks=number::<u64>(minutes)?.checked_mul(crate::types::TICKS_PER_MINUTE).filter(|n|*n<=1_000_000).ok_or_else(||Error::invalid("goal wait exceeds 1000000 tick budget"))?;
            Request::AwaitGoal{key:(*key).into(),ticks}
        }
        ["ticks",n]=>Request::Advance(number(n)?),
        ["wait",minutes]=>Request::Advance(number::<u64>(minutes)?.checked_mul(crate::types::TICKS_PER_MINUTE).ok_or_else(||Error::invalid("time overflow"))?),
        ["save",path]=>Request::Save((*path).into()),["load",path]=>Request::Load((*path).into()),["checkpoint",path]=>Request::Checkpoint((*path).into()),
        ["render",path]=>Request::Render((*path).into()),["record",path]=>Request::Replay((*path).into()),
        ["verify"]=>Request::Verify,["assert",condition]=>Request::Assert((*condition).into()),
        ["status"]|["inventory"]|["recipes"]|["quests"]|["people"]|["buildings"]|["roads"]|["help"]|["events"]|["council"]|["population"]|["geology"]=>Request::Query(args.clone()),
        ["family",_]|["market",_]|["inspect",_,_]|["geology",_,_]=>Request::Query(args.clone()),
        _=>return Err(Error::invalid("unknown command or wrong argument count; use help")),
    };
    Ok(Some(request))
}
pub fn quote(text:&str)->String {
    let mut out=String::from("\"");
    for c in text.chars() {match c {'"'=>out.push_str("\\\""),'\\'=>out.push_str("\\\\"),'\n'=>out.push_str("\\n"),'\r'=>out.push_str("\\r"),'\t'=>out.push_str("\\t"),c if c<' '=>out.push_str(&format!("\\u{:04x}",c as u32)),c=>out.push(c)}}
    out.push('"');out
}
pub fn status(game:&Game)->String {
    let p=game.player.position.tile();
    format!("{{\"tick\":{},\"day\":{},\"minute_of_day\":{},\"season\":{},\"player\":{{\"x\":{},\"y\":{},\"hp\":{},\"stamina\":{},\"hunger\":{},\"coins\":{}}},\"npc_alive\":{},\"animals\":{},\"active_chunks\":{},\"water_l\":{},\"water_residual_l\":{},\"coin_residual\":{},\"checksum\":\"{:016x}\"}}",
        game.tick,game.day(),game.minute()%1440,quote(&format!("{}",game.season())),p.x,p.y,game.player.hp,game.player.stamina,game.player.hunger,game.player.coins,
        game.society.people.iter().filter(|p|p.hp>0).count(),game.ecology.population(),game.stream.active.chunks().len(),game.atlas.total_water(),game.water.residual(game.atlas.total_water()),i128::from(game.coin_total())-i128::from(game.initial_coins),game.checksum())
}
pub fn structured(name:&str)->bool {crate::life_protocol::structured(name)||crate::autonomy_protocol::structured(name)||crate::experience_protocol::structured(name)||crate::work_protocol::structured(name)||crate::interaction_protocol::structured(name)}
pub fn query(game:&Game,args:&[String])->Result<String> {
    if args.first().is_some_and(|n|crate::life_protocol::structured(n)) {return crate::life_protocol::query(game,args);}
    if args.first().is_some_and(|n|crate::autonomy_protocol::structured(n)) {return crate::autonomy_protocol::query(game,args);}
    if args.first().is_some_and(|n|crate::experience_protocol::structured(n)) {return crate::experience_protocol::query(game,args);}
    if args.first().is_some_and(|n|crate::interaction_protocol::structured(n)) {return crate::interaction_protocol::query_json(game,args);}
    if args.first().is_some_and(|n|crate::work_protocol::structured(n)) {return crate::work_protocol::query_json(game,args);}
    let get=|i:usize|args.get(i).map(String::as_str).ok_or_else(||Error::invalid("missing query argument"));
    Ok(match get(0)? {
        "status"=>return Ok(status(game)),
        "inventory"=>game.player.inventory.stacks.iter().map(|(&id,&n)|format!("{}: {} ({})",game.catalog.items[id as usize].key,n,game.catalog.items[id as usize].name)).collect::<Vec<_>>().join("\n"),
        "recipes"=>game.catalog.recipes.iter().map(|r|format!("{} | {} | {} minutes | {}",r.key,r.station,r.minutes,r.inputs.iter().map(|&(i,n)|format!("{}:{}",game.catalog.items[i as usize].key,n)).collect::<Vec<_>>().join(","))).collect::<Vec<_>>().join("\n"),
        "quests"=>game.quests.contracts.iter().map(|c|format!("{} {:?} {} | town {} | target {},{} | reward {}",c.id,c.status,c.title,c.town,c.target.x,c.target.y,c.reward)).collect::<Vec<_>>().join("\n"),
        "people"=>game.society.people.iter().map(|p|format!("{} {} {} town={} hp={} at={},{}",p.id,p.name,p.occupation,p.settlement,p.hp,p.position.tile().x,p.position.tile().y)).collect::<Vec<_>>().join("\n"),
        "talk"=>{let id=number(get(1)?)?;let person=game.society.person(id).ok_or_else(||Error::invalid("unknown person"))?;if !person.position.near(game.player.position,4){return Err(Error::invalid("person is out of speaking range"));}game.society.dialogue(id)?}
        "population"=>{
            let day=game.minute()/1440;let people=&game.society.people;
            format!("living={} adults={} children={} retained_deceased={} births={} settled_deaths={} limit={}\n{}",
                people.iter().filter(|p|p.hp>0).count(),people.iter().filter(|p|p.hp>0&&p.adult(day)).count(),
                people.iter().filter(|p|p.hp>0&&!p.adult(day)).count(),people.iter().filter(|p|p.hp==0).count(),game.society.births,game.society.deaths,crate::demography::MAX_PEOPLE,
                game.economy.settlements.iter().enumerate().map(|(i,t)|format!("town={i} {} population={} unrest={}",t.name,t.population,t.unrest)).collect::<Vec<_>>().join("\n"))
        }
        "family"=>{
            let p=game.society.person(number(get(1)?)?).ok_or_else(||Error::invalid("unknown person"))?;
            format!("{} age_days={} generation={} parents={:?} spouse={:?} kin={:?} culture={} faction={} death_day={:?} estate_settled={}",p.name,p.age_days(game.minute()/1440),p.generation,p.parents,p.spouse,p.kin,p.culture,p.faction,p.death_day,p.estate_settled)
        }
        "geology"=>{
            let at=if args.len()==1 {game.player.position.tile()}else{Pos::new(number(get(1)?)?,number(get(2)?)?)};
            let i=game.atlas.index(at).ok_or_else(||Error::invalid("outside world"))?;
            if !game.settings.sandbox&&!game.player.surveys.contains(&i) {return Err(Error::invalid("survey this region first"));}
            game.atlas.cells[i].geology.description()
        }
        "council"=>{
            let c=&game.council;let p=&game.economy.polity;
            format!("leader={} election_day={} term={} tax_permille={} citizenship={:?} player_faction={:?} standing={} ballot={:?} relief={} forest={} relief_units={}\nCandidates: {:?}\nLast result: {:?}\nFactions: 0 River Commons; 1 Craft Guild; 2 Valley Wardens",
                p.leader,p.election_day+1,c.term,p.tax_permille,c.citizenship,c.player_faction,c.standing,c.ballot,c.public_relief,c.forest_protection,c.relief_units,c.candidates(&game.society,&game.player,game.minute()/1440),c.last_results)
        }
        "market"=>{
            let index:usize=number(get(1)?)?;let s=game.economy.settlements.get(index).ok_or_else(||Error::invalid("unknown market"))?;
            format!("{} treasury={}\n{}",s.name,s.treasury,s.prices.iter().map(|(&id,&p)|format!("{} stock={} buy={} sell={}",game.catalog.items[id as usize].key,s.inventory.count(id),p,(u64::from(p)*4/5).max(1))).collect::<Vec<_>>().join("\n"))
        }
        "buildings"=>game.structures.values().map(|s|format!("{} {:?} {},{} open={} hp={}",s.id,s.kind,s.at.x,s.at.y,s.open,s.health)).collect::<Vec<_>>().join("\n"),
        "roads"=>game.economy.roads.iter().enumerate().map(|(i,r)|format!("{}: {} -> {} condition={} bridge={:?}",i,r.from,r.to,r.condition,r.bridge_cell.map(|j|game.atlas.centre(j)))).collect::<Vec<_>>().join("\n"),
        "events"=>game.events.iter().rev().take(20).map(|e|format!("{} {} {}",e.tick,e.kind,e.text)).collect::<Vec<_>>().join("\n"),
        "inspect"=>{
            let at=Pos::new(number(get(1)?)?,number(get(2)?)?);let i=game.atlas.index(at).ok_or_else(||Error::invalid("outside world"))?;let c=&game.atlas.cells[i];let t=game.stream.tile(&game.atlas,at);
            format!("{},{} | {} | elevation={}dm depth={}mm soil={}L snow={}L ice={}L plants={}g pollutant={}g fire={} flags={}",at.x,at.y,c.habitat.code(),t.elevation_dm,t.water_mm,c.soil_l,c.snow_l,c.ice_l,c.plant_mass(),c.pollutant_g,c.fire,t.flags)
        }
        "help"=>HELP.into(),
        _=>return Err(Error::invalid("unknown query")),
    })
}
fn plant_id(game:&Game,key:&str)->Result<u16> {
    game.catalog.plants.iter().position(|p|p.key==key).map(|i|i as u16).ok_or_else(||Error::invalid("unknown plant species"))
}
fn parse_topic(s:&str)->Result<crate::civic::Topic> {
    use crate::civic::Topic;
    match s {"greeting"=>Ok(Topic::Greeting),"news"=>Ok(Topic::News),"work"=>Ok(Topic::Work),"family"=>Ok(Topic::Family),"politics"=>Ok(Topic::Politics),"promises"=>Ok(Topic::Promises),_=>Err(Error::invalid("topic must be greeting, news, work, family, politics or promises"))}
}
pub const HELP:&str="agreements | agreement ID|supply:TOWN:ITEM | needs | local-stories | promise-history | knowledge\naccept ID [QUANTITY] | deliver ID QUANTITY | extend ID | agreement-offer COMMAND\nobserve-market TOWN ITEM | ask-supply NPC ITEM | talk NPC promises\ntargets [RADIUS] | target KIND:ID | activity [player|NPC_ID] | guide | wait-safe MINUTES | wait-work-safe latest|ID MAX_MINUTES | wait-goal-safe KEY MAX_MINUTES | offer ACTION (buy/sell/gather/work/build/repair) | goals | until-goal KEY MAX_GAME_MINUTES\nassert goals | assert goal:KEY | assert pending:KEY\nscenario | preview objective|repair ROAD|irrigation [X Y]|build KIND X Y\nwork objective|repair ROAD|irrigation [X Y]|build KIND X Y\nprojects | project ID|latest | work-receipts | waterworks | logistics\nwork pause|resume|cancel|refund|release ID|latest | work hire ID|latest NPC\nirrigation toggle ID\npopulation | family NPC | council | survey [X Y] | geology [X Y]\ntalk NPC [greeting|news|work|family|politics] | give NPC ITEM COUNT\ncitizen TOWN | faction 0..2 | stand | vote CANDIDATE | donate TOWN COINS\ntax PERMILLE | policy relief|forest on|off\nuse ITEM [X Y] | plant SPECIES [X Y] | repair-equipment\nstatus | inventory | recipes | quests | people | roads | buildings | events\ninspect X Y | talk NPC_ID | market TOWN\nmove DX DY | ticks N | wait GAME_MINUTES | rest | wake\ngather [ITEM COUNT [X Y]] | craft RECIPE BATCHES | cancel SLOT\nbuy TOWN ITEM COUNT | sell TOWN ITEM COUNT | eat ITEM | equip ITEM\nattack | dodge | shoot X Y | ignite X Y | respawn\nbuild campfire|gate|bridge|wall|farm|well|chest X Y | gate ID | repair ROAD\nclean X Y | accept ID | claim ID | abandon ID | loot ID\ndeposit CHEST ITEM N | withdraw CHEST ITEM N\nsave PATH | load PATH | checkpoint PATH | render PATH | record PATH\nverify | assert water | assert coins | assert alive\nSandbox only: teleport X Y | teleport town ID | teleport quest ID | rain MM | pour X Y LITRES | height X Y DM";
