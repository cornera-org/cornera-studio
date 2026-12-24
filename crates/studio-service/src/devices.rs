//! Loggers on the network: which ones let this computer in, and copying their
//! recordings.

use crate::library::{About, Library, date, short};
use crate::store::{self, lock};
use crate::{Error, NAME, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::ops::ControlFlow;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use studio_engine::Catalog;
use studio_link::{Access, Finder, Place};

#[derive(Clone, Serialize, Deserialize)]
struct Known {
    place: Place,
    access: Access,
}

#[derive(Default, Serialize, Deserialize)]
struct Saved {
    /// This computer, for the devices.
    id: String,
    /// By their names.
    devices: BTreeMap<String, Known>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DeviceInfo {
    pub name: String,
    pub address: String,
    pub protocol: String,
    /// It lets this computer in.
    pub known: bool,
    /// It announces itself. Some networks do not pass that on.
    pub near: bool,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct RemoteInfo {
    pub id: String,
    pub name: String,
    pub created: f64,
    pub active: bool,
    pub laps: u32,
    pub best: Option<f64>,
    /// In metres.
    pub distance: f64,
    /// How much of it is not on this computer yet. One that is still recording
    /// always has something new.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub missing: u64,
    /// The session in the library, if it is there.
    pub copied: Option<String>,
}

/// How far a copy is.
#[derive(Clone, Debug, Default, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Progress {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub done: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub total: u64,
}

pub struct Devices {
    path: PathBuf,
    saved: Mutex<Saved>,
    near: Mutex<Vec<Place>>,
    finder: Mutex<Option<Finder>>,
    stop: AtomicBool,
}

impl Devices {
    pub fn open(path: PathBuf) -> Self {
        let saved = store::read(&path).unwrap_or_default();
        Self {
            path,
            saved: Mutex::new(saved),
            near: Mutex::default(),
            finder: Mutex::default(),
            stop: AtomicBool::new(false),
        }
    }

    /// Known ones first.
    pub fn list(&self) -> Vec<DeviceInfo> {
        let near = lock(&self.near);
        let saved = lock(&self.saved);
        let here = |name: &str| near.iter().find(|it| it.name == name);
        let info = |place: &Place, known, near| DeviceInfo {
            name: place.name.clone(),
            address: place.address.clone(),
            protocol: place.protocol.clone(),
            known,
            near,
        };
        let known = saved.devices.values().map(|it| {
            let here = here(&it.place.name);
            info(here.unwrap_or(&it.place), true, here.is_some())
        });
        let new = near
            .iter()
            .filter(|it| !saved.devices.contains_key(&it.name))
            .map(|it| info(it, false, true));
        known.chain(new).collect()
    }

    /// Looks for devices, or stops looking.
    pub fn watch(
        &self,
        on: bool,
        catalog: &Catalog,
        found: impl Fn(Vec<Place>) + Send + Sync + 'static,
    ) {
        let services = catalog
            .devices
            .iter()
            .map(|it| (it.service.clone(), it.protocol.clone()));
        let finder = if on {
            Finder::start(services, found)
        } else {
            None
        };
        *lock(&self.finder) = finder;
    }

    pub fn arrived(&self, places: Vec<Place>) {
        *lock(&self.near) = places;
    }

    pub fn pair(&self, place: &Place, show_code: &mut dyn FnMut(&str)) -> Result<()> {
        let id = {
            let mut saved = lock(&self.saved);
            if saved.id.is_empty() {
                saved.id = studio_link::new_id();
            }
            saved.id.clone()
        };
        let (name, access) = studio_link::pair(place, &id, NAME, show_code)?;
        let mut place = place.clone();
        if !name.is_empty() {
            place.name = name;
        }
        let mut saved = lock(&self.saved);
        saved
            .devices
            .insert(place.name.clone(), Known { place, access });
        store::write_secret(&self.path, &*saved)
    }

    pub fn forget(&self, name: &str) -> Result<()> {
        let mut saved = lock(&self.saved);
        saved.devices.remove(name);
        store::write_secret(&self.path, &*saved)
    }

    fn link(&self, name: &str) -> Result<Box<dyn studio_link::Link>> {
        let known = lock(&self.saved).devices.get(name).cloned();
        let known = known.ok_or(Error::NotFound)?;
        let near = lock(&self.near).iter().find(|it| it.name == name).cloned();
        Ok(studio_link::open(
            &near.unwrap_or(known.place),
            &known.access,
        )?)
    }

    pub fn recordings(&self, name: &str, library: &Library) -> Result<Vec<RemoteInfo>> {
        let mut found: Vec<RemoteInfo> = self
            .link(name)?
            .recordings()?
            .into_iter()
            .map(|it| {
                let own = own_id(name, &it.id, it.created);
                let (known, folder) = (library.has(&own), library.files(&own));
                // The others may change later, which alone is nothing to copy for.
                let files = it.files.iter().filter(|it| it.grows || !known);
                let missing = files.map(|it| it.missing(&folder.join(&it.path)));
                RemoteInfo {
                    created: it.created,
                    active: it.active,
                    laps: it.laps.len() as u32,
                    best: it.laps.iter().map(|it| it.1 - it.0).reduce(f64::min),
                    distance: it.distance,
                    missing: missing.sum(),
                    copied: known.then_some(own),
                    name: it.name,
                    id: it.id,
                }
            })
            .collect();
        found.sort_by(|a, b| b.created.total_cmp(&a.created));
        Ok(found)
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    /// Copies recordings and lets the library take them one by one. What an earlier copy
    /// already got does not come again, so one that is still recording can come
    /// in parts.
    pub fn copy(
        &self,
        name: &str,
        ids: &[String],
        library: &Library,
        progress: &mut dyn FnMut(&Progress),
        add: &mut dyn FnMut(&str, About) -> Result<()>,
    ) -> Result<()> {
        self.stop.store(false, Ordering::Relaxed);
        let link = self.link(name)?;
        let mut wanted = link.recordings()?;
        wanted.retain(|it| ids.contains(&it.id));
        let wanted = wanted.into_iter().map(|it| {
            let id = own_id(name, &it.id, it.created);
            let folder = library.files(&id);
            (id, folder, it)
        });
        let wanted: Vec<_> = wanted.collect();
        let missing = wanted.iter().flat_map(|(_, folder, it)| {
            let files = it.files.iter();
            files.map(|it| it.missing(&folder.join(&it.path)))
        });
        let mut state = Progress {
            done: 0,
            total: missing.sum(),
        };
        for (id, folder, recording) in wanted {
            for file in &recording.files {
                let to = folder.join(&file.path);
                let after = state.done + file.missing(&to);
                let mut count = |bytes| {
                    state.done += bytes;
                    progress(&state);
                    if self.stop.load(Ordering::Relaxed) {
                        ControlFlow::Break(())
                    } else {
                        ControlFlow::Continue(())
                    }
                };
                link.fetch(file, &to, &mut count)?;
                state.done = after;
            }
            let mut about = library.get(&id).unwrap_or_else(|_| About {
                name: recording.name,
                created: recording.created,
                device: Some(name.to_owned()),
                ..About::default()
            });
            about.laps = recording.laps;
            // One that never got anything to record is not worth a stop.
            match add(&id, about) {
                Ok(()) | Err(Error::NotARecording) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }
}

/// The same however a recording comes. Devices use an ID again once its session
/// is deleted.
pub fn own_id(device: &str, id: &str, created: f64) -> String {
    let mut hash = Sha256::new();
    hash.update(format!("{device}/{id}/{created}"));
    format!("{}_{}", date(created), short(hash))
}
