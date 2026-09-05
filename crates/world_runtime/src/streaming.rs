//! Player-centred deterministic streaming. Dormant water is preserved until a regional exchange changes its total.
use std::collections::{BTreeMap, BTreeSet};
use crate::{binary_struct, codec::{Binary, Reader}, terrain::*, types::*, Error, Result};
use world_model::{ActiveWorld, Biome, Chunk, ChunkCoord, TileCoord, TileFields};

impl Binary for ChunkCoord {
    fn encode(&self, out: &mut Vec<u8>) { self.x.encode(out); self.y.encode(out); }
    fn decode(r: &mut Reader<'_>) -> Result<Self> { Ok(Self::new(i32::decode(r)?, i32::decode(r)?)) }
}
impl Binary for TileFields {
    fn encode(&self, out: &mut Vec<u8>) {
        self.elevation_dm.encode(out); self.water_mm.encode(out); self.soil_moisture_q16.encode(out);
        self.temperature_d_c.encode(out); self.fertility_q16.encode(out); self.plant_biomass_g_m2.encode(out);
        (self.biome as u8).encode(out); self.flags.encode(out);
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let elevation_dm = i16::decode(r)?; let water_mm = u32::decode(r)?;
        let soil_moisture_q16 = u16::decode(r)?; let temperature_d_c = i16::decode(r)?;
        let fertility_q16 = u16::decode(r)?; let plant_biomass_g_m2 = u16::decode(r)?;
        let biome = match u8::decode(r)? { 0 => Biome::Ocean, 1 => Biome::Tundra, 2 => Biome::Taiga, 3 => Biome::TemperateForest, 4 => Biome::Grassland, 5 => Biome::Wetland, 6 => Biome::Desert, 7 => Biome::Alpine, 8 => Biome::Barren, _ => return Err(Error::invalid("unknown biome")) };
        Ok(Self { elevation_dm, water_mm, soil_moisture_q16, temperature_d_c, fertility_q16, plant_biomass_g_m2, biome, flags: u16::decode(r)? })
    }
}
impl Binary for ActiveWorld {
    fn encode(&self, out: &mut Vec<u8>) {
        self.chunks().len().encode(out);
        for chunk in self.chunks() { chunk.coord.encode(out); for tile in chunk.tiles() { tile.encode(out); } }
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let count = usize::decode(r)?; if count > 25 { return Err(Error::invalid("too many active chunks")); }
        let mut world = Self::default();
        for _ in 0..count {
            let coord = ChunkCoord::decode(r)?; let mut chunk = Chunk::empty(coord);
            for y in 0..64 { for x in 0..64 { *chunk.tile_mut(x, y) = TileFields::decode(r)?; }}
            chunk.revision = 0;
            if world.insert_chunk(chunk).is_some() { return Err(Error::invalid("duplicate active chunk")); }
        }
        Ok(world)
    }
}
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TileEdit { pub elevation_dm: Option<i16>, pub flags: u16 }
binary_struct!(TileEdit { elevation_dm, flags });
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DormantWater { pub total_l: u64, pub nonzero: Vec<(u16, u32)> }
binary_struct!(DormantWater { total_l, nonzero });
#[derive(Debug, Clone)]
pub struct Streaming {
    pub active: ActiveWorld, pub dormant: BTreeMap<usize, DormantWater>,
    pub edits: BTreeMap<Pos, TileEdit>, pub centre: Pos, pub radius: u8,
}
binary_struct!(Streaming { active, dormant, edits, centre, radius });
impl Streaming {
    pub fn new(radius: u8) -> Result<Self> {
        if radius > 2 { return Err(Error::invalid("active radius must be 0..=2 chunks")); }
        Ok(Self { active: ActiveWorld::default(), dormant: BTreeMap::new(), edits: BTreeMap::new(), centre: Pos::new(-1,-1), radius })
    }
    pub fn active_ids(&self, atlas: &Atlas) -> BTreeSet<usize> {
        self.active.chunks().filter_map(|c| atlas.coord_index(c.coord)).collect()
    }
    pub fn sync_totals(&self, atlas: &mut Atlas) {
        for c in self.active.chunks() {
            if let Some(i) = atlas.coord_index(c.coord) { atlas.cells[i].surface_l = c.tiles().iter().map(|t| u64::from(t.water_mm)).sum(); }
        }
    }
    pub fn reconcile(&mut self, atlas: &Atlas) {
        let ids: Vec<_> = self.active_ids(atlas).into_iter().collect();
        for i in ids {
            let c = self.active.chunk_mut(atlas.coord(i)).expect("enumerated active chunk");
            let old: u64 = c.tiles().iter().map(|t| u64::from(t.water_mm)).sum();
            if old != atlas.cells[i].surface_l { fill_hydrostatic(c, atlas.cells[i].surface_l); }
            let cell = &atlas.cells[i];
            for y in 0..64 { for x in 0..64 {
                let t = c.tile_mut(x,y); t.soil_moisture_q16 = (u32::from(cell.moisture()) * 65535 / 1000) as u16;
                t.plant_biomass_g_m2 = (cell.plant_mass() / CELL_AREA).min(65535) as u16;
            }}
        }
    }
    pub fn ensure(&mut self, atlas: &mut Atlas, player: Pos) -> Result<()> {
        let player_id = atlas.index(player).ok_or_else(|| Error::invalid("player is outside world"))?;
        let center = Pos::new((player_id % atlas.side) as i32, (player_id / atlas.side) as i32);
        if self.centre == center && self.active.chunks().len() != 0 { return Ok(()); }
        self.sync_totals(atlas);
        let mut wanted = BTreeSet::new();
        let radius = i32::from(self.radius);
        for y in center.y-radius..=center.y+radius { for x in center.x-radius..=center.x+radius {
            if let Some(id) = atlas.coord_index(ChunkCoord::new(x,y)) { wanted.insert(id); }
        }}
        for id in self.active_ids(atlas).difference(&wanted).copied().collect::<Vec<_>>() {
            let chunk = self.active.remove_chunk(atlas.coord(id)).expect("enumerated loaded chunk");
            let nonzero = chunk.tiles().iter().enumerate().filter(|(_,t)| t.water_mm != 0).map(|(i,t)| (i as u16,t.water_mm)).collect();
            self.dormant.insert(id, DormantWater { total_l: atlas.cells[id].surface_l, nonzero });
        }
        // Generation has no side effects. Sorted commit order, never completion order, is authoritative.
        for id in wanted {
            if self.active.chunk(atlas.coord(id)).is_some() { continue; }
            let mut chunk = atlas.generate_chunk(id);
            for y in 0..64 { for x in 0..64 {
                let at = Pos::new(chunk.coord.x*64+x as i32,chunk.coord.y*64+y as i32);
                if let Some(edit) = self.edits.get(&at) { let t = chunk.tile_mut(x,y); if let Some(e) = edit.elevation_dm { t.elevation_dm=e; } t.flags=edit.flags; }
            }}
            if let Some(saved) = self.dormant.remove(&id).filter(|s| s.total_l == atlas.cells[id].surface_l) {
                for y in 0..64 { for x in 0..64 { chunk.tile_mut(x,y).water_mm=0; }}
                for (offset, water) in saved.nonzero { let p=usize::from(offset); chunk.tile_mut(p%64,p/64).water_mm=water; }
            } else { fill_hydrostatic(&mut chunk, atlas.cells[id].surface_l); }
            self.active.insert_chunk(chunk);
        }
        self.centre = center; Ok(())
    }
    pub fn tile(&self, atlas: &Atlas, pos: Pos) -> TileFields {
        if let Some(t) = self.active.tile(TileCoord::new(i64::from(pos.x),i64::from(pos.y))) { return *t; }
        let mut t = atlas.tile_base(pos);
        if let Some(edit) = self.edits.get(&pos) { if let Some(e) = edit.elevation_dm { t.elevation_dm=e; } t.flags=edit.flags; }
        if let Some(id) = atlas.index(pos) {
            let c=&atlas.cells[id]; let floor=i64::from(c.elevation_dm)*100;
            let head=floor+(c.surface_l/CELL_AREA) as i64;
            t.water_mm=(head-i64::from(t.elevation_dm)*100).max(0).min(i64::from(u32::MAX)) as u32;
        }
        t
    }
    pub fn edit(&mut self, atlas: &Atlas, at: Pos, edit: TileEdit) -> Result<()> {
        if atlas.index(at).is_none() { return Err(Error::invalid("edit is outside world")); }
        if self.edits.len() >= 1_000_000 && !self.edits.contains_key(&at) { return Err(Error::invalid("terrain edit budget exhausted")); }
        if let Some(t) = self.active.tile_mut(TileCoord::new(i64::from(at.x),i64::from(at.y))) { if let Some(e)=edit.elevation_dm { t.elevation_dm=e; } t.flags=edit.flags; }
        self.edits.insert(at,edit); Ok(())
    }
    pub fn validate(&self, atlas:&Atlas) -> Result<()> {
        if self.radius>2 || self.active.chunks().len()>25 { return Err(Error::invalid("invalid active window")); }
        for c in self.active.chunks() {
            let i=atlas.coord_index(c.coord).ok_or_else(|| Error::invalid("active chunk outside world"))?;
            let total:u64=c.tiles().iter().map(|t|u64::from(t.water_mm)).sum();
            if total!=atlas.cells[i].surface_l { return Err(Error::invalid("local/regional water mismatch")); }
        }
        for (&i, d) in &self.dormant {
            if i>=atlas.cells.len() || self.active.chunk(atlas.coord(i)).is_some() || d.nonzero.len()>4096 { return Err(Error::invalid("invalid dormant chunk")); }
            let mut last=None; let mut total=0;
            for &(offset,n) in &d.nonzero {
                if offset>=4096 || n==0 || last.is_some_and(|prev|prev>=offset) { return Err(Error::invalid("invalid dormant water run")); }
                last=Some(offset); total+=u64::from(n);
            }
            if total!=d.total_l { return Err(Error::invalid("dormant water checksum mismatch")); }
        }
        for p in self.edits.keys() { if atlas.index(*p).is_none() { return Err(Error::invalid("edit outside world")); } }
        Ok(())
    }
}

/// Regional frontier exchange plus genuine ocean outlets. Local/local edges use the fine solver.
pub fn regional_water(atlas:&mut Atlas, active:&BTreeSet<usize>, closed_gates:&BTreeSet<usize>, ledger:&mut WaterLedger) {
    let mut delta=vec![0i64;atlas.cells.len()]; let mut pollution=vec![0i64;atlas.cells.len()];
    for (i,c) in atlas.cells.iter().enumerate() {
        if closed_gates.contains(&i) || c.surface_l==0 { continue; }
        if let Some(j)=c.downstream {
            if active.contains(&i) && active.contains(&j) { continue; }
            let target=&atlas.cells[j];
            let head=i64::from(c.elevation_dm)*100+(c.surface_l/CELL_AREA) as i64;
            let other=i64::from(target.elevation_dm)*100+(target.surface_l/CELL_AREA) as i64;
            if head<=other || c.ice_l>c.surface_l { continue; }
            let amount=((head-other) as u64*CELL_AREA/16).min(c.surface_l/4);
            let dirt=(u128::from(c.pollutant_g)*u128::from(amount)/u128::from(c.surface_l)).min(i64::MAX as u128) as i64;
            delta[i]-=amount as i64; delta[j]+=amount as i64; pollution[i]-=dirt; pollution[j]+=dirt;
        } else if c.habitat==Habitat::Ocean {
            let amount=c.surface_l/32; delta[i]-=amount as i64; ledger.ocean_out_l+=amount;
            pollution[i]-=(u128::from(c.pollutant_g)*u128::from(amount)/u128::from(c.surface_l)) as i64;
        }
    }
    for (i,c) in atlas.cells.iter_mut().enumerate() {
        c.surface_l=(c.surface_l as i64+delta[i]) as u64;
        c.pollutant_g=(c.pollutant_g as i64+pollution[i]) as u64;
    }
}
