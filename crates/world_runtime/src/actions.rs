//! Authoritative command protocol, shared by native input, scripts and replay.
use crate::{codec::{Binary,Reader},types::*,Error,Result};

#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum BuildKind {Campfire,Gate,Bridge,Wall,Farm,Well,Chest}
crate::binary_enum!(BuildKind {Campfire=0,Gate=1,Bridge=2,Wall=3,Farm=4,Well=5,Chest=6});
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum Action {
    Approach {target:crate::targets::TargetRef,arrival:crate::autonomy::Arrival},
    StopApproach,
    RentWorkshop {building:u64,days:u8},
    LeaveWorkshop {building:u64},
    WorkshopTransfer {building:u64,item:ItemId,quantity:u32,mode:u8},
    WorkshopTool {building:u64,install:bool},
    StartProduction {building:u64,recipe:u16,batches:u32,worker:crate::activity::ActorRef},
    PauseProduction {id:u64,paused:bool},
    CancelProduction {id:u64},
    ClaimProduction {id:u64},
    StartWork {spec:crate::work::WorkSpec}, PauseWork {id:u64}, ResumeWork {id:u64},
    CancelWork {id:u64}, RefundWork {id:u64}, HireWork {id:u64,npc:u64}, ReleaseWork {id:u64},
    ToggleIrrigation {id:u64},
    Move {dx:i8,dy:i8}, Gather {at:Pos,item:Option<ItemId>,quantity:u32},
    Craft {recipe:u16,batches:u32},CancelCraft {slot:u16}, Buy {town:u16,item:ItemId,quantity:u32},Sell {town:u16,item:ItemId,quantity:u32},
    Eat {item:ItemId},Equip {item:ItemId},Attack,Dodge,Fire {target:Pos},
    Build {kind:BuildKind,at:Pos},ToggleGate {id:u64},RepairRoad {road:u16},CleanWater {at:Pos},
    Accept {contract:u64},Claim {contract:u64},Abandon {contract:u64},
    Deposit {chest:u64,item:ItemId,quantity:u32},Withdraw {chest:u64,item:ItemId,quantity:u32},
    Loot {id:u64},Rest {sleeping:bool},Respawn,Ignite {at:Pos},
    Pour {at:Pos,litres:u32},Rain {millimetres:u16},Teleport {at:Pos},EditHeight {at:Pos,elevation_dm:i16},
    Talk {npc:u64,topic:crate::civic::Topic},Give {npc:u64,item:ItemId,quantity:u32},
    Register {town:u16},JoinFaction {faction:u8},StandForElection,Vote {candidate:u64},
    SetTax {permille:u16},SetPolicy {policy:crate::civic::Policy,enabled:bool},Donate {town:u16,coins:u64},
    UseItem {item:ItemId,at:Pos},Plant {species:SpeciesId,at:Pos},RepairEquipment,Survey {at:Pos},
}
impl Binary for Action {
    fn encode(&self,out:&mut Vec<u8>) {
        macro_rules! fields {($tag:expr,$($v:expr),*)=>{{$tag.encode(out);$($v.encode(out);)*}};}
        match self {
            Self::Approach{target,arrival}=>fields!(49u8,target,arrival),
            Self::StopApproach=>50u8.encode(out),
            Self::RentWorkshop{building,days}=>fields!(51u8,building,days),
            Self::LeaveWorkshop{building}=>fields!(52u8,building),
            Self::WorkshopTransfer{building,item,quantity,mode}=>fields!(53u8,building,item,quantity,mode),
            Self::WorkshopTool{building,install}=>fields!(54u8,building,install),
            Self::StartProduction{building,recipe,batches,worker}=>fields!(55u8,building,recipe,batches,worker),
            Self::PauseProduction{id,paused}=>fields!(56u8,id,paused),
            Self::CancelProduction{id}=>fields!(57u8,id),
            Self::ClaimProduction{id}=>fields!(58u8,id),
            Self::StartWork{spec}=>fields!(41u8,spec),Self::PauseWork{id}=>fields!(42u8,id),
            Self::ResumeWork{id}=>fields!(43u8,id),Self::CancelWork{id}=>fields!(44u8,id),
            Self::RefundWork{id}=>fields!(45u8,id),Self::HireWork{id,npc}=>fields!(46u8,id,npc),
            Self::ReleaseWork{id}=>fields!(47u8,id),Self::ToggleIrrigation{id}=>fields!(48u8,id),
            Self::Move{dx,dy}=>fields!(0u8,dx,dy),Self::Gather{at,item,quantity}=>fields!(1u8,at,item,quantity),
            Self::Craft{recipe,batches}=>fields!(2u8,recipe,batches),Self::CancelCraft{slot}=>fields!(3u8,slot),
            Self::Buy{town,item,quantity}=>fields!(4u8,town,item,quantity),Self::Sell{town,item,quantity}=>fields!(5u8,town,item,quantity),
            Self::Eat{item}=>fields!(6u8,item),Self::Equip{item}=>fields!(7u8,item),Self::Attack=>8u8.encode(out),Self::Dodge=>9u8.encode(out),
            Self::Fire{target}=>fields!(10u8,target),Self::Build{kind,at}=>fields!(11u8,kind,at),Self::ToggleGate{id}=>fields!(12u8,id),
            Self::RepairRoad{road}=>fields!(13u8,road),Self::CleanWater{at}=>fields!(14u8,at),Self::Accept{contract}=>fields!(15u8,contract),
            Self::Claim{contract}=>fields!(16u8,contract),Self::Abandon{contract}=>fields!(17u8,contract),
            Self::Deposit{chest,item,quantity}=>fields!(18u8,chest,item,quantity),Self::Withdraw{chest,item,quantity}=>fields!(19u8,chest,item,quantity),
            Self::Loot{id}=>fields!(20u8,id),Self::Rest{sleeping}=>fields!(21u8,sleeping),Self::Respawn=>22u8.encode(out),
            Self::Ignite{at}=>fields!(23u8,at),Self::Pour{at,litres}=>fields!(24u8,at,litres),Self::Rain{millimetres}=>fields!(25u8,millimetres),
            Self::Teleport{at}=>fields!(26u8,at),Self::EditHeight{at,elevation_dm}=>fields!(27u8,at,elevation_dm),
            Self::Talk{npc,topic}=>fields!(28u8,npc,topic),Self::Give{npc,item,quantity}=>fields!(29u8,npc,item,quantity),
            Self::Register{town}=>fields!(30u8,town),Self::JoinFaction{faction}=>fields!(31u8,faction),Self::StandForElection=>32u8.encode(out),
            Self::Vote{candidate}=>fields!(33u8,candidate),Self::SetTax{permille}=>fields!(34u8,permille),
            Self::SetPolicy{policy,enabled}=>fields!(35u8,policy,enabled),Self::Donate{town,coins}=>fields!(36u8,town,coins),
            Self::UseItem{item,at}=>fields!(37u8,item,at),Self::Plant{species,at}=>fields!(38u8,species,at),
            Self::RepairEquipment=>39u8.encode(out),Self::Survey{at}=>fields!(40u8,at),
        }
    }
    fn decode(r:&mut Reader<'_>)->Result<Self> {
        Ok(match u8::decode(r)? {
            49=>Self::Approach{target:crate::targets::TargetRef::decode(r)?,arrival:crate::autonomy::Arrival::decode(r)?},
            50=>Self::StopApproach,
            51=>Self::RentWorkshop{building:u64::decode(r)?,days:u8::decode(r)?},
            52=>Self::LeaveWorkshop{building:u64::decode(r)?},
            53=>Self::WorkshopTransfer{building:u64::decode(r)?,item:ItemId::decode(r)?,quantity:u32::decode(r)?,mode:u8::decode(r)?},
            54=>Self::WorkshopTool{building:u64::decode(r)?,install:bool::decode(r)?},
            55=>Self::StartProduction{building:u64::decode(r)?,recipe:u16::decode(r)?,batches:u32::decode(r)?,worker:crate::activity::ActorRef::decode(r)?},
            56=>Self::PauseProduction{id:u64::decode(r)?,paused:bool::decode(r)?},
            57=>Self::CancelProduction{id:u64::decode(r)?},
            58=>Self::ClaimProduction{id:u64::decode(r)?},
            41=>Self::StartWork{spec:crate::work::WorkSpec::decode(r)?},42=>Self::PauseWork{id:u64::decode(r)?},
            43=>Self::ResumeWork{id:u64::decode(r)?},44=>Self::CancelWork{id:u64::decode(r)?},45=>Self::RefundWork{id:u64::decode(r)?},
            46=>Self::HireWork{id:u64::decode(r)?,npc:u64::decode(r)?},47=>Self::ReleaseWork{id:u64::decode(r)?},48=>Self::ToggleIrrigation{id:u64::decode(r)?},
            0=>Self::Move{dx:i8::decode(r)?,dy:i8::decode(r)?},1=>Self::Gather{at:Pos::decode(r)?,item:Option::decode(r)?,quantity:u32::decode(r)?},
            2=>Self::Craft{recipe:u16::decode(r)?,batches:u32::decode(r)?},3=>Self::CancelCraft{slot:u16::decode(r)?},
            4=>Self::Buy{town:u16::decode(r)?,item:u16::decode(r)?,quantity:u32::decode(r)?},5=>Self::Sell{town:u16::decode(r)?,item:u16::decode(r)?,quantity:u32::decode(r)?},
            6=>Self::Eat{item:u16::decode(r)?},7=>Self::Equip{item:u16::decode(r)?},8=>Self::Attack,9=>Self::Dodge,10=>Self::Fire{target:Pos::decode(r)?},
            11=>Self::Build{kind:BuildKind::decode(r)?,at:Pos::decode(r)?},12=>Self::ToggleGate{id:u64::decode(r)?},13=>Self::RepairRoad{road:u16::decode(r)?},14=>Self::CleanWater{at:Pos::decode(r)?},
            15=>Self::Accept{contract:u64::decode(r)?},16=>Self::Claim{contract:u64::decode(r)?},17=>Self::Abandon{contract:u64::decode(r)?},
            18=>Self::Deposit{chest:u64::decode(r)?,item:u16::decode(r)?,quantity:u32::decode(r)?},19=>Self::Withdraw{chest:u64::decode(r)?,item:u16::decode(r)?,quantity:u32::decode(r)?},
            20=>Self::Loot{id:u64::decode(r)?},21=>Self::Rest{sleeping:bool::decode(r)?},22=>Self::Respawn,23=>Self::Ignite{at:Pos::decode(r)?},
            24=>Self::Pour{at:Pos::decode(r)?,litres:u32::decode(r)?},25=>Self::Rain{millimetres:u16::decode(r)?},26=>Self::Teleport{at:Pos::decode(r)?},27=>Self::EditHeight{at:Pos::decode(r)?,elevation_dm:i16::decode(r)?},
            28=>Self::Talk{npc:u64::decode(r)?,topic:crate::civic::Topic::decode(r)?},
            29=>Self::Give{npc:u64::decode(r)?,item:u16::decode(r)?,quantity:u32::decode(r)?},
            30=>Self::Register{town:u16::decode(r)?},31=>Self::JoinFaction{faction:u8::decode(r)?},32=>Self::StandForElection,
            33=>Self::Vote{candidate:u64::decode(r)?},34=>Self::SetTax{permille:u16::decode(r)?},
            35=>Self::SetPolicy{policy:crate::civic::Policy::decode(r)?,enabled:bool::decode(r)?},
            36=>Self::Donate{town:u16::decode(r)?,coins:u64::decode(r)?},37=>Self::UseItem{item:u16::decode(r)?,at:Pos::decode(r)?},
            38=>Self::Plant{species:u16::decode(r)?,at:Pos::decode(r)?},39=>Self::RepairEquipment,40=>Self::Survey{at:Pos::decode(r)?},
            _=>return Err(Error::invalid("unknown command tag")),
        })
    }
}
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct RecordedAction {pub tick:u64,pub sequence:u64,pub action:Action}
crate::binary_struct!(RecordedAction {tick,sequence,action});
