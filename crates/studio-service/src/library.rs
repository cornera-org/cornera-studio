//! The sessions on this computer. Each has a folder with its files as they
//! came, and next to them `session.json` with what people add and what this
//! program worked out.

use crate::store::{self, check_id, lock};
use crate::tracks::Tracks;
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{self, BufWriter};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use studio_engine::catalog::Converter;
use studio_engine::{Catalog, Choice, Lap, Session, World, alfano, foreign};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

/// A new one makes every summary come again.
const SUMMARY: u32 = 3;
const ABOUT: &str = "session.json";
const FILES: &str = "files";
/// The IDs of sessions that came from a device and were deleted here.
const DELETED: &str = "deleted.json";
/// Of the archives that this program makes. Inside, it is an ordinary zip.
pub const ARCHIVE: &str = "zip";
/// How many archives may be in one another. One could contain itself.
const NESTED: u8 = 3;
/// How much two sources may differ on a lap time and still mean the same lap.
const SAME_LAP: f64 = 0.1;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct About {
    pub name: String,
    pub notes: String,
    pub vehicle: Option<String>,
    /// Unix time in seconds.
    pub created: f64,
    /// Then it is the time of day at the place, as if that was UTC.
    pub local_time: bool,
    /// The logger that it comes from, if that is known.
    pub device: Option<String>,
    /// As the logger timed them: start and end, in seconds since the beginning.
    pub laps: Vec<(f64, f64)>,
    /// Which one of a replay. The first one is that of the player.
    pub car: usize,
    pub summary: Option<Summary>,
}

/// So that the list of sessions does not have to open them.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Summary {
    version: u32,
    /// In seconds.
    pub duration: f64,
    /// In metres.
    pub distance: Option<f64>,
    /// In km/h.
    pub top_speed: Option<f64>,
    pub track: Option<String>,
    pub laps: Vec<Lap>,
    /// Driven in a game.
    pub simulated: bool,
    /// All that the recording has. A real one has none.
    pub cars: Vec<String>,
    /// Of the game's track, found by its shape.
    pub place: Option<World>,
}

impl About {
    /// What was worked out does not count, unless it is wanted.
    fn choice(&self) -> Choice {
        Choice {
            car: self.car,
            place: None,
        }
    }
}

pub struct Library {
    path: PathBuf,
    sessions: Mutex<BTreeMap<String, About>>,
    deleted: Mutex<BTreeSet<String>>,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Imported {
    pub added: Vec<String>,
    /// Already in the library.
    pub known: Vec<String>,
    /// Of the added ones, those that are probably in the library twice now.
    pub alike: Vec<String>,
    /// Names of the others, and why.
    pub failed: Vec<(String, Error)>,
}

impl Library {
    pub fn open(path: PathBuf) -> Result<Self> {
        fs::create_dir_all(&path)?;
        let mut sessions = BTreeMap::new();
        for entry in fs::read_dir(&path)?.flatten() {
            let about = store::read(&entry.path().join(ABOUT));
            if let (Some(id), Some(about)) = (entry.file_name().to_str(), about) {
                sessions.insert(id.to_owned(), about);
            }
        }
        let deleted = store::read(&path.join(DELETED)).unwrap_or_default();
        Ok(Self {
            path,
            sessions: Mutex::new(sessions),
            deleted: Mutex::new(deleted),
        })
    }

    pub fn all(&self) -> Vec<(String, About)> {
        let sessions = lock(&self.sessions);
        sessions
            .iter()
            .map(|(id, it)| (id.clone(), it.clone()))
            .collect()
    }

    pub fn get(&self, id: &str) -> Result<About> {
        lock(&self.sessions).get(id).cloned().ok_or(Error::NotFound)
    }

    pub fn has(&self, id: &str) -> bool {
        lock(&self.sessions).contains_key(id)
    }

    /// Where its recordings are.
    pub fn files(&self, id: &str) -> PathBuf {
        self.path.join(id).join(FILES)
    }

    pub fn change(&self, id: &str, change: impl FnOnce(&mut About)) -> Result<()> {
        let mut sessions = lock(&self.sessions);
        let about = sessions.get_mut(id).ok_or(Error::NotFound)?;
        change(about);
        store::write(&self.path.join(id).join(ABOUT), about)
    }

    pub fn delete(&self, id: &str) -> Result<()> {
        let about = lock(&self.sessions).remove(id).ok_or(Error::NotFound)?;
        fs::remove_dir_all(self.path.join(id))?;
        if about.device.is_some() {
            let mut deleted = lock(&self.deleted);
            deleted.insert(id.to_owned());
            store::write(&self.path.join(DELETED), &*deleted)?;
        }
        Ok(())
    }

    /// Whether somebody wanted it to go. Copying it again makes up for that.
    pub fn was_deleted(&self, id: &str) -> bool {
        lock(&self.deleted).contains(id)
    }

    /// Takes a session whose files are in place, and looks at it.
    pub fn add(&self, id: &str, about: About, catalog: &Catalog, tracks: &Tracks) -> Result<()> {
        check_id(id)?;
        let session = Session::open(&self.files(id), catalog, &about.choice())?;
        lock(&self.sessions).insert(id.to_owned(), about);
        let mut deleted = lock(&self.deleted);
        if deleted.remove(id) {
            store::write(&self.path.join(DELETED), &*deleted)?;
        }
        drop(deleted);
        self.summarize(id, session, catalog, tracks)
    }

    /// Its recordings, where they belong on earth.
    pub fn read(&self, id: &str, catalog: &Catalog) -> Result<Session> {
        let about = self.get(id)?;
        let choice = Choice {
            place: about.summary.as_ref().and_then(|it| it.place),
            ..about.choice()
        };
        Session::open(&self.files(id), catalog, &choice).map_err(Error::from)
    }

    /// Works out again what the list shows.
    pub fn renew(&self, id: &str, catalog: &Catalog, tracks: &Tracks) -> Result<()> {
        let session = Session::open(&self.files(id), catalog, &self.get(id)?.choice())?;
        self.summarize(id, session, catalog, tracks)
    }

    /// Makes a session of another car in the same replay, or finds it.
    pub fn add_car(
        &self,
        id: &str,
        car: usize,
        catalog: &Catalog,
        tracks: &Tracks,
    ) -> Result<String> {
        let about = self.get(id)?;
        let cars = about.summary.map(|it| it.cars).unwrap_or_default();
        let name = cars.get(car).ok_or(Error::NotFound)?.clone();
        let first = id.strip_suffix(&suffix(about.car)).unwrap_or(id);
        let other = format!("{first}{}", suffix(car));
        if self.has(&other) {
            return Ok(other);
        }
        let folder = self.workspace()?;
        link(&self.files(id), &folder.0.join(FILES))?;
        fs::rename(&folder.0, self.path.join(&other))?;
        let about = About {
            name,
            created: about.created,
            local_time: about.local_time,
            car,
            ..About::default()
        };
        self.add(&other, about, catalog, tracks)?;
        Ok(other)
    }

    /// Works out what the list shows. A track that is not known yet is learned.
    fn summarize(
        &self,
        id: &str,
        mut session: Session,
        catalog: &Catalog,
        tracks: &Tracks,
    ) -> Result<()> {
        let about = self.get(id)?;
        let place = tracks.place(&session);
        if place.is_some() {
            let choice = Choice {
                place,
                ..about.choice()
            };
            session = Session::open(&self.files(id), catalog, &choice)?;
        }
        let timed = if about.laps.is_empty() {
            &session.laps
        } else {
            &about.laps
        };
        let given = numbered(timed, session.end());
        let path = session.path();
        let game = session.simulation.as_ref();
        let found = path.as_ref().and_then(|it| {
            tracks.recognize(
                it,
                &given,
                game.map(|it| it.track.as_str()),
                session.track.as_deref(),
            )
        });
        let (track, laps) = match found {
            Some((track, cut)) => (Some(track), agree(&given, cut)),
            None => (None, given),
        };
        let top_speed = session.speed().and_then(|speed| {
            let values = speed.values.iter().copied().filter(|it| !it.is_nan());
            values.reduce(f64::max)
        });
        let summary = Summary {
            version: SUMMARY,
            duration: session.end(),
            distance: path.map(|it| it.length()),
            top_speed,
            track,
            laps,
            simulated: game.is_some(),
            cars: game.map(|it| it.cars.clone()).unwrap_or_default(),
            place,
        };
        self.change(id, |it| {
            if it.created == 0.0 {
                it.created = session.created.unwrap_or(0.0);
            }
            it.summary = Some(summary);
        })
    }

    /// The ones whose summary is missing, from an older version, or for a track
    /// that is gone.
    pub fn stale(&self, tracks: &Tracks) -> Vec<String> {
        let fresh = |it: &About| {
            it.summary.as_ref().is_some_and(|it| {
                it.version == SUMMARY && it.track.as_ref().is_none_or(|it| tracks.has(it))
            })
        };
        let sessions = lock(&self.sessions);
        let stale = sessions.iter().filter(|(_, it)| !fresh(it));
        stale.map(|(id, _)| id.clone()).collect()
    }

    /// Copies recordings of any kind into the library: files, folders with one
    /// or many sessions, and archives of them.
    pub fn import(&self, paths: &[PathBuf], catalog: &Catalog, tracks: &Tracks) -> Imported {
        let mut imported = Imported::default();
        for path in paths {
            if let Err(error) = self.import_one(path, catalog, tracks, &mut imported, 0) {
                let name = path.file_name().unwrap_or(path.as_os_str());
                let name = name.to_string_lossy().into_owned();
                imported.failed.push((name, error));
            }
        }
        imported
    }

    fn import_one(
        &self,
        path: &Path,
        catalog: &Catalog,
        tracks: &Tracks,
        imported: &mut Imported,
        nested: u8,
    ) -> Result<()> {
        let extension = path
            .extension()
            .map(|it| it.to_string_lossy().to_lowercase());
        let extension = extension.unwrap_or_default();
        let converter = catalog
            .converters
            .iter()
            .find(|it| it.extensions.contains(&extension));
        if path.is_dir() {
            let mut found = Vec::new();
            recordings(path, catalog, &mut found)?;
            let count = |it: &Imported| it.added.len() + it.known.len() + it.failed.len();
            let before = count(imported);
            for from in found {
                let taken = if from.is_dir() {
                    self.take(&from, catalog, tracks, imported)
                } else {
                    self.import_one(&from, catalog, tracks, imported, nested)
                };
                match taken {
                    // A folder may have anything else in it, too.
                    Ok(()) | Err(Error::NotARecording) => {}
                    Err(error) => {
                        let name = from.file_name().unwrap_or_default().to_string_lossy();
                        imported.failed.push((name.into_owned(), error));
                    }
                }
            }
            if count(imported) == before {
                return Err(Error::NotARecording);
            }
            Ok(())
        } else if extension == ARCHIVE {
            let mut archive = ZipArchive::new(File::open(path)?)?;
            let any = archive
                .file_names()
                .any(|it| it.is_ok_and(|it| wanted(Path::new(&*it), catalog)));
            if nested == NESTED || !any {
                return Err(Error::NotARecording);
            }
            let folder = self.workspace()?;
            archive.extract(&folder.0)?;
            self.import_one(&folder.0, catalog, tracks, imported, nested + 1)
        } else if let Some(converter) = converter {
            let folder = self.workspace()?;
            convert(converter, path, &folder.0)?;
            self.take(&folder.0, catalog, tracks, imported)
        } else {
            self.take(path, catalog, tracks, imported)
        }
    }

    /// Copies one session.
    fn take(
        &self,
        from: &Path,
        catalog: &Catalog,
        tracks: &Tracks,
        imported: &mut Imported,
    ) -> Result<()> {
        let folder = self.workspace()?;
        let inside = folder.0.join(FILES);
        fs::create_dir_all(&inside)?;
        if from.is_dir() {
            copy(from, &inside)?;
        } else {
            let name = from.file_name().ok_or(Error::NotARecording)?;
            fs::copy(from, inside.join(name))?;
        }
        // One of this program's own archives brings what people wrote, too.
        let own = from.ancestors().skip(1).take(2).find_map(|it| {
            let id = it.file_name()?.to_str().filter(|it| check_id(it).is_ok())?;
            Some((id.to_owned(), store::read::<About>(&it.join(ABOUT))?))
        });
        let (id, mut about) = own.map_or((None, About::default()), |(id, it)| (Some(id), it));
        let session = Session::open(&inside, catalog, &about.choice())?;
        if about.created == 0.0 {
            about.created = session.created.unwrap_or_else(|| modified(from));
            about.local_time = session.local_time && session.created.is_some();
        }
        if about.name.is_empty() {
            if let Some(name) = session.name.as_deref().filter(|it| !it.is_empty()) {
                about.name = name.to_owned();
            } else if from.is_file() {
                let name = from.file_stem().unwrap_or_default();
                about.name = name.to_string_lossy().into_owned();
                let own = from.extension().is_some_and(|it| it == "ocf");
                if own && about.name.parse::<u64>().is_ok() {
                    // That is the number of a part, not the name of a session.
                    about.name.clear();
                }
            }
        }
        let id = match id {
            Some(id) => id,
            None => format!("{}_{}", date(about.created), fingerprint(&inside)?),
        };
        if self.has(&id) {
            imported.known.push(id);
            return Ok(());
        }
        fs::rename(&folder.0, self.path.join(&id))?;
        lock(&self.sessions).insert(id.clone(), about);
        self.summarize(&id, session, catalog, tracks)?;
        if self.has_alike(&id) {
            imported.alike.push(id.clone());
        }
        imported.added.push(id);
        Ok(())
    }

    /// Whether another one is probably the same drive, from other files.
    fn has_alike(&self, id: &str) -> bool {
        let sessions = lock(&self.sessions);
        let Some(this) = sessions.get(id) else {
            return false;
        };
        let mut others = sessions.iter().filter(|(other, _)| *other != id);
        others.any(|(_, it)| alike(this, it))
    }

    /// A folder on the same disk that is gone afterwards.
    fn workspace(&self) -> Result<Workspace> {
        // The clock of a browser stands still for a while, so there is a number, too.
        static COUNT: AtomicU64 = AtomicU64::new(0);
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let now = now.unwrap_or_default().as_nanos();
        let name = format!(".new-{now}-{}", COUNT.fetch_add(1, Ordering::Relaxed));
        let path = self.path.join(name);
        fs::create_dir_all(&path)?;
        Ok(Workspace(path))
    }

    /// Writes sessions into one archive, with everything that belongs to them.
    pub fn export(&self, ids: &[String], to: &Path) -> Result<()> {
        let mut archive = ZipWriter::new(BufWriter::new(File::create(to)?));
        for id in ids {
            self.get(id)?;
            put(&mut archive, &self.path.join(id), id)?;
        }
        archive.finish()?;
        Ok(())
    }
}

struct Workspace(PathBuf);

impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn put(archive: &mut ZipWriter<BufWriter<File>>, folder: &Path, name: &str) -> Result<()> {
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        let inside = format!(
            "{name}/{}",
            path.file_name().unwrap_or_default().to_string_lossy()
        );
        if path.is_dir() {
            put(archive, &path, &inside)?;
            continue;
        }
        // Blocks of Avro are compressed already.
        let packed = path
            .extension()
            .is_some_and(|it| it == "ocf" || it == "avro");
        let method = if packed {
            CompressionMethod::Stored
        } else {
            CompressionMethod::Deflated
        };
        let options = SimpleFileOptions::default()
            .compression_method(method)
            .large_file(path.metadata()?.len() >= u64::from(u32::MAX));
        archive.start_file(inside, options)?;
        io::copy(&mut File::open(&path)?, archive)?;
    }
    Ok(())
}

fn stream(path: &Path) -> bool {
    path.extension()
        .is_some_and(|it| it == "ocf" || it == "avro")
}

/// Whether the name is one of something to import.
fn wanted(path: &Path, catalog: &Catalog) -> bool {
    let extension = path.extension().unwrap_or_default();
    let extension = extension.to_string_lossy().to_lowercase();
    let mut converters = catalog.converters.iter();
    stream(path)
        || foreign::reads(path)
        || extension == ARCHIVE
        || converters.any(|it| it.extensions.contains(&extension))
}

/// The outermost folders that are one session each: with streams in them, or in
/// their own folders. Archives and files of other programs come one by one.
fn recordings(folder: &Path, catalog: &Catalog, found: &mut Vec<PathBuf>) -> Result<()> {
    let mut entries: Vec<PathBuf> = fs::read_dir(folder)?
        .map(|it| Ok(it?.path()))
        .collect::<io::Result<_>>()?;
    entries.sort();
    let streams = |it: &PathBuf| {
        let inside = fs::read_dir(it).into_iter().flatten().flatten();
        it.is_dir() && inside.map(|it| it.path()).any(|it| stream(&it))
    };
    if entries.iter().any(|it| stream(it) || streams(it)) || alfano::is_folder(folder) {
        found.push(folder.to_owned());
        return Ok(());
    }
    for path in entries {
        if path.is_dir() {
            recordings(&path, catalog, found)?;
        } else if wanted(&path, catalog) {
            found.push(path);
        }
    }
    Ok(())
}

fn copy(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let path = entry?.path();
        let target = to.join(path.file_name().unwrap_or_default());
        if path.is_dir() {
            copy(&path, &target)?;
        } else if path.file_name().is_some_and(|it| it != ABOUT) {
            fs::copy(&path, target)?;
        }
    }
    Ok(())
}

/// Nobody changes recordings, so that two sessions can share them on the disk.
fn link(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let path = entry?.path();
        let target = to.join(path.file_name().unwrap_or_default());
        if path.is_dir() {
            link(&path, &target)?;
        } else if fs::hard_link(&path, &target).is_err() {
            fs::copy(&path, target)?;
        }
    }
    Ok(())
}

/// After the ID of the first car, for the others.
fn suffix(car: usize) -> String {
    if car == 0 {
        String::new()
    } else {
        format!("_car{car}")
    }
}

/// Lets another program read what this one cannot. The original stays next to
/// what it makes.
fn convert(converter: &Converter, input: &Path, folder: &Path) -> Result<()> {
    let name = input.file_name().ok_or(Error::NotARecording)?;
    let copy = folder.join(name);
    fs::copy(input, &copy)?;
    let output = copy.with_extension(&converter.output);
    let fill = |part: &String| {
        part.replace("{input}", &copy.to_string_lossy())
            .replace("{output}", &output.to_string_lossy())
    };
    let mut parts = converter.command.iter().map(fill);
    let program = parts.next().ok_or(Error::Converter)?;
    let done = std::process::Command::new(program)
        .args(parts)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|_| Error::Converter)?;
    if done.status.success() && output.exists() {
        Ok(())
    } else {
        Err(Error::Converter)
    }
}

fn numbered(laps: &[(f64, f64)], end: f64) -> Vec<Lap> {
    let good = laps
        .iter()
        .filter(|(start, stop)| stop > start && *stop <= end + 1.0);
    good.zip(1..)
        .map(|(&(start, end), number)| Lap { number, start, end })
        .collect()
}

/// The logger's own times of the laps that it has too, so that everybody shows
/// the same ones.
fn agree(given: &[Lap], cut: Vec<Lap>) -> Vec<Lap> {
    let same =
        |a: &Lap, b: &Lap| (a.start - b.start).abs() < SAME_LAP && (a.end - b.end).abs() < SAME_LAP;
    let own = |lap: Lap| {
        let found = given.iter().find(|it| same(it, &lap));
        found.map_or(lap, |it| Lap {
            number: lap.number,
            ..*it
        })
    };
    cut.into_iter().map(own).collect()
}

/// Whether both are probably the same drive: exported twice, or in two formats.
/// Two loggers in one car differ by more than this.
fn alike(a: &About, b: &About) -> bool {
    const DAY: f64 = 86_400.0;
    let apart = (a.created - b.created).abs();
    let (Some(one), Some(other)) = (&a.summary, &b.summary) else {
        return false;
    };
    if apart > DAY || one.track != other.track || one.simulated != other.simulated {
        return false;
    }
    let close = |a: f64, b: f64, most: f64| (a - b).abs() <= most;
    let speeds = one.top_speed.zip(other.top_speed);
    if apart < 60.0
        && close(one.duration, other.duration, 0.05)
        && speeds.is_none_or(|(a, b)| close(a, b, 0.1))
    {
        return true;
    }
    // One of them may lack the beginning or the end.
    let times = |it: &Summary| -> Vec<f64> { it.laps.iter().map(|it| it.end - it.start).collect() };
    let (mut few, mut many) = (times(one), times(other));
    if few.len() > many.len() {
        std::mem::swap(&mut few, &mut many);
    }
    let same = |part: &[f64]| part.iter().zip(&few).all(|(a, b)| close(*a, *b, 0.02));
    few.len() >= 3 && many.windows(few.len()).any(same)
}

fn modified(path: &Path) -> f64 {
    let time = path.metadata().and_then(|it| it.modified()).ok();
    time.and_then(|it| it.duration_since(UNIX_EPOCH).ok())
        .map_or(0.0, |it| it.as_secs_f64())
}

/// The same for the same files, wherever they come from.
fn fingerprint(folder: &Path) -> Result<String> {
    fn add(hash: &mut Sha256, folder: &Path) -> io::Result<()> {
        let mut entries: Vec<PathBuf> = fs::read_dir(folder)?
            .map(|it| Ok(it?.path()))
            .collect::<io::Result<_>>()?;
        entries.sort();
        for path in entries {
            hash.update(path.file_name().unwrap_or_default().as_encoded_bytes());
            if path.is_dir() {
                add(hash, &path)?;
            } else {
                hash.update(fs::read(&path)?);
            }
        }
        Ok(())
    }
    let mut hash = Sha256::new();
    add(&mut hash, folder)?;
    Ok(short(hash))
}

pub fn short(hash: Sha256) -> String {
    let hash = hash.finalize();
    hash[..6].iter().map(|it| format!("{it:02x}")).collect()
}

/// Such as "2026-12-24", for the names of folders.
pub fn date(unix: f64) -> String {
    // From days to a date, by Howard Hinnant (public domain).
    let days = (unix / 86400.0).floor() as i64 + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let part = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * part + 2) / 5 + 1;
    let month = if part < 10 { part + 3 } else { part - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(date(0.0), "1970-01-01");
        assert_eq!(date(951_782_400.0), "2000-02-29");
        assert_eq!(date(1_798_070_400.0), "2026-12-24");
    }

    #[test]
    fn prefers_the_laps_of_the_logger() {
        let laps = |shift: f64| numbered(&[(10.0 + shift, 80.0), (80.0, 150.0 + shift)], 1000.0);
        assert_eq!(agree(&laps(0.05), laps(0.0)), laps(0.05));
        assert_eq!(agree(&laps(0.5), laps(0.0)), laps(0.0));
        assert_eq!(agree(&[], laps(0.0)), laps(0.0));
    }
}
