//! Shared work-order state. No scenario names, renderer, wall clock or scripting runtime.
use std::collections::BTreeMap;
use crate::{actions::BuildKind, codec::{Binary, Reader}, types::*, Error, Result};

pub const MAX_ORDERS: usize = 4096;
pub const MAX_OPEN_ORDERS: usize = 64;
pub const MAX_RECEIPTS: usize = 512;
pub const WAGE_TICKS: u32 = TICKS_PER_MINUTE as u32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkSpec {
    RepairRoad { road: u64 },
    Construct { kind: BuildKind, at: Pos },
    Irrigation { at: Pos },
}
impl Binary for WorkSpec {
    fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Self::RepairRoad { road } => { 0u8.encode(out); road.encode(out); }
            Self::Construct { kind, at } => { 1u8.encode(out); kind.encode(out); at.encode(out); }
            Self::Irrigation { at } => { 2u8.encode(out); at.encode(out); }
        }
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(match u8::decode(r)? {
            0 => Self::RepairRoad { road: u64::decode(r)? },
            1 => Self::Construct { kind: BuildKind::decode(r)?, at: Pos::decode(r)? },
            2 => Self::Irrigation { at: Pos::decode(r)? },
            _ => return Err(Error::invalid("unknown work target tag")),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkStatus { Ready, Paused, Completed, Cancelled }
crate::binary_enum!(WorkStatus { Ready=0, Paused=1, Completed=2, Cancelled=3 });
impl WorkStatus {
    pub fn terminal(self) -> bool { matches!(self, Self::Completed | Self::Cancelled) }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockCode {
    InvalidTarget, OutOfReach, MissingMaterial, BusyTarget, SiteOccupied, AlreadyDone,
    Budget, NoWorker, WorkerUnavailable, UnsafeSite, PlayerBusy, WageCapacity,
}
crate::binary_enum!(BlockCode {
    InvalidTarget=0, OutOfReach=1, MissingMaterial=2, BusyTarget=3, SiteOccupied=4,
    AlreadyDone=5, Budget=6, NoWorker=7, WorkerUnavailable=8, UnsafeSite=9,
    PlayerBusy=10, WageCapacity=11
});

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkIssue { pub code: BlockCode, pub message: String, pub item: Option<ItemId>, pub missing: u32 }
impl WorkIssue {
    pub fn new(code: BlockCode, message: impl Into<String>) -> Self {
        Self { code, message: message.into(), item: None, missing: 0 }
    }
}

/// Read-only affordance. This is a preview, not a capability token: submit always rechecks it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkPreview {
    pub observed_tick: u64, pub spec: WorkSpec, pub at: Pos, pub title: String,
    pub cost: Inventory, pub labor_ticks: u32, pub issues: Vec<WorkIssue>,
}
impl WorkPreview { pub fn allowed(&self) -> bool { self.issues.is_empty() } }

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkOrder {
    pub id: u64, pub spec: WorkSpec, pub at: Pos, pub title: String,
    pub cost: Inventory, pub reserved: Inventory, pub labor_ticks: u32, pub progress_ticks: u32,
    pub status: WorkStatus, pub created_tick: u64, pub ended_tick: Option<u64>,
    /// None means manual player labor, not an invisible automatically productive worker.
    pub hired_npc: Option<EntityId>, pub hire_ticks: u32, pub wage_escrow: u64,
    pub wage_paid: u64, pub last_block: Option<BlockCode>, pub result_id: Option<u64>,
}
crate::binary_struct!(WorkOrder {
    id,spec,at,title,cost,reserved,labor_ticks,progress_ticks,status,created_tick,ended_tick,
    hired_npc,hire_ticks,wage_escrow,wage_paid,last_block,result_id
});
impl WorkOrder {
    pub fn remaining_ticks(&self) -> u32 { self.labor_ticks.saturating_sub(self.progress_ticks) }
    pub fn refundable(&self) -> bool { !self.reserved.stacks.is_empty() || self.wage_escrow != 0 }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReceiptKind { Started, Paused, Resumed, Hired, Released, Completed, Cancelled, Refunded }
crate::binary_enum!(ReceiptKind { Started=0, Paused=1, Resumed=2, Hired=3, Released=4, Completed=5, Cancelled=6, Refunded=7 });
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkReceipt { pub sequence: u64, pub tick: u64, pub job: u64, pub kind: ReceiptKind, pub amount: u64 }
crate::binary_struct!(WorkReceipt { sequence,tick,job,kind,amount });

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkBoard {
    pub orders: BTreeMap<u64, WorkOrder>, pub player_active: Option<u64>,
    pub receipts: Vec<WorkReceipt>, pub next_receipt: u64,
}
crate::binary_struct!(WorkBoard { orders,player_active,receipts,next_receipt });
impl WorkBoard {
    pub fn escrow_coins(&self) -> u64 { self.orders.values().map(|j| j.wage_escrow).sum() }
    pub fn open_count(&self) -> usize { self.orders.values().filter(|j| !j.status.terminal()).count() }
    pub fn has_worker(&self, npc: EntityId) -> bool {
        self.orders.values().any(|j| !j.status.terminal() && j.hired_npc == Some(npc))
    }
    pub fn receipt(&mut self, tick: u64, job: u64, kind: ReceiptKind, amount: u64) {
        self.receipts.push(WorkReceipt { sequence: self.next_receipt, tick, job, kind, amount });
        self.next_receipt += 1;
        if self.receipts.len() > MAX_RECEIPTS { self.receipts.remove(0); }
    }
}
