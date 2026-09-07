//! Regional drainage first, local synthesis second. Noise is integer and coordinate keyed.
use crate::{binary_struct, content::Catalog, types::*, Error, Result};
use sim_core::splitmix64;
use world_model::{Biome, Chunk, ChunkCoord, TileFields};
use worldgen::drainage::Drainage;

pub const CELL_METRES: i32 = 64;
pub const CELL_AREA: u64 = 4096;
pub const FLAG_ROAD: u16 = 1;
pub const FLAG_WALL: u16 = 2;
pub const FLAG_BRIDGE: u16 = 4;
pub const FLAG_FARM: u16 = 8;
pub const FLAG_GATE: u16 = 16;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlantPatch {
    pub species: SpeciesId, pub biomass_g: u64, pub capacity_g: u64,
    pub age_days: u32, pub growth_remainder: u64, pub seed_bank: u32,
}
binary_struct!(PlantPatch { species, biomass_g, capacity_g, age_days, growth_remainder, seed_bank });
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    pub elevation_dm: i16, pub spill_dm: i16, pub base_temperature: i16,
    pub climate_moisture: u16, pub fertility: u16, pub habitat: Habitat,
    pub downstream: Option<usize>, pub accumulation: u64,
    pub surface_l: u64, pub soil_l: u64, pub snow_l: u64, pub ice_l: u64,
    pub pollutant_g: u64, pub fire: u16, pub plants: Vec<PlantPatch>,
    pub geology: crate::geology::Strata, pub dead_organic_g: u64,
}
binary_struct!(Cell { elevation_dm, spill_dm, base_temperature, climate_moisture, fertility, habitat, downstream, accumulation, surface_l, soil_l, snow_l, ice_l, pollutant_g, fire, plants, geology, dead_organic_g });
impl Cell {
    pub fn water_total(&self) -> u64 { self.surface_l + self.soil_l + self.snow_l + self.ice_l }
    pub fn plant_mass(&self) -> u64 { self.plants.iter().map(|p| p.biomass_g).sum() }
    pub fn moisture(&self) -> u16 { (self.soil_l * 1000 / (CELL_AREA * 120)).min(1000) as u16 }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Atlas { pub seed: u64, pub size_m: i32, pub side: usize, pub cells: Vec<Cell> }
binary_struct!(Atlas { seed, size_m, side, cells });

pub fn noise(seed: u64, x: i32, y: i32, scale: i32, amplitude: i32) -> i32 {
    let gx = x.div_euclid(scale); let gy = y.div_euclid(scale);
    let fx = i64::from(x.rem_euclid(scale)) * 65536 / i64::from(scale);
    let fy = i64::from(y.rem_euclid(scale)) * 65536 / i64::from(scale);
    let smooth = |v: i64| v * v / 65536 * (196608 - 2 * v) / 65536;
    let sample = |px: i32, py: i32| {
        let key = (u64::from(px as u32) << 32) | u64::from(py as u32);
        (splitmix64(seed ^ splitmix64(key)) % 65536) as i64 - 32768
    };
    let blend = |a: i64, b: i64, t: i64| a + (b - a) * t / 65536;
    let a = blend(sample(gx, gy), sample(gx + 1, gy), smooth(fx));
    let b = blend(sample(gx, gy + 1), sample(gx + 1, gy + 1), smooth(fx));
    (blend(a, b, smooth(fy)) * i64::from(amplitude) / 32768) as i32
}
impl Atlas {
    pub fn generate(seed: u64, size_m: i32, catalog: &Catalog) -> Result<Self> {
        if !(512..=32768).contains(&size_m) || size_m % 64 != 0 { return Err(Error::invalid("world side must be a multiple of 64 in 512..=32768 metres")); }
        let side = (size_m / 64) as usize;
        let mut elevations = Vec::with_capacity(side * side);
        let mut moisture = Vec::with_capacity(side * side);
        let mut temperatures = Vec::with_capacity(side * side);
        for y in 0..side { for x in 0..side {
            let edge = x.min(y).min(side - 1 - x).min(side - 1 - y) as i32;
            let north = ((side - 1 - y) * 1000 / side) as i32;
            let plateau = 500 + north * 2 + noise(seed ^ 13, x as i32, y as i32, 19, 900)
                + noise(seed ^ 29, x as i32, y as i32, 5, 180);
            let elevation = if edge == 0 { -20 } else { plateau.min(edge * 350 - 100) };
            let rain_shadow = (x * 750 / side) as i32;
            let wet = (950 - rain_shadow + noise(seed ^ 41, x as i32, y as i32, 13, 160)).clamp(50, 950);
            let temp = (330 - north * 300 / 1000 - elevation.max(0) / 25).clamp(-300, 430);
            elevations.push(elevation * 100); moisture.push(wet as u16); temperatures.push(temp as i16);
        }}
        let runoff: Vec<u32> = moisture.iter().map(|&m| u32::from(m) / 100 + 1).collect();
        let drainage = Drainage::build(side, side, &elevations, &runoff).map_err(Error::invalid)?;
        let mut cells = Vec::with_capacity(elevations.len());
        for i in 0..elevations.len() {
            let elevation = (elevations[i] / 100) as i16;
            let river = drainage.is_river(i, 160);
            let habitat = if elevation <= 0 { Habitat::Ocean }
                else if elevation > 2700 { Habitat::Alpine }
                else if temperatures[i] < 0 { Habitat::Tundra }
                else if temperatures[i] < 85 { Habitat::Taiga }
                else if moisture[i] < 280 { Habitat::Desert }
                else if river || drainage.filled_elevation_mm[i] > elevations[i] + 100 { Habitat::Wetland }
                else if moisture[i] > 560 { Habitat::Forest } else { Habitat::Grassland };
            let mut plants = Vec::new();
            if habitat != Habitat::Ocean {
                let candidates: Vec<_> = catalog.plants.iter().enumerate().filter(|(_, p)| p.habitats.contains(&habitat)).collect();
                for slot in 0..3usize.min(candidates.len()) {
                    let selected = (roll(seed, 101, 0, i as u64, 0, candidates.len() as u64) as usize + slot) % candidates.len();
                    let (id, def) = candidates[selected];
                    let capacity = u64::from(def.mature_g) * (8 + roll(seed, 102, 0, i as u64, slot as u64, 24));
                    plants.push(PlantPatch { species: id as u16, biomass_g: capacity * 3 / 5, capacity_g: capacity, age_days: 100, growth_remainder: 0, seed_bank: 64 });
                }
            }
            let lake_depth = (drainage.filled_elevation_mm[i] - elevations[i]).max(0) as u64;
            let surface = if habitat == Habitat::Ocean { u64::from(elevation.unsigned_abs()) * 100 * CELL_AREA }
                else { lake_depth * CELL_AREA + if river { CELL_AREA * 60 } else { 0 } };
            cells.push(Cell {
                elevation_dm: elevation, spill_dm: (drainage.filled_elevation_mm[i] / 100) as i16,
                base_temperature: temperatures[i], climate_moisture: moisture[i], fertility: moisture[i].min(850), habitat,
                downstream: drainage.downstream[i], accumulation: drainage.accumulation[i], surface_l: surface,
                soil_l: CELL_AREA * u64::from(moisture[i]) / 10, snow_l: 0, ice_l: 0, pollutant_g: 0, fire: 0, plants,
                geology: crate::geology::Strata::generate(seed, i % side, i / side, habitat), dead_organic_g: if matches!(habitat,Habitat::Wetland|Habitat::Ocean) {2_000_000}else{100_000},
            });
        }
        Ok(Self { seed, size_m, side, cells })
    }
    pub fn index(&self, at: Pos) -> Option<usize> {
        if at.x < 0 || at.y < 0 || at.x >= self.size_m || at.y >= self.size_m { return None; }
        Some((at.y / 64) as usize * self.side + (at.x / 64) as usize)
    }
    pub fn centre(&self, index: usize) -> Pos { Pos::new((index % self.side) as i32 * 64 + 32, (index / self.side) as i32 * 64 + 32) }
    pub fn coord(&self, index: usize) -> ChunkCoord { ChunkCoord::new((index % self.side) as i32, (index / self.side) as i32) }
    pub fn coord_index(&self, coord: ChunkCoord) -> Option<usize> { self.index(Pos::new(coord.x.checked_mul(64)?, coord.y.checked_mul(64)?)) }
    pub fn total_water(&self) -> u64 { self.cells.iter().map(Cell::water_total).sum() }
    pub fn neighbours(&self, i: usize) -> [Option<usize>; 4] {
        let x = i % self.side; let y = i / self.side;
        [x.checked_sub(1).map(|_| i - 1), (x + 1 < self.side).then_some(i + 1), y.checked_sub(1).map(|_| i - self.side), (y + 1 < self.side).then_some(i + self.side)]
    }
    /// Fine river ribbons follow segments of the regional DAG, including incoming tributaries.
    pub fn river_distance2(&self, at: Pos) -> Option<i64> {
        let i = self.index(at)?; let mut best = i64::MAX;
        let mut origins = vec![i]; origins.extend(self.neighbours(i).into_iter().flatten());
        for origin in origins {
            let c = &self.cells[origin];
            if c.accumulation < 160 { continue; }
            if let Some(target) = c.downstream {
                best = best.min(segment_distance2(at, self.centre(origin), self.centre(target)));
            }
        }
        (best != i64::MAX).then_some(best)
    }
    pub fn tile_base(&self, at: Pos) -> TileFields {
        let Some(index) = self.index(at) else { return TileFields { elevation_dm: 30000, flags: FLAG_WALL, ..TileFields::default() }; };
        let cell = &self.cells[index];
        // Interpolate macro-centre samples. Neighbour cells use the same global coordinates.
        let gx = (at.x - 32).div_euclid(64); let gy = (at.y - 32).div_euclid(64);
        let fx = (at.x - 32).rem_euclid(64); let fy = (at.y - 32).rem_euclid(64);
        let height = |x: i32, y: i32| -> i32 {
            let x = x.clamp(0, self.side as i32 - 1) as usize; let y = y.clamp(0, self.side as i32 - 1) as usize;
            i32::from(self.cells[y * self.side + x].elevation_dm)
        };
        let a = height(gx, gy) * (64 - fx) + height(gx + 1, gy) * fx;
        let b = height(gx, gy + 1) * (64 - fx) + height(gx + 1, gy + 1) * fx;
        let mut elevation = (a * (64 - fy) + b * fy) / 4096 + noise(self.seed ^ 73, at.x, at.y, 11, 3);
        if self.river_distance2(at).is_some_and(|d| d < 16) { elevation -= 12; }
        let biome = match cell.habitat {
            Habitat::Ocean => Biome::Ocean, Habitat::Tundra => Biome::Tundra, Habitat::Taiga => Biome::Taiga,
            Habitat::Forest => Biome::TemperateForest, Habitat::Grassland => Biome::Grassland, Habitat::Wetland => Biome::Wetland,
            Habitat::Desert => Biome::Desert, Habitat::Alpine => Biome::Alpine,
        };
        TileFields { elevation_dm: elevation.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16,
            water_mm: 0, soil_moisture_q16: (u32::from(cell.moisture()) * 65535 / 1000) as u16,
            temperature_d_c: cell.base_temperature, fertility_q16: (u32::from(cell.fertility) * 65535 / 1000) as u16,
            plant_biomass_g_m2: (cell.plant_mass() / CELL_AREA).min(65535) as u16, biome, flags: 0 }
    }
    pub fn generate_chunk(&self, index: usize) -> Chunk {
        let coord = self.coord(index); let mut chunk = Chunk::empty(coord);
        for y in 0..64 { for x in 0..64 {
            *chunk.tile_mut(x, y) = self.tile_base(Pos::new(coord.x * 64 + x as i32, coord.y * 64 + y as i32));
        }}
        fill_hydrostatic(&mut chunk, self.cells[index].surface_l);
        chunk.revision = 0; chunk
    }
    pub fn validate(&self, catalog: &Catalog) -> Result<()> {
        if self.size_m < 512 || self.size_m > 32768 || self.size_m % 64 != 0 || self.side != (self.size_m / 64) as usize
            || self.cells.len() != self.side * self.side { return Err(Error::invalid("invalid atlas dimensions")); }
        for (i, cell) in self.cells.iter().enumerate() {
            cell.geology.validate()?;
            if cell.downstream.is_some_and(|j| j >= self.cells.len() || j == i) || cell.plants.len() > 32 || cell.fertility > 1000 { return Err(Error::invalid("invalid cell or drainage reference")); }
            if cell.surface_l > CELL_AREA * 10_000_000 || cell.soil_l > CELL_AREA * 1000 || cell.snow_l > CELL_AREA * 1_000_000 || cell.ice_l > CELL_AREA * 10_000_000 { return Err(Error::invalid("water storage outside physical budget")); }
            for patch in &cell.plants { if patch.species as usize >= catalog.plants.len() || patch.biomass_g > patch.capacity_g || patch.capacity_g > 1_000_000_000_000 { return Err(Error::invalid("invalid vegetation patch")); } }
        }
        // Linear-time cycle detection for an out-degree-one graph.
        let mut marks = vec![0u8; self.cells.len()];
        for origin in 0..self.cells.len() {
            if marks[origin] != 0 { continue; }
            let mut route = Vec::new(); let mut at = Some(origin);
            while let Some(i) = at {
                if marks[i] == 1 { return Err(Error::invalid("drainage cycle")); }
                if marks[i] == 2 { break; }
                marks[i] = 1; route.push(i); at = self.cells[i].downstream;
            }
            for i in route { marks[i] = 2; }
        }
        Ok(())
    }
}
pub fn segment_distance2(p: Pos, a: Pos, b: Pos) -> i64 {
    let dx = i64::from(b.x - a.x); let dy = i64::from(b.y - a.y); let norm = dx * dx + dy * dy;
    if norm == 0 { return p.distance2(a); }
    let dot = i64::from(p.x - a.x) * dx + i64::from(p.y - a.y) * dy;
    let t = (dot * 65536 / norm).clamp(0, 65536);
    let px = i64::from(a.x) + dx * t / 65536; let py = i64::from(a.y) + dy * t / 65536;
    (i64::from(p.x) - px).pow(2) + (i64::from(p.y) - py).pow(2)
}
/// Exact total, deterministic tie-breaking. The projection creates no water.
pub fn fill_hydrostatic(chunk: &mut Chunk, litres: u64) {
    let min = chunk.tiles().iter().map(|t| i64::from(t.elevation_dm) * 100).min().unwrap_or(0);
    let max = chunk.tiles().iter().map(|t| i64::from(t.elevation_dm) * 100).max().unwrap_or(0);
    let mut low = min; let mut high = max + (litres / CELL_AREA) as i64 + 2;
    let volume = |level: i64| -> u64 { chunk.tiles().iter().map(|t| (level - i64::from(t.elevation_dm) * 100).max(0) as u64).sum() };
    while low + 1 < high { let mid = low + (high - low) / 2; if volume(mid) <= litres { low = mid; } else { high = mid; } }
    let mut remainder = litres - volume(low);
    for y in 0..64 { for x in 0..64 {
        let t = chunk.tile_mut(x, y); let ground = i64::from(t.elevation_dm) * 100;
        let base = (low - ground).max(0) as u64;
        let extra = u64::from(remainder != 0 && ground <= low);
        remainder -= extra; t.water_mm = (base + extra).min(u64::from(u32::MAX)) as u32;
    }}
    debug_assert_eq!(remainder, 0);
}

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn projection_keeps_every_litre() {
        let mut c = Chunk::empty(ChunkCoord::new(0,0));
        for y in 0..64 { for x in 0..64 { c.tile_mut(x,y).elevation_dm = ((x * 7 + y * 3) % 21) as i16 - 10; }}
        for litres in [0,1,4095,4096,100_001,40_000_000] { fill_hydrostatic(&mut c, litres); assert_eq!(c.tiles().iter().map(|t| u64::from(t.water_mm)).sum::<u64>(), litres); }
    }
    #[test] fn deterministic_atlas_and_valid_drainage() {
        let c = Catalog::builtin().unwrap(); let a = Atlas::generate(42,512,&c).unwrap(); let b = Atlas::generate(42,512,&c).unwrap();
        assert_eq!(a,b); a.validate(&c).unwrap();
    }
}
