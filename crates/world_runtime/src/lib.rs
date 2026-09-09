//! Living Pixel World: authoritative, renderer-independent, Rust-only game runtime.
#![forbid(unsafe_code)]
pub mod actions;
pub mod locomotion;
pub mod autonomy;
pub mod atelier;
pub mod autonomy_protocol;
mod atelier_runtime;
pub mod activity;
pub mod targets;
pub mod session;
pub mod field_guide;
pub mod experience_protocol;
pub mod affordances;
pub mod interaction_protocol;
pub mod objectives;
pub mod codec;
pub mod content;
pub mod civic;
pub mod interactions;
pub mod ecology;
pub mod demography;
pub mod economy;
pub mod game;
pub mod geology;
pub mod navigation;
pub mod quests;
pub mod promises;
pub mod local_life;
pub mod life_protocol;
pub mod storylets;
mod legacy_quests;
pub mod society;
pub mod storage;
pub mod streaming;
pub mod terrain;
pub mod types;
pub mod weather;
pub mod protocol;
pub mod resources;
pub mod work;
pub mod work_protocol;
mod work_runtime;
pub mod waterworks;
pub mod scenarios;
pub use actions::{Action,BuildKind,RecordedAction};
pub use game::{Game,Settings,RUNTIME_VERSION};
pub use types::{Pos,Position};

#[derive(Debug)]
pub enum Error {Invalid(String),Io(std::io::Error)}
impl Error {pub fn invalid(message:impl Into<String>)->Self {Self::Invalid(message.into())}}
impl std::fmt::Display for Error {
    fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result {match self {Self::Invalid(s)=>f.write_str(s),Self::Io(e)=>std::fmt::Display::fmt(e,f)}}
}
impl std::error::Error for Error {}
impl From<std::io::Error> for Error {fn from(value:std::io::Error)->Self {Self::Io(value)}}
pub type Result<T>=std::result::Result<T,Error>;
