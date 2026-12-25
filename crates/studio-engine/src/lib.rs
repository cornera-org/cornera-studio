//! What Cornera Studio knows about recordings: reading them, cutting laps,
//! lining laps up along the track, statistics and calculated channels.
//!
//! Nothing here touches the network or the screen.

mod aim;
pub mod alfano;
pub mod avro;
pub mod catalog;
pub mod channel;
pub mod corners;
pub mod example;
pub mod export;
pub mod foreign;
pub mod geo;
pub mod grid;
pub mod laps;
pub mod lean;
pub mod maths;
pub mod parallel;
pub mod replay;
pub mod session;
pub mod stats;
pub mod track;
pub mod units;
pub mod world;

pub use catalog::Catalog;
pub use channel::Channel;
pub use foreign::Choice;
pub use laps::Lap;
pub use session::Session;
pub use track::Track;
pub use world::World;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("not a recording that this program can read")]
    NotARecording,
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
