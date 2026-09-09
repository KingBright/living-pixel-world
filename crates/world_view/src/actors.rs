//! Presentation-only actor sampling and a shared layered pixel-body recipe.
//! Distance, not NPC intent or render FPS, drives gait. The cache is disposable.
use std::collections::BTreeMap;
use world_runtime::{activity::{ActivityKind,ActivitySnapshot,ActorRef,HeldProp}, Position};
use crate::{Frame,INK,shade};
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum Facing { South, North, East, West }
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub struct Pose {
    pub kind:ActivityKind,pub facing:Facing,pub moving:bool,pub foot:i32,pub gesture:i32,
    pub breathing:i32,pub blink:bool,pub held:HeldProp,pub child:bool,pub appearance:u64,pub player:bool,
}
#[derive(Debug,Clone)]
struct Sample {position:Position,tick:u64,phase:u64,kind:ActivityKind,kind_since:u64,facing:Facing,pose:Pose}
#[derive(Debug,Clone,Default)]
pub struct ActorAnimator {samples:BTreeMap<ActorRef,Sample>,last_tick:Option<u64>}
impl ActorAnimator {
    pub fn clear(&mut self){self.samples.clear();self.last_tick=None;}
    pub fn len(&self)->usize{self.samples.len()}
    pub fn is_empty(&self)->bool{self.samples.is_empty()}
    pub fn sample(&mut self,state:&ActivitySnapshot,tick:u64)->Pose {
        if self.last_tick.is_some_and(|old|tick<old){self.clear();}self.last_tick=Some(tick);
        if !self.samples.contains_key(&state.actor)&&self.samples.len()>=256 {
            if let Some(key)=self.samples.iter().min_by_key(|(k,v)|(v.tick,**k)).map(|(k,_)|*k){self.samples.remove(&key);}
        }
        let facing=if state.facing.y<0{Facing::North}else if state.facing.y>0{Facing::South}else if state.facing.x<0{Facing::West}else if state.facing.x>0{Facing::East}else{Facing::South};
        let initial=Pose{kind:state.kind,facing,moving:false,foot:0,gesture:0,breathing:0,blink:false,held:state.held,child:state.child,appearance:state.appearance,player:state.actor==ActorRef::Player};
        let old=self.samples.entry(state.actor).or_insert(Sample{position:state.position,tick,phase:0,kind:state.kind,kind_since:tick,facing,pose:initial});
        let dx=i64::from(state.position.x)-i64::from(old.position.x);let dy=i64::from(state.position.y)-i64::from(old.position.y);
        let distance=dx.unsigned_abs().max(dy.unsigned_abs());
        let dt=tick.saturating_sub(old.tick);
        if old.kind!=state.kind{old.kind=state.kind;old.kind_since=tick;}
        let displaced=dt>0&&dt<=120&&distance>0&&distance<=2048;
        // Multiple redraws of one tick keep the exact pose, including a previously observed gait.
        let moving=if tick==old.tick{old.pose.moving}else{displaced};
        if displaced {
            old.phase=(old.phase+distance)%1024;
            old.facing=if dx.abs()>dy.abs(){if dx<0{Facing::West}else{Facing::East}}else if dy<0{Facing::North}else{Facing::South};
        }else if !moving&&(state.facing.x!=0||state.facing.y!=0){
            // A repeated moving sample keeps its displacement-derived facing.
            // Stationary actors may still turn without advancing the simulation.
            old.facing=facing;
        }
        let cycle=[0,2,3,2,0,-2,-3,-2];
        let foot=if moving{cycle[(old.phase/128) as usize]}else{0};
        let gesture=match state.kind {
            ActivityKind::Working|ActivityKind::Gathering=>[0,2,5,8,5,2][((tick-old.kind_since)/6%6) as usize],
            ActivityKind::Talking=>[0,1,3,1][((tick-old.kind_since)/16%4) as usize],
            ActivityKind::Attacking=>[0,4,8,4][((tick-old.kind_since)/4%4) as usize],_=>0,
        };
        let pose=Pose{kind:state.kind,facing:old.facing,moving,foot,gesture,breathing:if moving{0}else{(tick/60%2) as i32},
            blink:tick.wrapping_add(state.appearance%181)%211<4,held:state.held,child:state.child,appearance:state.appearance,player:state.actor==ActorRef::Player};
        old.position=state.position;old.tick=tick;old.pose=pose;pose
    }
}
struct Body<'a>{f:&'a mut Frame,x:i32,y:i32,scale:i32}
impl Body<'_>{
    fn r(&mut self,x:i32,y:i32,w:i32,h:i32,c:u32){self.f.rect(self.x+x*self.scale/4,self.y+y*self.scale/4,(w*self.scale/4).max(1),(h*self.scale/4).max(1),c);}
}
pub(crate) fn draw(frame:&mut Frame,x:i32,y:i32,p:Pose){
    let n=sim_core::splitmix64(p.appearance);
    let shirt=if p.player{0x617da1}else{[0x997963,0x768558,0x648b88,0x9c7889,0xae9760][n as usize%5]};
    let skin=[0xd5b08a,0xbb926d,0x916c53][(n>>8) as usize%3];
    let hair=[0x51453b,0x8c6746,0x383a39,0xaaa394][(n>>12) as usize%4];
    frame.ellipse(x,y+1,if p.child{9}else{12},4,0x405143);
    let mut b=Body{f:frame,x,y,scale:if p.child{3}else{4}};
    if matches!(p.kind,ActivityKind::Resting|ActivityKind::Incapacitated) {
        b.r(-17,-9,25,9,shade(shirt,850));b.r(-18,-10,7,5,0x454953);b.r(7,-14,12,11,skin);
        b.r(9,-16,12,5,hair);b.r(13,-8,3,1,INK);
        if p.kind==ActivityKind::Resting{b.f.text(x+18,y-28,"Z",0xd9dfcf,1);}return;
    }
    let lean=if p.kind==ActivityKind::Dodging{5}else{0};
    let by=p.breathing+if p.kind==ActivityKind::Dodging{5}else{0};
    let side=matches!(p.facing,Facing::East|Facing::West);
    let hand=if p.facing==Facing::West{-1}else{1};
    let swing=if p.moving{p.foot}else{p.gesture};
    // Back limb, segmented torso and nearer limb share the same pose recipe for every actor.
    b.r(-7,-14+p.foot,6,12-p.foot.min(0),0x494c56);b.r(2,-14-p.foot,6,12+p.foot.max(0),0x545863);
    b.r(-8,-3+p.foot,8,4,0x383d43);b.r(2,-3-p.foot,8,4,0x383d43);
    let tw=if side{17}else{22};
    b.r(-tw/2+lean,-32+by,tw,20,shade(shirt,820));b.r(-tw/2+2+lean,-31+by,tw-4,16,shirt);
    b.r(-tw/2+4+lean,-30+by,3,14,shade(shirt,1120));b.r(-10+lean,-14+by,20,3,0x594b3a);
    b.r(-14+lean,-28+by+swing,5,11,shade(shirt,950));b.r(-14+lean,-18+by+swing,5,5,skin);
    b.r(9+lean,-28+by-swing,5,11,shade(shirt,1060));b.r(9+lean,-18+by-swing,5,5,skin);
    // Head silhouette stays covered on north/back and both side views.
    b.r(-8+lean,-45+by,16,15,skin);b.r(-9+lean,-46+by,18,7,hair);b.r(-7+lean,-48+by,14,3,hair);
    b.r(-5+lean,-47+by,6,2,shade(hair,1200));
    match p.facing {
        Facing::North=>{b.r(-9+lean,-42+by,18,9,hair);b.r(-7+lean,-33+by,14,2,shade(hair,850));b.r(-3+lean,-31+by,6,2,skin);}
        Facing::South=>{b.r(-9+lean,-40+by,3,7,hair);b.r(6+lean,-40+by,3,7,hair);b.r(-5+lean,-40+by,10,2,shade(hair,950));
            b.r(-5+lean,-36+by,2,if p.blink{1}else{2},INK);b.r(3+lean,-36+by,2,if p.blink{1}else{2},INK);b.r(-1+lean,-31+by,3,1,0x956c55);}
        Facing::East|Facing::West=>{let face=if hand>0{5}else{-8};b.r(-hand*6+lean,-41+by,4,10,hair);b.r(face+lean,-36+by,3,if p.blink{1}else{2},INK);b.r(hand*8+lean,-35+by,2,3,skin);}
    }
    if p.player {b.r(-11+lean,-28+by,6,12,0xae9066);b.r(-10+lean,-31+by,20,3,0xc0b998);}
    match p.held {
        HeldProp::None=>{},
        HeldProp::Tool=>{let px=hand*15+lean;b.r(px,-24+by-swing,2,20,0xad8c59);b.r(px-4,-25+by-swing,9,4,0xc3c7bc);},
        HeldProp::Parcel=>{b.r(-10+lean,-25+by,20,13,0xb09262);b.r(-10+lean,-22+by,20,2,0x795d3d);b.r(-2+lean,-25+by,3,13,0xd2b985);},
        HeldProp::Book=>{b.r(-9+lean,-25+by,18,10,0xd0c9a5);b.r(-1+lean,-25+by,2,10,0x746a52);},
        HeldProp::Food=>{b.r(4+lean,-30+by,6,5,0xcc9d5c);},
    }
    if p.kind==ActivityKind::Talking{b.f.rect(x+18,y-49,13,9,0xe1ddc4);b.f.rect(x+19,y-41,3,4,0xe1ddc4);}
    if p.kind==ActivityKind::Waiting{b.f.text(x+14,y-49,"...",0xd8b771,1);}
    if matches!(p.kind,ActivityKind::Sheltering|ActivityKind::Fleeing){b.f.text(x+16,y-49,"!",0xe2ae78,1);}
}
