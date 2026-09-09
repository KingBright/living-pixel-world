//! Small typed extensions to QuestBook. Promises are not a second task executor.
use std::collections::{BTreeMap, BTreeSet};
use crate::{binary_enum, binary_struct, content::Catalog, types::*, Error, Result};

pub const MAX_CONTRACTS: usize = 256;
pub const MAX_DEMANDS: usize = 256;
pub const MAX_PROMISE_RECEIPTS: usize = 256;
pub const MAX_MARKET_NOTES: usize = 64;
pub const EXTENSION_MINUTES: u64 = 720;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ContractTerms {
    pub delivered: u32,
    pub paid: u64,
    pub accepted_at: Option<u64>,
    pub ended_at: Option<u64>,
    pub extended: bool,
    /// Contact is not the owner of the escrow: the settlement remains the buyer.
    pub contact: Option<u64>,
    pub demand: Option<u64>,
    pub duration_minutes: Option<u64>,
    /// Original releases did not record acceptance/outcome dates. Do not invent them.
    pub legacy: bool,
}
binary_struct!(ContractTerms { delivered, paid, accepted_at, ended_at, extended, contact, demand, duration_minutes, legacy });

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NeedKind { Provision, Material }
binary_enum!(NeedKind { Provision = 0, Material = 1 });
impl NeedKind {
    pub fn key(self) -> &'static str { match self { Self::Provision => "provision", Self::Material => "material" } }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemandRule {
    pub key: String, pub kind: NeedKind, pub item: ItemId,
    pub base_stock: u32, pub per_person_permille: u32, pub max_order: u32,
    pub duration_minutes: u64, pub premium_permille: u32,
    pub title: String, pub title_zh: String,
}
binary_struct!(DemandRule { key, kind, item, base_stock, per_person_permille, max_order, duration_minutes, premium_permille, title, title_zh });
impl DemandRule {
    pub fn builtin(catalog: &Catalog) -> Result<Vec<Self>> {
        Self::parse(include_str!("../../../assets/needs/local-needs.tsv"), catalog)
    }
    pub fn parse(source: &str, catalog: &Catalog) -> Result<Vec<Self>> {
        if source.len() > 65536 { return Err(Error::invalid("demand configuration exceeds 64 KiB")); }
        let mut rules = Vec::new();
        for (line, text) in source.lines().enumerate() {
            let text = text.trim();
            if text.is_empty() || text.starts_with('#') { continue; }
            let row: Vec<_> = text.split('\t').collect();
            if row.len() != 10 { return Err(Error::invalid(format!("demand row {} needs ten fields", line + 1))); }
            let kind = match row[1] { "provision" => NeedKind::Provision, "material" => NeedKind::Material,
                _ => return Err(Error::invalid("unknown demand kind")) };
            let n = |s: &str| s.parse::<u32>().map_err(|_| Error::invalid("invalid demand number"));
            rules.push(Self { key: row[0].into(), kind, item: catalog.item_id(row[2])?,
                base_stock: n(row[3])?, per_person_permille: n(row[4])?, max_order: n(row[5])?,
                duration_minutes: u64::from(n(row[6])?), premium_permille: n(row[7])?,
                title: row[8].into(), title_zh: row[9].into() });
        }
        Self::validate_all(&rules, catalog)?;
        Ok(rules)
    }
    pub fn validate_all(rules: &[Self], catalog: &Catalog) -> Result<()> {
        if rules.is_empty() || rules.len() > 16 { return Err(Error::invalid("demand rules must contain 1..=16 records")); }
        let mut keys = BTreeSet::new(); let mut items = BTreeSet::new();
        for r in rules {
            if r.key.is_empty() || r.key.len() > 64 || !r.key.chars().all(|c| c.is_ascii_lowercase() || c == '-')
                || !keys.insert(&r.key) || !items.insert(r.item) || r.item as usize >= catalog.items.len()
                || r.base_stock > 1000 || r.per_person_permille > 10000 || r.max_order == 0 || r.max_order > 100
                || r.duration_minutes == 0 || r.duration_minutes > 7 * MINUTES_PER_DAY
                || !(1000..=3000).contains(&r.premium_permille) || r.title.is_empty() || r.title.len() > 128
                || r.title_zh.is_empty() || r.title_zh.len() > 256 {
                return Err(Error::invalid("invalid/duplicate demand rule"));
            }
        }
        Ok(())
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Demand {
    pub id: u64, pub town: usize, pub item: ItemId, pub kind: NeedKind,
    pub desired: u32, pub stock: u32, pub inbound: u32, pub promised: u32,
    pub uncovered: u32, pub observed_minute: u64, pub next_notice_minute: u64,
}
binary_struct!(Demand { id, town, item, kind, desired, stock, inbound, promised, uncovered, observed_minute, next_notice_minute });

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromiseEvent { Accepted, Delivery, Completed, Cancelled, Expired, Extended }
binary_enum!(PromiseEvent { Accepted = 0, Delivery = 1, Completed = 2, Cancelled = 3, Expired = 4, Extended = 5 });
impl PromiseEvent {
    pub fn key(self) -> &'static str { match self {
        Self::Accepted => "accepted", Self::Delivery => "delivery", Self::Completed => "completed",
        Self::Cancelled => "cancelled", Self::Expired => "expired", Self::Extended => "extended",
    }}
    pub fn label(self, zh: bool) -> &'static str {
        if !zh { return self.key(); }
        match self { Self::Accepted => "已承诺", Self::Delivery => "部分交付", Self::Completed => "已履约",
            Self::Cancelled => "主动取消", Self::Expired => "逾期结束", Self::Extended => "协商延期" }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromiseReceipt {
    pub sequence: u64, pub contract: u64, pub town: usize, pub contact: Option<u64>,
    pub minute: u64, pub event: PromiseEvent, pub item: ItemId,
    pub delivered: u32, pub quantity: u32, pub paid: u64, pub title: String,
}
binary_struct!(PromiseReceipt { sequence, contract, town, contact, minute, event, item, delivered, quantity, paid, title });
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LocalStanding {
    pub reliability: i16, pub completed: u64, pub cancelled: u64, pub expired: u64,
    pub reward_day: u64, pub reward_today: u16,
}
binary_struct!(LocalStanding { reliability, completed, cancelled, expired, reward_day, reward_today });
impl LocalStanding {
    /// Positive trust has a daily cap; splitting deliveries never awards extra trust.
    pub fn observe(&mut self, event: PromiseEvent, delivered: u32, minute: u64) -> i16 {
        let day = minute / MINUTES_PER_DAY;
        if day != self.reward_day { self.reward_day = day; self.reward_today = 0; }
        let change = match event {
            PromiseEvent::Completed => {
                self.completed = self.completed.saturating_add(1);
                let n = 8.min(16u16.saturating_sub(self.reward_today)); self.reward_today += n; n as i16
            }
            PromiseEvent::Cancelled => {
                self.cancelled = self.cancelled.saturating_add(1); if delivered > 0 { -2 } else { -4 }
            }
            PromiseEvent::Expired => { self.expired = self.expired.saturating_add(1); -10 }
            _ => 0,
        };
        self.reliability = (self.reliability + change).clamp(-100, 100);
        change
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarketNote {
    pub town: usize, pub item: ItemId, pub source: Option<u64>, pub minute: u64,
    pub stock: u32, pub price: u32,
}
binary_struct!(MarketNote { town, item, source, minute, stock, price });
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LocalLife {
    pub rules: Vec<DemandRule>, pub demands: BTreeMap<u64, Demand>,
    pub standing: BTreeMap<usize, LocalStanding>, pub receipts: Vec<PromiseReceipt>,
    pub notes: Vec<MarketNote>, pub next_receipt: u64, pub last_refresh: Option<u64>,
}
binary_struct!(LocalLife { rules, demands, standing, receipts, notes, next_receipt, last_refresh });
impl LocalLife {
    pub fn new(catalog: &Catalog) -> Result<Self> { Ok(Self { rules: DemandRule::builtin(catalog)?, ..Self::default() }) }
    pub fn can_record(&self, count: usize) -> Result<()> {
        self.next_receipt.checked_add(count as u64).ok_or_else(|| Error::invalid("promise receipt identity exhausted"))?;
        Ok(())
    }
    pub fn note(&mut self, note: MarketNote) {
        self.notes.retain(|n| n.town != note.town || n.item != note.item);
        self.notes.push(note);
        if self.notes.len() > MAX_MARKET_NOTES { self.notes.remove(0); }
    }
}

/// Compute payment from cumulative delivered quantity, not rounded individual instalments.
pub fn cumulative_payment(total: u64, quantity: u32, delivered: u32) -> Result<u64> {
    if quantity == 0 || delivered > quantity { return Err(Error::invalid("invalid delivered quantity")); }
    Ok((u128::from(total) * u128::from(delivered) / u128::from(quantity)) as u64)
}
