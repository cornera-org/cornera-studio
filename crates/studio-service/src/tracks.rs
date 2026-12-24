//! The tracks of the user. A new one is learned from the first session on it.

use crate::Result;
use crate::store::Folder;
use std::path::PathBuf;
use studio_engine::geo::{Path, distance};
use studio_engine::{Lap, Track, laps};

/// Race tracks of the world from Wikidata (CC0), the same as in the phone app:
/// name, latitude and longitude.
const CIRCUITS: &str = include_str!("../data/circuits.json");
/// How far a session may be from the middle of a circuit.
const NEAR: f64 = 4000.0;
/// A track further away than this need not be tried.
const FAR: f64 = 20_000.0;

pub struct Tracks {
    folder: Folder<Track>,
}

impl Tracks {
    pub fn open(path: PathBuf) -> Result<Self> {
        let folder = Folder::open(path)?;
        Ok(Self { folder })
    }

    pub fn all(&self) -> Vec<Track> {
        self.folder.all()
    }

    pub fn get(&self, id: &str) -> Option<Track> {
        self.folder.get(id)
    }

    pub fn has(&self, id: &str) -> bool {
        self.get(id).is_some()
    }

    pub fn save(&self, track: Track) -> Result<()> {
        self.folder.save(&track.id.clone(), track)
    }

    pub fn delete(&self, id: &str) -> Result<()> {
        self.folder.delete(id)
    }

    /// The track of a path and its laps there, or a new one if it goes around a
    /// circuit that is not known yet. The laps of the logger tell where its
    /// finish line is.
    pub fn recognize(&self, path: &Path, given: &[Lap]) -> Option<(String, Vec<Lap>)> {
        let known = self.all().into_iter().filter_map(|track| {
            let line = track.measured()?;
            let there = line.localize(path);
            // Its first point is where the metres of the track begin.
            let near = there
                .points
                .iter()
                .step_by(200)
                .any(|it| it[0].hypot(it[1]) < FAR);
            let laps = if near { line.laps(&there) } else { Vec::new() };
            (!laps.is_empty()).then_some((track.id, laps))
        });
        known
            .max_by_key(|(_, laps)| laps.len())
            .or_else(|| self.learn(path, given))
    }

    fn learn(&self, path: &Path, given: &[Lap]) -> Option<(String, Vec<Lap>)> {
        let found = if given.is_empty() {
            laps::cut(path, &laps::learn(path)?)
        } else {
            given.to_vec()
        };
        let best = found
            .iter()
            .min_by(|a, b| a.duration().total_cmp(&b.duration()))?;
        let name = circuit(path, best).unwrap_or_default();
        let track = Track::from_lap(self.free_id(&name), name, path, best)?;
        let line = track.measured()?;
        let laps = line.laps(&line.localize(path));
        let id = track.id.clone();
        self.save(track).ok()?;
        Some((id, laps))
    }

    fn free_id(&self, name: &str) -> String {
        let letters = |it: char| if it.is_ascii_alphanumeric() { it } else { '-' };
        let id: String = name.to_lowercase().chars().map(letters).take(40).collect();
        let id = id.trim_matches('-');
        let id = if id.is_empty() { "track" } else { id };
        (1..)
            .map(|it| {
                if it == 1 {
                    id.to_owned()
                } else {
                    format!("{id}-{it}")
                }
            })
            .find(|it| !self.has(it))
            .unwrap_or_default()
    }
}

/// The name of the nearest one.
fn circuit(path: &Path, lap: &Lap) -> Option<String> {
    let circuits: Vec<(String, f64, f64)> = serde_json::from_str(CIRCUITS).ok()?;
    let (_, points) = path.part(lap.start, lap.end);
    let middle = [0, 1].map(|axis| {
        let sum: f64 = points.iter().map(|it| it[axis]).sum();
        sum / points.len() as f64
    });
    let away = |lat, lon| distance(path.frame.point(lat, lon), middle);
    circuits
        .into_iter()
        .map(|(name, lat, lon)| (name, away(lat, lon)))
        .filter(|(_, away)| *away < NEAR)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(name, _)| name)
}
