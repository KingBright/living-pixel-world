//! Coarse evolving fronts. Ground-water sources/sinks use an explicit litre ledger.
use crate::{binary_enum, binary_struct, terrain::{Atlas,CELL_AREA}, types::*, Error, Result};

#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum WeatherKind { Clear, Cloudy, Drizzle, Rain, Thunderstorm, Hail, Snow, Blizzard, Fog, HeatWave, ColdSnap, DustStorm, Wind }
binary_enum!(WeatherKind { Clear=0, Cloudy=1, Drizzle=2, Rain=3, Thunderstorm=4, Hail=5, Snow=6, Blizzard=7, Fog=8, HeatWave=9, ColdSnap=10, DustStorm=11, Wind=12 });
impl WeatherKind {
    pub fn visibility(self)->u16 { match self { Self::Fog|Self::Blizzard|Self::DustStorm=>250, Self::Rain|Self::Snow|Self::Thunderstorm=>650, _=>1000 } }
    pub fn travel_permille(self)->u16 { match self { Self::Blizzard=>600,Self::Snow|Self::Hail=>750,Self::Rain|Self::Thunderstorm|Self::DustStorm=>850,_=>1000 } }
    pub fn hazardous(self)->bool { matches!(self,Self::Thunderstorm|Self::Hail|Self::Blizzard|Self::HeatWave|Self::ColdSnap|Self::DustStorm) }
}
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct WeatherCell {
    pub temperature:i16, pub humidity:u16, pub pressure:i16, pub cloud:u16,
    pub wind_x:i16, pub wind_y:i16, pub kind:WeatherKind,
    pub rain_remainder_um:u32, pub evaporation_remainder_um:u32,
}
binary_struct!(WeatherCell { temperature,humidity,pressure,cloud,wind_x,wind_y,kind,rain_remainder_um,evaporation_remainder_um });
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct Weather { pub side:usize, pub block_chunks:usize, pub cells:Vec<WeatherCell> }
binary_struct!(Weather { side,block_chunks,cells });
impl Weather {
    pub fn new(atlas:&Atlas)->Self {
        let block_chunks=8; let side=atlas.side.div_ceil(block_chunks); let mut cells=Vec::new();
        for y in 0..side { for x in 0..side {
            let source=&atlas.cells[(y*block_chunks).min(atlas.side-1)*atlas.side+(x*block_chunks).min(atlas.side-1)];
            cells.push(WeatherCell { temperature:source.base_temperature,humidity:source.climate_moisture,pressure:10130,cloud:source.climate_moisture/2,wind_x:20,wind_y:0,kind:WeatherKind::Cloudy,rain_remainder_um:0,evaporation_remainder_um:0 });
        }}
        Self { side,block_chunks,cells }
    }
    pub fn cell_for(&self,atlas:&Atlas,index:usize)->usize { (index/atlas.side/self.block_chunks)*self.side+(index%atlas.side/self.block_chunks) }
    pub fn at(&self,atlas:&Atlas,at:Pos)->&WeatherCell {
        let id=atlas.index(at).unwrap_or(0); &self.cells[self.cell_for(atlas,id)]
    }
    pub fn step(&mut self,atlas:&mut Atlas,minute:u64,ledger:&mut WaterLedger) {
        let old=self.cells.clone(); let season=Season::from_minute(minute);
        let hour=minute%1440/60;
        let diurnal=(6-(hour as i16-14).abs()).clamp(-6,6)*5;
        let mut depths=vec![(0u64,0u64);self.cells.len()];
        for y in 0..self.side { for x in 0..self.side {
            let i=y*self.side+x;
            let sx=(x as i32-old[i].wind_x.signum() as i32).clamp(0,self.side as i32-1) as usize;
            let sy=(y as i32-old[i].wind_y.signum() as i32).clamp(0,self.side as i32-1) as usize;
            let upstream=&old[sy*self.side+sx];
            let sample=(y*self.block_chunks).min(atlas.side-1)*atlas.side+(x*self.block_chunks).min(atlas.side-1);
            let ground=&atlas.cells[sample]; let c=&mut self.cells[i];
            let front=roll(atlas.seed,211,minute/180,i as u64,0,201) as i16-100;
            c.pressure=10130+front;
            c.temperature=(ground.base_temperature+season.temperature_offset()+diurnal+front/4).clamp(-500,550);
            let west=old[y*self.side+x.saturating_sub(1)].pressure;
            let north=old[y.saturating_sub(1)*self.side+x].pressure;
            c.wind_x=(20+(west-c.pressure)/3).clamp(-120,120);
            c.wind_y=((north-c.pressure)/3).clamp(-120,120);
            let moisture=(i32::from(old[i].humidity)*7+i32::from(upstream.humidity)+i32::from(ground.climate_moisture)/8)/8;
            c.humidity=moisture.clamp(0,1000) as u16;
            let condensation=c.humidity.saturating_sub(650)/12;
            c.cloud=(u32::from(c.cloud)+u32::from(condensation)).min(1000) as u16;
            c.humidity=c.humidity.saturating_sub(condensation/2);
            let wind=c.wind_x.unsigned_abs()+c.wind_y.unsigned_abs();
            c.kind=if c.temperature>370 { WeatherKind::HeatWave }
                else if c.temperature< -250 && c.cloud<400 { WeatherKind::ColdSnap }
                else if c.cloud>550 && c.temperature<0 { if wind>65 { WeatherKind::Blizzard } else { WeatherKind::Snow } }
                else if c.cloud>800 && front< -55 { if c.temperature<80 { WeatherKind::Hail } else { WeatherKind::Thunderstorm } }
                else if c.cloud>650 { WeatherKind::Rain }
                else if c.cloud>500 { WeatherKind::Drizzle }
                else if ground.habitat==Habitat::Desert && wind>50 { WeatherKind::DustStorm }
                else if c.humidity>800 && (hour<7 || hour>20) { WeatherKind::Fog }
                else if wind>70 { WeatherKind::Wind }
                else if c.cloud>240 { WeatherKind::Cloudy } else { WeatherKind::Clear };
            let rain_um=match c.kind { WeatherKind::Thunderstorm|WeatherKind::Hail=>180,WeatherKind::Rain=>70,WeatherKind::Drizzle=>15,WeatherKind::Snow=>35,WeatherKind::Blizzard=>90,_=>0 };
            c.cloud=c.cloud.saturating_sub((rain_um/8) as u16);
            c.rain_remainder_um+=rain_um;
            let rain=u64::from(c.rain_remainder_um/1000); c.rain_remainder_um%=1000;
            let evap_um=if c.temperature<=0 {0}else{ (u32::from(c.temperature as u16)/20+u32::from(wind)/8).min(100) };
            c.evaporation_remainder_um+=evap_um;
            let evap=u64::from(c.evaporation_remainder_um/1000); c.evaporation_remainder_um%=1000;
            depths[i]=(rain,evap);
        }}
        for i in 0..atlas.cells.len() {
            let wi=self.cell_for(atlas,i); let weather=&self.cells[wi]; let c=&mut atlas.cells[i];
            let (rain,evap)=depths[wi]; let rain_l=rain*CELL_AREA;
            if weather.temperature<0 { c.snow_l+=rain_l; } else { c.surface_l+=rain_l; }
            ledger.rain_l+=rain_l;
            if weather.temperature>0 {
                let melt=c.snow_l.min(CELL_AREA*(weather.temperature as u64/100+1)); c.snow_l-=melt; c.surface_l+=melt;
                let thaw=c.ice_l.min(CELL_AREA); c.ice_l-=thaw; c.surface_l+=thaw;
            } else if weather.temperature< -20 { let frozen=c.surface_l.min(CELL_AREA/4); c.surface_l-=frozen; c.ice_l+=frozen; }
            let infiltrate=c.surface_l.min((CELL_AREA*120).saturating_sub(c.soil_l)).min(CELL_AREA/2);
            c.surface_l-=infiltrate; c.soil_l+=infiltrate;
            let from_surface=c.surface_l.min(evap*CELL_AREA); c.surface_l-=from_surface;
            let from_soil=c.soil_l.min(evap*CELL_AREA-from_surface); c.soil_l-=from_soil;
            ledger.evaporated_l+=from_surface+from_soil;
            if weather.kind==WeatherKind::Thunderstorm && roll(atlas.seed,219,minute,i as u64,0,80_000)==0 && c.plant_mass()>0 { c.fire=300; }
            if rain>0 { c.fire=c.fire.saturating_sub((rain*80).min(u64::from(u16::MAX)) as u16); }
        }
    }
    pub fn validate(&self,atlas:&Atlas)->Result<()> {
        if self.block_chunks!=8 || self.side!=atlas.side.div_ceil(8) || self.cells.len()!=self.side*self.side { return Err(Error::invalid("invalid weather grid")); }
        if self.cells.iter().any(|c|c.humidity>1000||c.cloud>1000||c.rain_remainder_um>=1000||c.evaporation_remainder_um>=1000) { return Err(Error::invalid("invalid atmosphere state")); }
        Ok(())
    }
}
