//! Bounded regional irrigation. Transfers water already present; it never creates rainfall.
use std::collections::BTreeMap;
use crate::{terrain::{Atlas, CELL_AREA}, types::Pos, Error, Result};

pub const MAX_CHANNELS: usize = 4096;
pub const CHANNEL_RATE_L: u64 = CELL_AREA * 4;
pub const SOIL_CAPACITY_L: u64 = CELL_AREA * 120;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IrrigationChannel {
    pub id: u64, pub origin_job: u64, pub at: Pos, pub enabled: bool,
    pub transferred_l: u64, pub last_transfer_l: u64,
}
crate::binary_struct!(IrrigationChannel { id,origin_job,at,enabled,transferred_l,last_transfer_l });
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Waterworks { pub channels: BTreeMap<u64, IrrigationChannel> }
crate::binary_struct!(Waterworks { channels });
impl Waterworks {
    /// One local channel per regional cell. No pressure, pumping or long-distance aqueducts.
    pub fn minute(&mut self, atlas: &mut Atlas) {
        for channel in self.channels.values_mut() {
            channel.last_transfer_l = 0;
            let Some(i) = atlas.index(channel.at) else { continue; };
            let c = &mut atlas.cells[i];
            if !channel.enabled || c.fire > 100 { continue; }
            let litres = c.surface_l.min(CHANNEL_RATE_L)
                .min(SOIL_CAPACITY_L.saturating_sub(c.soil_l))
                .min(u64::MAX - channel.transferred_l);
            c.surface_l -= litres;
            c.soil_l += litres;
            channel.last_transfer_l = litres;
            channel.transferred_l += litres;
        }
    }
    pub fn at_cell(&self, atlas: &Atlas, at: Pos) -> Option<&IrrigationChannel> {
        let i = atlas.index(at)?;
        self.channels.values().find(|c| atlas.index(c.at) == Some(i))
    }
    pub fn validate(&self, atlas: &Atlas) -> Result<()> {
        if self.channels.len() > MAX_CHANNELS { return Err(Error::invalid("irrigation channel budget exceeded")); }
        let mut cells = std::collections::BTreeSet::new();
        for (&id, c) in &self.channels {
            let i = atlas.index(c.at).ok_or_else(|| Error::invalid("irrigation outside world"))?;
            if id != c.id || !cells.insert(i) || c.last_transfer_l > CHANNEL_RATE_L || c.last_transfer_l > c.transferred_l {
                return Err(Error::invalid("invalid irrigation component"));
            }
        }
        Ok(())
    }
}
