//! Finds devices on the network, gets their permission, and copies their
//! recordings. Which devices to look for is up to the caller: this only knows
//! how to talk to them, by the name of a protocol. Images for maps come through
//! here, too.

mod cornera_lan;
mod finder;
mod pack;
mod pinned;
mod receiver;
pub mod web;

pub use finder::Finder;
pub use receiver::{Arrival, Identity, Receiver, Shelf};

use serde::{Deserialize, Serialize};
use std::ops::ControlFlow;
use std::path::Path;

/// Where a device is, and how to talk to it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub name: String,
    /// With the port.
    pub address: String,
    pub protocol: String,
}

/// What a device gives to a computer that it lets in. The token is a secret.
#[derive(Clone, Serialize, Deserialize)]
pub struct Access {
    /// SHA-256 of its certificate. Another one is another device.
    pub fingerprint: String,
    pub token: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Recording {
    /// Of all that this device ever made.
    pub id: String,
    /// Unix time in seconds.
    pub created: f64,
    pub name: String,
    /// Still growing.
    pub active: bool,
    /// Start and end, in seconds since it began.
    pub laps: Vec<(f64, f64)>,
    /// Latitude and longitude.
    pub place: Option<[f64; 2]>,
    /// In metres.
    pub distance: f64,
    pub files: Vec<RemoteFile>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteFile {
    /// Inside of the recording.
    pub path: String,
    /// What the device calls it.
    remote: String,
    /// Only gets longer, as recordings do. The few other files are small, and
    /// change.
    pub grows: bool,
    pub size: u64,
}

impl RemoteFile {
    /// How much is still to come, if a part of it is here already.
    pub fn missing(&self, here: &Path) -> u64 {
        match std::fs::metadata(here).map(|it| it.len()) {
            Ok(length) if self.grows && length <= self.size => self.size - length,
            Ok(length) if length == self.size => 0,
            _ => self.size,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the device cannot be reached")]
    Unreachable,
    #[error("another device answers at this address")]
    OtherDevice,
    /// Its owner took the permission back, or it never gave one.
    #[error("the device does not let this computer in")]
    NotAllowed,
    #[error("the device is not in pairing mode")]
    PairingOff,
    #[error("nobody confirmed on the device")]
    Declined,
    #[error("the device is busy with another pairing")]
    Busy,
    #[error("the device answered something unexpected")]
    Protocol,
    #[error("no such protocol: {0}")]
    UnknownProtocol(String),
    #[error("it is not there")]
    NotThere,
    #[error("stopped")]
    Stopped,
    #[error("another program uses the port")]
    PortTaken,
    #[error("cannot write: {0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

/// A way to talk to a device that already let this computer in.
pub trait Link: Send + Sync {
    fn recordings(&self) -> Result<Vec<Recording>>;

    /// Copies a file, or the part of it that is still missing, and tells how
    /// many bytes came.
    fn fetch(
        &self,
        file: &RemoteFile,
        to: &Path,
        progress: &mut dyn FnMut(u64) -> ControlFlow<()>,
    ) -> Result<()>;
}

pub fn open(place: &Place, access: &Access) -> Result<Box<dyn Link>> {
    match place.protocol.as_str() {
        cornera_lan::NAME => Ok(Box::new(cornera_lan::Client::open(place, access)?)),
        other => Err(Error::UnknownProtocol(other.to_owned())),
    }
}

/// Asks a device to let this computer in. Gets the code to compare with the one
/// on the device, and waits until someone has. Gives the device's own name, too:
/// a place that somebody typed only has its address.
pub fn pair(
    place: &Place,
    id: &str,
    name: &str,
    show_code: &mut dyn FnMut(&str),
) -> Result<(String, Access)> {
    match place.protocol.as_str() {
        cornera_lan::NAME => cornera_lan::pair(place, id, name, show_code),
        other => Err(Error::UnknownProtocol(other.to_owned())),
    }
}

/// A name for this computer that nobody can guess.
pub fn new_id() -> String {
    hex(&random::<16>())
}

fn random<const SIZE: usize>() -> [u8; SIZE] {
    let mut bytes = [0; SIZE];
    getrandom::fill(&mut bytes).expect("the system has random numbers");
    bytes
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|it| format!("{it:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    let digit = |it: u8| char::from(it).to_digit(16).map(|it| it as u8);
    let pair = |it: &[u8]| Some(digit(it[0])? << 4 | digit(*it.get(1)?)?);
    text.as_bytes().chunks(2).map(pair).collect()
}
