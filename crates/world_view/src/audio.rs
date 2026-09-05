//! Procedural presentation audio. Floating-point samples never enter simulation state or hashes.
use world_runtime::{Game,weather::WeatherKind};
pub const RATE:u32=22_050;
pub struct Synth {phase:u64,noise:u64,last_event:u64,pulse:f32,pulse_frequency:f32,low:f32}
impl Default for Synth {fn default()->Self {Self{phase:0,noise:42,last_event:0,pulse:0.0,pulse_frequency:440.0,low:0.0}}}
impl Synth {
    /// Produce 100 ms of interleaved stereo PCM. Call according to audio demand, not world ticks.
    pub fn samples(&mut self,game:&Game)->Vec<f32> {
        if let Some(e)=game.events.last() {if e.id!=self.last_event {
            self.last_event=e.id;
            if e.at.distance2(game.player.position.tile())<3600 {
                self.pulse=0.28;self.pulse_frequency=match e.kind.as_str(){"repair"=>660.0,"defeat"=>110.0,"assault"=>170.0,"gate"=>230.0,_=>440.0};
            }
        }}
        let w=game.weather.at(&game.atlas,game.player.position.tile());
        let rain=if matches!(w.kind,WeatherKind::Rain|WeatherKind::Thunderstorm|WeatherKind::Drizzle|WeatherKind::Hail){0.055}else{0.0};
        let wind=(f32::from(w.wind_x.unsigned_abs()+w.wind_y.unsigned_abs())/150.0).min(1.0)*0.07;
        let daylight=(6..19).contains(&(game.minute()%1440/60));
        let mut out=Vec::with_capacity(RATE as usize/10*2);
        for _ in 0..RATE/10 {
            self.noise^=self.noise<<13;self.noise^=self.noise>>7;self.noise^=self.noise<<17;
            let noise=(self.noise as u32 as f32/u32::MAX as f32)*2.0-1.0;
            self.low=self.low*0.985+noise*0.015;
            let t=self.phase as f32/RATE as f32;
            let note=(t*self.pulse_frequency*std::f32::consts::TAU).sin()*self.pulse;
            self.pulse*=0.9992;
            let bird=if daylight&&self.phase%(RATE as u64*7)<(RATE/6) as u64 {(t*(1500.0+200.0*(t*25.0).sin())*std::f32::consts::TAU).sin()*0.017}else{0.0};
            let value=(self.low*wind+noise*rain+note+bird).clamp(-0.8,0.8);
            out.push(value);out.push(value*0.97);self.phase=self.phase.wrapping_add(1);
        }
        out
    }
}
