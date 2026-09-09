//! Personal agreements and local public notices; all settlement goes through runtime Actions.
use crate::{MenuEntry, UiState, Panel, experience_ui::UiEffect};
use world_runtime::{Action, Game, quests::{ContractStatus,Goal}};
#[derive(Clone,Copy)]
enum Route { None, Open(u64), Back, Cancel(u64) }
struct Choice {entry:MenuEntry,route:Route}
fn text(zh:bool,en:&str,cn:&str)->String{if zh{cn}else{en}.into()}
fn row(label:String,detail:String,action:Option<Action>,route:Route)->Choice {Choice{entry:MenuEntry{label,detail,action},route}}
fn choices(game:&Game,ui:&UiState)->Vec<Choice>{
    let zh=ui.chinese;let mut rows=Vec::new();
    if let Some(id)=ui.order_focus {
        rows.push(row(text(zh,"Back to agreements","返回订单列表"),String::new(),None,Route::Back));
        let Some(c)=game.quests.find(id) else {rows.push(row(text(zh,"Agreement missing","订单已不存在"),text(zh,"The selection was not silently replaced.","没有自动替换成另一个订单。"),None,Route::None));return rows;};
        rows.push(row(format!("#{} {:?} | {}",c.id,c.status,c.title),game.contract_progress_text(id,zh).unwrap_or_default(),None,Route::None));
        if let Some(card)=game.local_story(id,zh){rows.push(row(card.title,card.body,None,Route::None));}
        rows.push(row(text(zh,"Buyer and receiving point","买方与接收地点"),game.contract_contact_description(c,zh),None,Route::None));
        if c.can_accept() {
            rows.push(row(text(zh,"Accept the whole agreement","承接整个订单"),text(zh,"This commits you to the displayed amount and deadline. Funding comes from the buyer, not a new money source.","确认后承担显示的数量与期限；资金来自买方，不会新生成金币。"),Some(Action::Accept{contract:id}),Route::None));
            if !c.authored&&c.quantity>1 {
                let mut quantities=std::collections::BTreeSet::new();quantities.insert(1);quantities.insert(c.quantity/2);
                for quantity in quantities {rows.push(row(format!("{} {}",text(zh,"Commit to only","只承接数量"),quantity),text(zh,"Reduce the new promise before signing. Payment is reduced proportionally.","签约前缩小承诺，约定报酬按比例减少。"),Some(Action::AcceptQuantity{contract:id,quantity}),Route::None));}
            }
        }
        if c.status==ContractStatus::Accepted {
            if c.goal==Goal::Deliver {
                let mut amounts=std::collections::BTreeSet::new();amounts.insert(1);amounts.insert(c.remaining().min(game.player.inventory.count(c.item)).max(1));
                for quantity in amounts {rows.push(row(format!("{} {}",text(zh,"Deliver","交付数量"),quantity),text(zh,"Moves goods into buyer stock and pays the agreed cumulative amount. Produced or purchased goods are equally eligible.","物资进入买方库存，按累计交付结算；自制、雇工生产或购买的物资均可交付。"),Some(Action::DeliverContract{contract:id,quantity}),Route::None));}
            }else{rows.push(row(text(zh,"Submit the actual result","提交实际完成结果"),c.description.clone(),Some(Action::Claim{contract:id}),Route::None));}
            if c.deadline_minute.is_some()&&!c.terms.extended {rows.push(row(text(zh,"Request one 12-hour extension","申请一次十二游戏小时延期"),text(zh,"Requires a partial delivery or an established reliable agreement history. No extra payment.","需要已交付部分物资，或有可靠履约记录；不额外发钱。"),Some(Action::ExtendContract{contract:id}),Route::None));}
            if ui.cancel_order_confirm==Some(id) {
                rows.push(row(text(zh,"CONFIRM cancellation","确认取消剩余承诺"),text(zh,"Accepted goods and earned payments stay with their owners. Unspent escrow returns to the buyer; reliability may decrease.","已交物资和已赚报酬不撤销；未支付托管退还买方，信任可能下降。"),Some(Action::Abandon{contract:id}),Route::None));
            }else{rows.push(row(text(zh,"Discuss cancelling this agreement","考虑取消这份承诺"),text(zh,"Select to review the consequences before confirmation.","先查看后果，再确认取消。"),None,Route::Cancel(id)));}
        }
        rows.push(row(text(zh,"Record this market's current quote","记录当地当前市场报价"),text(zh,"Requires a visit to this market. The note is dated and is not a live remote inventory view.","必须到达该市场；记录带时间，不会成为远程实时库存。"),Some(Action::ObserveMarket{town:c.town as u16,item:c.item}),Route::None));
        if let Some(npc)=c.terms.contact {
            rows.push(row(text(zh,"Talk to the contact about our agreements","向接洽人回顾合作"),text(zh,"The named person must be alive and nearby. The settlement desk remains available if the contact leaves.","指定人物须仍在世且在附近；联系人离开后，聚落结算点仍然有效。"),Some(Action::Talk{npc,topic:world_runtime::civic::Topic::Promises}),Route::None));
            rows.push(row(text(zh,"Ask for a dated local supply report","询问带时间的本地供货信息"),text(zh,"Only a nearby local person at this market can report its current stock.","只能向位于本地市场的附近居民询问，不会读取遥远市场库存。"),Some(Action::AskSupply{npc,item:c.item}),Route::None));
        }
    }else{
        rows.push(row(text(zh,"Agreements and local life","订单与地方生活"),text(zh,"Local public notices and your personal agreement history. Unsigned notices can expire without penalizing you. J opens the older objective journal.","显示附近公共公告和你的合作记录。未接取公告过期不处罚你；J 可查看目标日志。"),None,Route::None));
        let near=game.economy.nearest(game.player.position.tile(),32);
        let mut contracts:Vec<_>=game.quests.contracts.iter().filter(|c|c.status!=ContractStatus::Locked&&(c.terms.accepted_at.is_some()||c.terms.paid>0||Some(c.town)==near)).collect();
        contracts.sort_by_key(|c|(match c.status{ContractStatus::Accepted=>0,ContractStatus::Available=>1,_=>2},std::cmp::Reverse(c.id)));
        for c in contracts.into_iter().take(64) {
            rows.push(row(format!("#{} {:?} {}/{} | {}",c.id,c.status,c.terms.delivered,c.quantity,c.title),
                game.contract_progress_text(c.id,zh).unwrap_or_default(),None,Route::Open(c.id)));
        }
        if game.quests.contracts.len()>=world_runtime::promises::MAX_CONTRACTS {rows.push(row(text(zh,"History capacity reached","契约历史容量已满"),text(zh,"No more notices will be generated until an archive policy is implemented. Existing agreements and escrow remain intact.","历史归档尚待完善，达到上限后停止新增公告，已有契约与托管不会被删除。"),None,Route::None));}
        for (town,s) in &game.quests.life.standing {
            rows.push(row(format!("{} | {} {}",game.economy.settlements[*town].name,text(zh,"reliability","可靠度"),s.reliability),format!("{} {} / {} {} / {} {}",text(zh,"completed","履约"),s.completed,text(zh,"cancelled","取消"),s.cancelled,text(zh,"missed","逾期"),s.expired),None,Route::None));
        }
        for note in game.quests.life.notes.iter().rev().take(8) {
            rows.push(row(format!("{}: {}",text(zh,"Dated report","历史供货记录"),game.catalog.items[note.item as usize].name),
                format!("{} | {} {} | {} {} | {} {} | {}",game.economy.settlements[note.town].name,text(zh,"minute","记录分钟"),note.minute,
                    text(zh,"stock","当时数量"),note.stock,text(zh,"price","当时单价"),note.price,text(zh,"May be stale; no reservation.","可能过时，不预留货物。")),None,Route::None));
        }
    }
    rows
}
pub(crate) fn entries(game:&Game,ui:&UiState)->Vec<MenuEntry>{choices(game,ui).into_iter().map(|r|r.entry).collect()}
pub(crate) fn activate(game:&Game,ui:&mut UiState)->UiEffect {
    let Some(c)=choices(game,ui).into_iter().nth(ui.selection)else{return UiEffect::None;};
    if let Some(action)=c.entry.action {
        if let Some(p)=game.interaction_preview(action) {if !p.allowed(){ui.message=p.detail(game,ui.chinese);return UiEffect::None;}}
        return UiEffect::Action(action);
    }
    match c.route {
        Route::Open(id)=>{ui.order_focus=Some(id);ui.cancel_order_confirm=None;ui.selection=0;},
        Route::Back=>{ui.order_focus=None;ui.cancel_order_confirm=None;ui.selection=0;},
        Route::Cancel(id)=>{ui.cancel_order_confirm=Some(id);ui.message=text(ui.chinese,"Review the confirmation row to cancel.","查看确认行后再取消。");},
        Route::None=>ui.message=c.entry.detail,
    }
    ui.panel=Panel::Orders;UiEffect::None
}
