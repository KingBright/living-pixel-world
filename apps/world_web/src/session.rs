//! Platform-neutral host state, shared runtime rules and touch/keyboard semantic commands.
use std::time::Duration;
use world_runtime::{Action, BuildKind, Error, Game, Result, Settings, storage, targets::TargetUse};
use world_view::{Frame, Panel, UiState, HEIGHT, WIDTH, experience_ui::{self, UiEffect}};

const ACTION_SOFT_LIMIT: usize = 80_000;
const ACTION_RETAIN_WINDOW: usize = 16_384;

pub struct WebSession {
    pub game: Game,
    pub ui: UiState,
    frame: Frame,
    rgba: Vec<u8>,
    synth: world_view::audio::Synth,
    revision: u32,
}
fn quoted(s: &str) -> String {
    let mut out=String::from("\"");
    for c in s.chars() { match c {
        '"'=>out.push_str("\\\""), '\\'=>out.push_str("\\\\"), '\n'=>out.push_str("\\n"),
        '\r'=>out.push_str("\\r"), '\t'=>out.push_str("\\t"),
        c if c<' '=>out.push_str(&format!("\\u{:04x}",c as u32)), _=>out.push(c),
    }}
    out.push('"');out
}
impl WebSession {
    pub fn new(seed: u32, scenario: &str) -> Result<Self> {
        let settings=Settings{seed:u64::from(seed),size_m:1024,active_radius:0,sandbox:false};
        let source=match scenario {
            "dry-fields"=>Some(include_str!("../../../assets/scenarios/dry-fields.tsv")),
            "river-crossing"=>Some(include_str!("../../../assets/scenarios/river-crossing.tsv")),
            "river-journey"=>Some(include_str!("../../../assets/scenarios/river-journey.tsv")),
            "community-garden"=>Some(include_str!("../../../assets/scenarios/community-garden.tsv")),
            "autumn-orders"=>Some(include_str!("../../../assets/scenarios/autumn-orders.tsv")),
            "repair-orders"=>Some(include_str!("../../../assets/scenarios/repair-orders.tsv")),
            "free-world"=>None,
            _=>return Err(Error::invalid("未知场景，没有读取磁盘或替换成其他世界。")),
        };
        let game=match source {
            Some(s)=>world_runtime::scenarios::ScenarioDefinition::parse(s)?.instantiate(settings,world_runtime::content::Catalog::builtin()?)?,
            None=>Game::new(settings)?,
        };
        let mut ui=UiState::default();ui.chinese=true;ui.guide_visible=false;ui.panel=Panel::Guide;
        ui.message="点选菜单查看详情；关闭面板后，拖动左侧摇杆或使用 WASD 移动。".into();ui.sync_time();
        let mut rgba=vec![0u8;WIDTH*HEIGHT*4];
        for px in rgba.chunks_exact_mut(4) { px[3]=255; }
        Ok(Self{game,ui,frame:Frame::new(),rgba,synth:Default::default(),revision:1})
    }
    fn changed(&mut self) { self.revision=self.revision.wrapping_add(1);self.ui.sync_time(); }
    fn compact_actions_if_needed(&mut self) {
        if self.game.actions.len()>=ACTION_SOFT_LIMIT {
            self.game.compact_action_log(ACTION_RETAIN_WINDOW);
        }
    }
    fn apply(&mut self,a:Action)->Result<()> {
        self.compact_actions_if_needed();
        self.ui.clock.cancel_wait();
        if let Some(p)=self.game.interaction_preview(a) {if !p.allowed(){return Err(Error::invalid(p.detail(&self.game,true)));}}
        self.ui.message=self.game.command(a)?;
        self.compact_actions_if_needed();
        if matches!(a,Action::Approach{..}|Action::StartProduction{..}|Action::PauseProduction{paused:false,..}|Action::CancelProduction{..}) {
            self.ui.panel=Panel::None;self.ui.selection=0;
        }
        if matches!(a,Action::Approach{..}) {self.ui.route_notice=None;}
        Ok(())
    }
    fn stop(&mut self)->Result<()> {
        self.compact_actions_if_needed();
        if self.game.player.hp>0&&(self.game.player.dx!=0||self.game.player.dy!=0){self.game.command(Action::Move{dx:0,dy:0})?;}
        Ok(())
    }
    pub fn movement(&mut self,x:i32,y:i32)->Result<()> {
        if !(-1..=1).contains(&x)||!(-1..=1).contains(&y){return Err(Error::invalid("方向必须位于 -1..1"));}
        self.ui.sync_time();
        let can_walk=self.ui.panel==Panel::None&&!self.ui.paused&&self.ui.clock.focused&&self.game.player.hp>0;
        let (dx,dy)=if can_walk{(x as i8,y as i8)}else{(0,0)};
        if self.game.player.hp>0&&(dx!=self.game.player.dx||dy!=self.game.player.dy) {
            self.compact_actions_if_needed();
            if dx!=0||dy!=0 {self.ui.clock.cancel_wait();}
            self.game.command(Action::Move{dx,dy})?;self.compact_actions_if_needed();self.changed();
        }
        Ok(())
    }
    pub fn focus(&mut self,focused:bool)->Result<()> {
        if !focused {self.stop()?;}
        self.ui.clock.set_focus(focused);self.changed();Ok(())
    }
    pub fn frame(&mut self,milliseconds:f64)->Result<u32> {
        if !milliseconds.is_finite()||milliseconds<0.0{return Err(Error::invalid("无效帧间隔"));}
        self.ui.sync_time();if self.ui.paused||!self.ui.clock.focused{self.stop()?;}
        let waiting=self.ui.clock.wait.is_some();
        let budget=self.ui.clock.frame_budget(Duration::from_secs_f64((milliseconds/1000.0).min(3600.0)),self.ui.panel!=Panel::None);
        let n=match self.ui.clock.advance_frame(&mut self.game,budget){Ok(n)=>n,Err(e)=>{self.ui.clock.manual_pause=true;self.ui.clock.cancel_wait();self.ui.message=format!("模拟已暂停：{e}");self.changed();return Err(e);}};
        if n>0 {self.changed();}
        if waiting&&self.ui.clock.wait.is_none(){if let Some((_,stop))=&self.ui.clock.last_wait{self.ui.message=stop.describe(true);}}
        if let Some(o)=&self.game.autonomy.outcome{if self.ui.route_notice!=Some(o.tick){self.ui.message=o.message.clone();self.ui.route_notice=Some(o.tick);}}
        self.compact_actions_if_needed();
        self.ui.sync_time();Ok(n)
    }
    pub fn render_rgba(&mut self) {
        world_view::render_browser(&self.game,&self.ui,&mut self.frame);
        for (&p,dst) in self.frame.pixels.iter().zip(self.rgba.chunks_exact_mut(4)) {
            dst[0]=(p>>16) as u8;
            dst[1]=(p>>8) as u8;
            dst[2]=p as u8;
            dst[3]=255;
        }
    }
    pub fn rgba_ptr(&self)->usize { self.rgba.as_ptr() as usize }
    pub fn rgba_len(&self)->usize { self.rgba.len() }
    pub fn width(&self)->usize { WIDTH }
    pub fn height(&self)->usize { HEIGHT }
    pub fn pixels(&mut self)->&[u8] {
        self.render_rgba();
        &self.rgba
    }
    fn panel(&mut self,p:Panel)->Result<()> {
        self.stop()?;self.ui.panel=if self.ui.panel==p{Panel::None}else{p};self.ui.selection=0;Ok(())
    }
    pub fn command(&mut self,c:&str)->Result<()> {
        if !self.ui.clock.focused&&!matches!(c,"suspend"|"close") {return Err(Error::invalid("请先返回游戏页面。"));}
        let result=(||->Result<()>{match c {
            "resume"=>{self.ui.panel=Panel::None;self.ui.clock.manual_pause=false;self.ui.clock.latch=None;self.ui.clock.clear_debt();},
            "pause"=>{self.stop()?;self.ui.clock.toggle_pause();},
            "suspend"=>{self.stop()?;self.ui.clock.manual_pause=true;self.ui.clock.cancel_wait();},
            "close"=>{self.stop()?;self.ui.panel=Panel::None;self.ui.build=None;},
            "cancel"=>{self.stop()?;if self.game.autonomy.approach.is_some(){self.game.command(Action::StopApproach)?;}if let Some(id)=self.game.ateliers.active_for(world_runtime::activity::ActorRef::Player).map(|j|j.id){self.game.command(Action::PauseProduction{id,paused:true})?;}self.ui.clock.cancel_wait();self.ui.panel=Panel::None;self.ui.build=None;},
            "inventory"=>self.panel(Panel::Inventory)?,"gather"=>self.panel(Panel::Gather)?,
            "craft"=>self.panel(Panel::Crafting)?,"market"=>{self.ui.market=None;self.panel(Panel::Market)?;},
            "journal"=>self.panel(Panel::Journal)?,"map"=>self.panel(Panel::Map)?,
            "guide"=>self.panel(Panel::Guide)?,"time"=>self.panel(Panel::Time)?,
            "orders"=>{self.ui.order_focus=None;self.ui.cancel_order_confirm=None;self.panel(Panel::Orders)?;},
            "workshop"=>self.panel(Panel::Atelier)?,"work"=>{self.ui.work_focus=None;self.panel(Panel::Work)?;},
            "council"=>self.panel(Panel::Council)?,"use"=>self.panel(Panel::Use)?,
            "garden"=>self.panel(Panel::Gardening)?,"storage"=>self.panel(Panel::Storage)?,
            "next"=>{self.stop()?;experience_ui::cycle_target(&self.game,&mut self.ui);},
            "interact"=>{self.stop()?;experience_ui::open_context(&self.game,&mut self.ui);},
            "approach"=>{if let Some(target)=self.ui.focus {self.apply(Action::Approach{target,arrival:world_runtime::autonomy::Arrival::Inspect})?;}else{return Err(Error::invalid("先点选场景中的对象，或点「换目标」。"));}},
            "attack"=>{if self.ui.panel==Panel::None&&!self.ui.paused{self.apply(Action::Attack)?;}},
            "dodge"=>{if self.ui.panel==Panel::None&&!self.ui.paused{self.apply(Action::Dodge)?;}},
            "rest"=>self.apply(Action::Rest{sleeping:!self.game.player.sleeping})?,
            "respawn"=>self.apply(Action::Respawn)?,
            "survey"=>self.apply(Action::Survey{at:self.ui.inspect.unwrap_or(self.game.player.position.tile())})?,
            "tab"=>{if matches!(self.ui.panel,Panel::Market|Panel::Storage){self.ui.selling=!self.ui.selling;}if self.ui.panel==Panel::Atelier{self.ui.workshop_page=(self.ui.workshop_page+1)%3;}self.ui.selection=0;},
            "faster"=>self.ui.clock.speed=(self.ui.clock.speed*2).min(16),
            "slower"=>self.ui.clock.speed=(self.ui.clock.speed/2).max(1),
            "step"=>{self.stop()?;self.ui.clock.cancel_wait();self.ui.clock.manual_pause=true;self.ui.clock.clear_debt();self.game.advance(1)?;},
            "up"=>self.ui.selection=self.ui.selection.saturating_sub(1),
            "down"=>self.ui.selection=(self.ui.selection+1).min(world_view::menu_entries(&self.game,&self.ui).len().saturating_sub(1)),
            "activate"=>self.activate()?,
            _ if c.starts_with("build:")=>{let kind=match &c[6..]{"fire"=>BuildKind::Campfire,"gate"=>BuildKind::Gate,"bridge"=>BuildKind::Bridge,"wall"=>BuildKind::Wall,"farm"=>BuildKind::Farm,"well"=>BuildKind::Well,"chest"=>BuildKind::Chest,_=>return Err(Error::invalid("未知建筑"))};self.ui.panel=Panel::None;self.ui.build=Some(kind);self.ui.message="已选择建筑。点选附近地面放置；取消可退出。实时规则会检查材料与位置。".into();},
            _=>return Err(Error::invalid("未知界面命令")),
        }Ok(())})();
        if let Err(ref e)=result{self.ui.message=e.to_string();}self.changed();result
    }
    fn activate(&mut self)->Result<()> {
        match experience_ui::activate(&self.game,&mut self.ui) {
            UiEffect::None=>{},UiEffect::Action(a)=>self.apply(a)?,
            UiEffect::Wait(w)=>{self.stop()?;self.ui.clock.start_wait(&self.game,w)?;self.ui.panel=Panel::None;self.ui.selection=0;self.ui.message="正在有限等待；点取消可中断，危险会触发自动暂停。".into();},
        }Ok(())
    }
    pub fn select(&mut self,index:usize)->Result<()> {
        if index>=world_view::menu_entries(&self.game,&self.ui).len(){return Err(Error::invalid("菜单项目不存在"));}
        self.ui.selection=index;self.changed();Ok(())
    }
    pub fn choose(&mut self,index:usize,revision:u32)->Result<()> {
        if !self.ui.clock.focused{return Err(Error::invalid("页面不在前台"));}
        if revision!=self.revision{return Err(Error::invalid("菜单已经变化，请核对更新后的内容再操作。"));}
        if index>=world_view::menu_entries(&self.game,&self.ui).len(){return Err(Error::invalid("菜单项目不存在"));}
        self.ui.selection=index;let result=self.activate();if let Err(ref e)=result{self.ui.message=e.to_string();}self.changed();result
    }
    pub fn pointer(&mut self,x:f32,y:f32,secondary:bool)->Result<()> {
        if !x.is_finite()||!y.is_finite()||x<0.0||x>=WIDTH as f32||y<0.0||y>=HEIGHT as f32{return Err(Error::invalid("点击位于游戏画面之外"));}
        if self.ui.panel!=Panel::None||!self.ui.clock.focused{return Ok(());}
        let at=world_view::screen_to_world(&self.game,x,y);
        if secondary {if !self.ui.paused{self.apply(Action::Fire{target:at})?;}}
        else if let Some(kind)=self.ui.build {self.apply(Action::Build{kind,at})?;}
        else{let t=experience_ui::pick(&self.game,x as i32,y as i32);experience_ui::select_target(&self.game,&mut self.ui,t);}
        self.changed();Ok(())
    }
    pub fn save(&self)->Result<Vec<u8>>{storage::export_save_bytes(&self.game)}
    pub fn load(&mut self,bytes:&[u8])->Result<()> {
        if bytes.len()>32*1024*1024{return Err(Error::invalid("网页版单份存档上限为 32 MiB"));}
        let next=storage::import_save_bytes(bytes)?;
        if next.settings.size_m>2048||next.settings.active_radius>1{return Err(Error::invalid("该世界超出网页版的大小预算，原世界没有被替换。"));}
        self.game=next;self.compact_actions_if_needed();self.ui.reset_for_loaded_world();self.ui.message="已完整校验并载入存档。世界暂停中，点继续开始。".into();
        self.frame.clear_presentation();self.synth=Default::default();self.changed();Ok(())
    }
    pub fn audio(&mut self)->Vec<f32>{if self.ui.paused{vec![0.0;(world_view::audio::RATE/10*2) as usize]}else{self.synth.samples(&self.game)}}
    pub fn state(&self)->String {
        let rows=if matches!(self.ui.panel,Panel::None|Panel::Map){Vec::new()}else{world_view::menu_entries(&self.game,&self.ui)};
        let entries=rows.iter().map(|e|format!("{{\"label\":{},\"detail\":{},\"has_action\":{}}}",quoted(&e.label),quoted(&e.detail),e.action.is_some())).collect::<Vec<_>>().join(",");
        let target_detail=self.ui.focus.and_then(|t|self.game.target_details(t));
        let target=target_detail.as_ref().map_or(String::new(),|d|d.title.clone());
        let mut target_uses:Vec<&'static str>=Vec::new();
        if let Some(d)=&target_detail {
            for u in &d.uses {
                let tag=match u {
                    TargetUse::Talk(_)=>"talk",
                    TargetUse::Trade(_)=>"trade",
                    TargetUse::Workshop(_)|TargetUse::Production(_)=>"workshop",
                    TargetUse::Work=>"work",
                    TargetUse::Gather=>"gather",
                    TargetUse::Craft=>"craft",
                    TargetUse::Garden=>"garden",
                    TargetUse::Store(_)=>"storage",
                    TargetUse::UseItem=>"use",
                    TargetUse::Survey=>"survey",
                    TargetUse::Loot(_)=>"loot",
                    TargetUse::Gate(_)=>"gate",
                    TargetUse::Irrigation(_)=>"irrigation",
                };
                if !target_uses.contains(&tag) { target_uses.push(tag); }
            }
        }
        let target_uses_json=target_uses.iter().map(|t|quoted(t)).collect::<Vec<_>>().join(",");
        let pause=self.ui.clock.pause_reason(self.ui.panel!=Panel::None).map_or("",|p|p.label(true));
        let g=&self.game;
        format!("{{\"version\":\"0.9.1-web\",\"tick\":{},\"revision\":{},\"actions_len\":{},\"x\":{},\"y\":{},\"hp\":{},\"stamina\":{},\"hunger\":{},\"coins\":{},\"day\":{},\"time\":{},\"weather\":{},\"paused\":{},\"pause_reason\":{},\"speed\":{},\"panel\":{},\"selection\":{},\"target\":{},\"target_uses\":[{}],\"message\":{},\"building\":{},\"entries\":[{}]}}",
            g.tick,self.revision,g.actions.len(),g.player.position.x,g.player.position.y,g.player.hp,g.player.stamina,g.player.hunger,g.player.coins,g.day(),
            quoted(&format!("{:02}:{:02}",g.minute()%1440/60,g.minute()%60)),quoted(&format!("{:?}",g.weather.at(&g.atlas,g.player.position.tile()).kind)),
            self.ui.paused,quoted(pause),self.ui.speed,quoted(&format!("{:?}",self.ui.panel)),self.ui.selection,quoted(&target),target_uses_json,quoted(&self.ui.message),self.ui.build.is_some(),entries)
    }
}

#[cfg(test)] mod tests {
    use super::*;
    fn session()->WebSession {WebSession::new(42,"dry-fields").unwrap()}
    #[test] fn portable_envelope_is_native_compatible_and_load_is_atomic(){
        let mut s=session();let bytes=s.save().unwrap();assert_eq!(&bytes[..8],b"LPWSAVE\0");
        assert_eq!(storage::import_save_bytes(&bytes).unwrap().checksum(),s.game.checksum());
        let before=s.game.checksum();let mut corrupt=bytes.clone();*corrupt.last_mut().unwrap()^=1;
        assert!(s.load(&corrupt).is_err());assert_eq!(s.game.checksum(),before);
        s.command("resume").unwrap();s.frame(100.0).unwrap();s.load(&bytes).unwrap();
        assert_eq!(s.game.checksum(),before);assert!(s.ui.paused);
    }
    #[test] fn canvas_and_dom_queries_never_advance_authority(){let mut s=session();let h=s.game.checksum();assert!(s.state().contains("\"entries\""));assert_eq!(s.pixels().len(),WIDTH*HEIGHT*4);s.pixels();assert_eq!(s.game.checksum(),h);}
    #[test] fn focus_loss_releases_movement_and_requires_resume(){let mut s=session();s.command("resume").unwrap();s.movement(1,0).unwrap();s.focus(false).unwrap();assert_eq!(s.game.player.dx,0);let tick=s.game.tick;s.frame(100.0).unwrap();s.focus(true).unwrap();s.frame(100.0).unwrap();assert_eq!(s.game.tick,tick);s.command("resume").unwrap();assert!(s.frame(100.0).unwrap()>0);}
    #[test] fn menu_pause_blocks_virtual_joystick(){let mut s=session();let h=s.game.checksum();s.movement(1,1).unwrap();s.frame(100.0).unwrap();assert_eq!(s.game.checksum(),h);}
    #[test] fn stale_menu_click_and_invalid_pointer_are_rejected(){let mut s=session();let rev=s.revision;s.command("inventory").unwrap();let h=s.game.checksum();assert!(s.choose(0,rev).is_err());assert!(s.pointer(f32::NAN,0.0,false).is_err());assert_eq!(s.game.checksum(),h);}
    #[test] fn time_batching_remains_deterministic(){let mut a=session();let mut b=session();a.command("resume").unwrap();b.command("resume").unwrap();a.frame(100.0).unwrap();for _ in 0..10{b.frame(10.0).unwrap();}assert_eq!(a.game.checksum(),b.game.checksum());}
    #[test] fn suspension_does_not_fast_forward(){let mut s=session();s.command("resume").unwrap();let t=s.game.tick;s.frame(5000.0).unwrap();assert_eq!(s.game.tick,t);assert!(s.ui.paused);}
    #[test] fn every_builtin_scene_uses_real_runtime(){for key in ["dry-fields","river-crossing","river-journey","community-garden","autumn-orders","repair-orders","free-world"]{WebSession::new(42,key).unwrap().game.validate().unwrap();}assert!(WebSession::new(42,"/etc/passwd").is_err());}
    #[test] fn browser_json_escape_is_valid_for_controls(){assert_eq!(quoted("a\"\\\n\t\0"),"\"a\\\"\\\\\\n\\t\\u0000\"");}
    #[test] fn rgba_buffer_is_persistent_and_zero_copy(){
        let mut s=session();
        let before=s.game.checksum();
        let ptr1=s.rgba_ptr();
        assert_eq!(s.rgba_len(),WIDTH*HEIGHT*4);
        assert_eq!(s.width(),WIDTH);
        assert_eq!(s.height(),HEIGHT);
        s.render_rgba();
        let ptr2=s.rgba_ptr();
        assert_eq!(ptr1,ptr2,"RGBA framebuffer pointer should remain stable across renders");
        assert!(s.pixels().chunks_exact(4).all(|px|px[3]==255));
        assert_eq!(s.rgba_ptr(),ptr1);
        assert_eq!(s.game.checksum(),before);
    }
    #[test] fn rolling_action_compaction_prevents_90k_pause_and_preserves_state(){
        let mut s=session();
        s.command("resume").unwrap();
        let tick=s.game.tick;
        for _ in 0..90_005u64 {
            s.game.actions.push(world_runtime::actions::RecordedAction {
                tick,
                sequence: s.game.next_sequence,
                action: Action::Move{dx:0,dy:0},
            });
            s.game.next_sequence+=1;
        }
        assert!(s.game.actions.len()>90_000);
        s.frame(16.0).unwrap();
        assert!(!s.ui.paused,"soft rolling compaction should never force-pause gameplay");
        assert_eq!(s.game.actions.len(),ACTION_RETAIN_WINDOW);
        s.game.validate().unwrap();
        let mut s2=session();
        for _ in 0..85_000 {
            s2.game.actions.push(world_runtime::actions::RecordedAction {
                tick: s2.game.tick,
                sequence: s2.game.next_sequence,
                action: Action::Move{dx:0,dy:0},
            });
            s2.game.next_sequence+=1;
        }
        let h2=s2.game.checksum();
        s2.compact_actions_if_needed();
        assert_eq!(s2.game.actions.len(),ACTION_RETAIN_WINDOW);
        assert_eq!(s2.game.checksum(),h2);
        s2.game.validate().unwrap();
    }
    #[test] fn state_exposes_context_uses_without_mutating_world(){
        let mut s=session();
        s.command("next").unwrap();
        let h=s.game.checksum();
        let json=s.state();
        assert!(json.contains("\"target_uses\":["));
        assert!(json.contains("\"actions_len\":"));
        assert_eq!(s.game.checksum(),h);
    }
}
