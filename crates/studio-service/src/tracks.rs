//! The tracks of the user. A new one is learned from the first session on it.

use crate::Result;
use crate::store::Folder;
use std::path::PathBuf;
use studio_engine::geo::{Path, Point, distance};
use studio_engine::track::Line;
use studio_engine::{Lap, Session, Track, World, laps};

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
    ///
    /// Tracks that came from a game are only for games, which tell the name.
    pub fn recognize(
        &self,
        path: &Path,
        given: &[Lap],
        game: Option<&str>,
        hint: Option<&str>,
    ) -> Option<(String, Vec<Lap>)> {
        let usable = self.all().into_iter();
        let usable = usable.filter(|it| game.is_some() || !it.simulated);
        let known = usable.filter_map(|track| {
            let line = track.measured()?;
            let there = line.localize(path);
            // Its first point is where the metres of the track begin.
            let near = there
                .points
                .iter()
                .step_by(200)
                .any(|it| it[0].hypot(it[1]) < FAR);
            let laps = if near { line.laps(&there) } else { Vec::new() };
            (!laps.is_empty()).then_some((track, laps))
        });
        known
            .max_by_key(|(track, laps)| (laps.len(), !track.simulated))
            .map(|(track, laps)| (track.id, laps))
            .or_else(|| self.learn(path, given, game, hint))
    }

    /// Where a game's track is, if nobody has told: on the known one with the
    /// same shape.
    pub fn place(&self, session: &Session) -> Option<World> {
        let game = session.simulation.as_ref().filter(|it| !it.placed)?;
        let path = session.path()?;
        let given = session.laps.iter().map(|&(start, end)| Lap {
            number: 0,
            start,
            end,
        });
        let lap = best(&path, &given.collect::<Vec<_>>())?;
        let (_, points) = path.part(lap.start, lap.end);
        let place = |it| game.world.point(path.frame.place(it));
        let points: Vec<Point> = points.into_iter().map(place).collect();
        let real = self.all().into_iter().filter(|it| !it.simulated);
        real.filter_map(|it| it.measured())
            .find_map(|it| World::matching(&points, &it))
    }

    fn learn(
        &self,
        path: &Path,
        given: &[Lap],
        game: Option<&str>,
        hint: Option<&str>,
    ) -> Option<(String, Vec<Lap>)> {
        let best = best(path, given)?;
        // What the logger calls it is better than the nearest one that is known.
        let name = hint.map(str::to_owned);
        let name = name.or_else(|| circuit(path, &best));
        let name = name.unwrap_or_else(|| game.unwrap_or_default().to_owned());
        let mut track = Track::from_lap(self.free_id(&name), name, path, &best)?;
        track.simulated = game.is_some();
        let line = track.measured()?;
        let laps = line.laps(&line.localize(path));
        let id = track.id.clone();
        self.save(track).ok()?;
        if game.is_none() {
            self.replace(&line);
        }
        Some((id, laps))
    }

    /// Forgets what games told about a track that is known now. Their sessions
    /// have to look for it again.
    fn replace(&self, real: &Line) {
        for track in self.all().into_iter().filter(|it| it.simulated) {
            let same = track
                .measured()
                .is_some_and(|it| World::matching(&it.points, real).is_some());
            if same {
                let _ = self.delete(&track.id);
            }
        }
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

/// The fastest lap, of those that the recording has or else of new ones.
fn best(path: &Path, given: &[Lap]) -> Option<Lap> {
    let found = if given.is_empty() {
        laps::cut(path, &laps::learn(path)?)
    } else {
        given.to_vec()
    };
    let faster = |a: &Lap, b: &Lap| a.duration().total_cmp(&b.duration());
    found.into_iter().min_by(faster)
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
