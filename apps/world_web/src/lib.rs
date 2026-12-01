//! Browser platform adapter. The existing Rust Game remains the only simulation.
#![forbid(unsafe_code)]
mod session;
pub use session::WebSession;

#[cfg(target_arch = "wasm32")]
mod browser {
    use super::WebSession;
    use wasm_bindgen::prelude::*;
    fn error(e: world_runtime::Error) -> JsValue { JsValue::from_str(&e.to_string()) }
    #[wasm_bindgen]
    pub struct BrowserGame { inner: WebSession }
    #[wasm_bindgen]
    impl BrowserGame {
        #[wasm_bindgen(constructor)]
        pub fn new(seed: u32, scenario: &str) -> Result<BrowserGame, JsValue> {
            Ok(Self { inner: WebSession::new(seed, scenario).map_err(error)? })
        }
        pub fn frame(&mut self, milliseconds: f64) -> Result<u32, JsValue> { self.inner.frame(milliseconds).map_err(error) }
        pub fn render(&mut self) { self.inner.render_rgba(); }
        pub fn frame_ptr(&self) -> usize { self.inner.rgba_ptr() }
        pub fn frame_len(&self) -> usize { self.inner.rgba_len() }
        pub fn frame_width(&self) -> usize { self.inner.width() }
        pub fn frame_height(&self) -> usize { self.inner.height() }
        pub fn pixels(&mut self) -> Vec<u8> { self.inner.pixels().to_vec() }
        pub fn audio_sample_rate(&self) -> u32 { world_view::audio::RATE }
        pub fn state(&self) -> String { self.inner.state() }
        pub fn command(&mut self, command: &str) -> Result<(), JsValue> { self.inner.command(command).map_err(error) }
        pub fn movement(&mut self, x: i32, y: i32) -> Result<(), JsValue> { self.inner.movement(x, y).map_err(error) }
        pub fn focus(&mut self, focused: bool) -> Result<(), JsValue> { self.inner.focus(focused).map_err(error) }
        pub fn pointer(&mut self, x: f32, y: f32, secondary: bool) -> Result<(), JsValue> { self.inner.pointer(x, y, secondary).map_err(error) }
        pub fn choose(&mut self, index: usize, revision: u32) -> Result<(), JsValue> { self.inner.choose(index, revision).map_err(error) }
        pub fn select(&mut self, index: usize) -> Result<(), JsValue> { self.inner.select(index).map_err(error) }
        pub fn save(&self) -> Result<Vec<u8>, JsValue> { self.inner.save().map_err(error) }
        pub fn load(&mut self, bytes: &[u8]) -> Result<(), JsValue> { self.inner.load(bytes).map_err(error) }
        pub fn checksum(&self) -> String { format!("{:016x}", self.inner.game.checksum()) }
        pub fn audio(&mut self) -> Vec<f32> { self.inner.audio() }
    }
}
