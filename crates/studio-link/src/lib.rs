//! Finds devices on the network, gets their permission, and copies their
//! recordings. Which devices to look for is up to the caller: this only knows
//! how to talk to them, by the name of a protocol. Images for maps come through
//! here, too.

/// Web pages only have a small part of it.
#[cfg_attr(target_family = "wasm", path = "browser.rs")]
mod network;

pub use network::{Finder, Identity, Receiver, open, pair, web};

use serde::{Deserialize, Serialize};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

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

/// A recording that is on this computer now, or a new part of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Arrival {
    pub device: String,
    /// Of all that this device ever made.
    pub id: String,
    /// Unix time in seconds.
    pub created: f64,
    pub name: String,
    /// Start and end, in seconds since it began.
    pub laps: Vec<(f64, f64)>,
    /// Something came since the last time, or since this program started.
    pub new: bool,
}

/// Where recordings go.
pub trait Shelf: Send + Sync + 'static {
    /// The folder for the files of a recording. Nothing means that it is not
    /// wanted.
    fn folder(&self, device: &str, id: &str, created: f64) -> Option<PathBuf>;

    /// All of its files are there. The device believes that it is safe here
    /// once this is done.
    fn arrived(&self, arrival: Arrival) -> std::io::Result<()>;

    /// A device asked, which it does before it sends anything.
    fn heard(&self, device: &str);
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
