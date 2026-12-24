//! Aerial images under the map. They come from the servers in the catalog, and
//! stay here for as long as those allow, so that a map is there at once, and
//! where the licence lets it, also at a track without a network.

use crate::store::{self, check_id, lock};
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};
use studio_engine::catalog::Imagery;
use studio_link::web;

/// To find out whether a server has a place at all.
const PROBE: u8 = 16;
/// Some servers send an empty image for places they do not have. No photograph
/// of this size takes so few bytes.
const EMPTY: usize = 2000;
/// For those whose licence lets them be kept, if the server does not tell.
const KEPT: Duration = Duration::from_secs(30 * 86400);

/// One image of a map: the usual squares of 256 pixels in web Mercator.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Square {
    pub z: u8,
    pub x: u32,
    pub y: u32,
}

impl Square {
    pub fn around(lat: f64, lon: f64, z: u8) -> Self {
        let size = f64::from(1u32 << z.min(30));
        let north = lat.to_radians().tan().asinh() / std::f64::consts::PI;
        let place = |part: f64| (part.clamp(0.0, 1.0) * size).min(size - 1.0) as u32;
        Self {
            z,
            x: place((lon + 180.0) / 360.0),
            y: place((1.0 - north) / 2.0),
        }
    }
}

pub struct Images {
    folder: PathBuf,
    keys_file: PathBuf,
    /// Of servers that want one, by their ID.
    keys: Mutex<BTreeMap<String, String>>,
}

impl Images {
    pub fn open(folder: PathBuf, keys_file: PathBuf) -> Self {
        Self {
            keys: Mutex::new(store::read(&keys_file).unwrap_or_default()),
            folder,
            keys_file,
        }
    }

    /// The servers that people have a key for.
    pub fn known(&self) -> Vec<String> {
        lock(&self.keys).keys().cloned().collect()
    }

    pub fn save_key(&self, id: &str, key: &str) -> Result<()> {
        let mut keys = lock(&self.keys);
        if key.is_empty() {
            keys.remove(id);
        } else {
            keys.insert(id.to_owned(), key.to_owned());
        }
        store::write_secret(&self.keys_file, &*keys)
    }

    /// The first one from the end that has images of a place, so that those
    /// that people add go before the others.
    pub fn find<'a>(&self, all: &'a [Imagery], lat: f64, lon: f64) -> Result<&'a Imagery> {
        let mut problem = Error::NotFound;
        for source in all.iter().rev().filter(|it| covers(it, lat, lon)) {
            let square = Square::around(lat, lon, PROBE.min(source.finest));
            match self.get(source, square) {
                Ok(image) if image.len() > EMPTY => return Ok(source),
                Ok(_) | Err(Error::NotFound) => {}
                Err(error) => problem = error,
            }
        }
        Err(problem)
    }

    pub fn get(&self, source: &Imagery, square: Square) -> Result<Vec<u8>> {
        check_id(&source.id)?;
        let Square { z, x, y } = square;
        let file = self
            .folder
            .join(&source.id)
            .join(format!("{z}-{x}-{y}.image"));
        // The files are from the time until which they are good.
        let until = file.metadata().and_then(|it| it.modified());
        if until.is_ok_and(|it| it > SystemTime::now()) {
            return Ok(fs::read(&file)?);
        }
        if !source.keep {
            let _ = fs::remove_file(&file);
        }
        let url = self.url(source, square).ok_or(Error::NotFound)?;
        let image = match web::image(&url) {
            Ok(image) => image,
            Err(studio_link::Error::NotThere) => return Err(Error::NotFound),
            Err(error) => {
                let old = source.keep.then(|| fs::read(&file).ok()).flatten();
                return old.ok_or_else(|| error.into());
            }
        };
        let fresh = if source.keep {
            image.fresh.max(KEPT)
        } else {
            image.fresh
        };
        if !fresh.is_zero() {
            // It is there without the copy, too.
            let _ = keep(&file, &image.bytes, SystemTime::now() + fresh);
        }
        Ok(image.bytes)
    }

    fn url(&self, source: &Imagery, Square { z, x, y }: Square) -> Option<String> {
        let mut url = source.url.clone();
        if source.wants_key() {
            url = url.replace("{key}", lock(&self.keys).get(&source.id)?);
        }
        for (name, value) in [("{z}", u32::from(z)), ("{x}", x), ("{y}", y)] {
            url = url.replace(name, &value.to_string());
        }
        Some(url)
    }
}

fn covers(source: &Imagery, lat: f64, lon: f64) -> bool {
    source.area.is_none_or(|[south, west, north, east]| {
        (south..=north).contains(&lat) && (west..=east).contains(&lon)
    })
}

/// Many can come at the same time, and the same one twice.
fn keep(file: &std::path::Path, bytes: &[u8], until: SystemTime) -> std::io::Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    let next = file.with_extension(format!("{}.tmp", NEXT.fetch_add(1, Ordering::Relaxed)));
    fs::write(&next, bytes)?;
    File::options()
        .write(true)
        .open(&next)?
        .set_modified(until)?;
    fs::rename(next, file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_square_of_a_place() {
        let square = Square::around(46.8625, 3.1636, 18);
        assert_eq!((square.x, square.y), (133_375, 92_349));
        let edge = Square::around(90.0, 180.0, 2);
        assert_eq!((edge.x, edge.y), (3, 0));
    }
}
