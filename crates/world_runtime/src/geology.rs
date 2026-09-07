//! Finite, typed deposits. Sampling and extraction use the same stored reserve.
//! These are game geology rules, not a quantitative model of real ore formation.
use crate::{binary_enum, binary_struct, types::{roll, Habitat}, Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Mineral { Stone, Clay, Sand, Salt, Iron, Copper, Tin, Coal }
binary_enum!(Mineral { Stone=0, Clay=1, Sand=2, Salt=3, Iron=4, Copper=5, Tin=6, Coal=7 });
impl Mineral {
    pub fn from_item(key: &str) -> Option<Self> {
        Some(match key {
            "stone" => Self::Stone, "clay" => Self::Clay, "sand" => Self::Sand,
            "salt" => Self::Salt, "iron_ore" => Self::Iron, "copper_ore" => Self::Copper,
            "tin_ore" => Self::Tin, "coal" => Self::Coal, _ => return None,
        })
    }
    pub fn item_key(self) -> &'static str {
        match self {
            Self::Stone => "stone", Self::Clay => "clay", Self::Sand => "sand",
            Self::Salt => "salt", Self::Iron => "iron_ore", Self::Copper => "copper_ore",
            Self::Tin => "tin_ore", Self::Coal => "coal",
        }
    }
    pub fn needs_pickaxe(self) -> bool {
        matches!(self, Self::Iron | Self::Copper | Self::Tin | Self::Coal)
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rock { Sedimentary, Igneous, Metamorphic }
binary_enum!(Rock { Sedimentary=0, Igneous=1, Metamorphic=2 });
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deposit {
    pub mineral: Mineral,
    pub initial_g: u64,
    pub remaining_g: u64,
    pub extracted_g: u64,
}
binary_struct!(Deposit { mineral, initial_g, remaining_g, extracted_g });
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Strata { pub rock: Rock, pub deposits: Vec<Deposit> }
binary_struct!(Strata { rock, deposits });
impl Strata {
    pub fn generate(seed: u64, x: usize, y: usize, habitat: Habitat) -> Self {
        // Shared 256 m parent formations create contiguous deposits across chunk seams.
        let formation = ((x as u64 / 4) << 32) | (y as u64 / 4);
        let rock = match roll(seed, 710, 0, formation, 0, 3) {
            0 => Rock::Sedimentary, 1 => Rock::Igneous, _ => Rock::Metamorphic,
        };
        let cell = ((x as u64) << 32) | y as u64;
        let mut kinds = vec![Mineral::Stone];
        if matches!(habitat, Habitat::Wetland | Habitat::Grassland | Habitat::Forest) {
            kinds.push(Mineral::Clay);
        }
        if matches!(habitat, Habitat::Ocean | Habitat::Desert | Habitat::Wetland) {
            kinds.push(Mineral::Sand);
        }
        if habitat == Habitat::Ocean || (habitat == Habitat::Desert && formation % 3 == 0) {
            kinds.push(Mineral::Salt);
        }
        match rock {
            Rock::Sedimentary => kinds.push(Mineral::Coal),
            Rock::Igneous => { kinds.push(Mineral::Copper); kinds.push(Mineral::Tin); }
            Rock::Metamorphic => kinds.push(Mineral::Iron),
        }
        // Iron-bearing secondary seams are separate reserves, not alternative names for stone.
        if rock != Rock::Metamorphic && roll(seed, 711, 0, formation, 0, 4) == 0 {
            kinds.push(Mineral::Iron);
        }
        kinds.sort(); kinds.dedup();
        let deposits = kinds.into_iter().map(|mineral| {
            let initial_g = if mineral == Mineral::Stone { 200_000_000 } else { 4_000_000 }
                + roll(seed, 712, 0, cell, mineral as u64, 30_000_000);
            Deposit { mineral, initial_g, remaining_g: initial_g, extracted_g: 0 }
        }).collect();
        Self { rock, deposits }
    }
    pub fn available(&self, mineral: Mineral) -> u64 {
        self.deposits.iter().find(|d| d.mineral == mineral).map_or(0, |d| d.remaining_g)
    }
    /// A failed extraction changes nothing. One mineral can never consume another's stock.
    pub fn extract(&mut self, mineral: Mineral, grams: u64) -> Result<()> {
        if grams == 0 { return Err(Error::invalid("extraction must be positive")); }
        let d = self.deposits.iter_mut().find(|d| d.mineral == mineral)
            .ok_or_else(|| Error::invalid("this geological formation has no such deposit"))?;
        let remaining = d.remaining_g.checked_sub(grams)
            .ok_or_else(|| Error::invalid("this mineral deposit is depleted"))?;
        let extracted = d.extracted_g.checked_add(grams)
            .ok_or_else(|| Error::invalid("extraction ledger overflow"))?;
        d.remaining_g = remaining; d.extracted_g = extracted; Ok(())
    }
    pub fn validate(&self) -> Result<()> {
        if self.deposits.is_empty() || self.deposits.len() > 8 {
            return Err(Error::invalid("invalid deposit count"));
        }
        for (i, d) in self.deposits.iter().enumerate() {
            if d.initial_g == 0 || d.initial_g > 1_000_000_000_000
                || d.remaining_g.checked_add(d.extracted_g) != Some(d.initial_g)
                || (i > 0 && self.deposits[i-1].mineral >= d.mineral) {
                return Err(Error::invalid("mineral identity or reserve ledger is invalid"));
            }
        }
        Ok(())
    }
    pub fn description(&self) -> String {
        format!("{:?}\n{}", self.rock, self.deposits.iter().map(|d| {
            format!("{}: remaining={}g extracted={}g initial={}g", d.mineral.item_key(),
                d.remaining_g, d.extracted_g, d.initial_g)
        }).collect::<Vec<_>>().join("\n"))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn deposits_are_deterministic_and_balance() {
        let a = Strata::generate(42, 10, 17, Habitat::Grassland);
        assert_eq!(a, Strata::generate(42, 10, 17, Habitat::Grassland));
        a.validate().unwrap();
    }
    #[test]
    fn ore_cannot_be_extracted_from_stone() {
        let mut s = Strata { rock: Rock::Sedimentary, deposits: vec![
            Deposit { mineral: Mineral::Stone, initial_g: 10, remaining_g: 10, extracted_g: 0 }] };
        let before = s.clone();
        assert!(s.extract(Mineral::Iron, 1).is_err()); assert_eq!(s, before);
        s.extract(Mineral::Stone, 10).unwrap(); s.validate().unwrap();
        let before = s.clone();
        assert!(s.extract(Mineral::Stone, 1).is_err()); assert_eq!(s, before);
    }
    #[test]
    fn rock_formations_cross_cell_boundaries() {
        for x in 0..4 { for y in 0..4 {
            assert_eq!(Strata::generate(9,x,y,Habitat::Forest).rock,
                Strata::generate(9,0,0,Habitat::Forest).rock);
        }}
    }
    #[test]
    fn altered_reserve_is_rejected() {
        let mut s = Strata::generate(1, 0, 0, Habitat::Forest);
        s.deposits[0].remaining_g += 1; assert!(s.validate().is_err());
    }
}
