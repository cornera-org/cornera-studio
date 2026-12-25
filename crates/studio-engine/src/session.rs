//! A recorded session: all of its channels, read from the files as they came.

use crate::alfano;
use crate::avro::{self, Column, Table};
use crate::catalog::Catalog;
use crate::channel::Channel;
use crate::foreign::{self, Choice, Simulation};
use crate::geo::{Path, distance};
use crate::parallel::each;
use crate::units::Unit;
use crate::{Error, Result, lean};
use std::path::{Path as FilePath, PathBuf};
use std::sync::Arc;

/// A lap ends this close to where it began, in metres.
const AROUND: f64 = 50.0;

#[derive(Clone, Debug, Default)]
pub struct Session {
    pub channels: Vec<Channel>,
    /// When it began, as Unix time in seconds, if the recording tells.
    pub created: Option<f64>,
    /// As the recording has them: start and end, in seconds since it began.
    pub laps: Vec<(f64, f64)>,
    /// Session name from the recording, if any.
    pub name: Option<String>,
    /// Track name hint from the recording, if any.
    pub track: Option<String>,
    /// `created` is the time of day at the place, as if that was UTC.
    pub local_time: bool,
    /// If it was a game.
    pub simulation: Option<Simulation>,
}

impl Session {
    /// Reads all recordings in a folder. Avro files next to each other are one
    /// stream, in the order of their numbers.
    pub fn open(folder: &FilePath, catalog: &Catalog, choice: &Choice) -> Result<Self> {
        let mut streams = Vec::new();
        let mut others = Vec::new();
        let mut alfano_dirs = Vec::new();
        find(folder, &mut streams, &mut others, &mut alfano_dirs)?;
        // Every file is on its own, and a motion sensor has many.
        let files: Vec<&PathBuf> = streams.iter().flatten().collect();
        let mut parts = each(&files, |it| load(it)).into_iter();
        let mut tables: Vec<Table> = streams
            .iter()
            .filter_map(|it| join(parts.by_ref().take(it.len()).flatten().flatten()))
            .collect();
        let (mut laps, mut name, mut track, mut simulation) = (Vec::new(), None, None, None);
        let mut local_time = false;
        for path in &alfano_dirs {
            let Ok(found) = alfano::read_folder(path) else {
                continue;
            };
            tables.extend(found.tables);
            if laps.is_empty() {
                laps = found.laps;
            }
            name = name.or(found.name);
            track = track.or(found.track);
            local_time |= found.local_time;
            simulation = simulation.or(found.simulation);
        }
        for path in &others {
            let Ok(found) = foreign::read(path, catalog, choice) else {
                continue;
            };
            tables.extend(found.tables);
            if laps.is_empty() {
                laps = found.laps;
            }
            name = name.or(found.name);
            track = track.or(found.track);
            local_time |= found.local_time;
            simulation = simulation.or(found.simulation);
        }
        let mut session = Self::from_tables(tables, catalog);
        session.local_time = local_time;
        if let Some(path) = session.path() {
            // Not from the grid to the line, or until the recording ended.
            laps.retain(|(start, end)| distance(path.at(*start), path.at(*end)) < AROUND);
        }
        (
            session.laps,
            session.name,
            session.track,
            session.simulation,
        ) = (laps, name, track, simulation);
        if session.channels.is_empty() {
            return Err(Error::NotARecording);
        }
        Ok(session)
    }

    pub fn from_tables(tables: Vec<Table>, catalog: &Catalog) -> Self {
        let mut session = Self::default();
        for table in tables {
            session.created = session.created.or(table.created);
            session.add(table, catalog);
        }
        session.add_lean();
        session
    }

    pub fn channel(&self, id: &str) -> Option<&Channel> {
        self.channels.iter().find(|it| it.id == id)
    }

    /// When the last sample came, in seconds since the session began.
    pub fn end(&self) -> f64 {
        let last = self.channels.iter().filter_map(|it| it.time.last());
        last.copied().fold(0.0, f64::max)
    }

    /// In km/h, whatever the recording has.
    pub fn speed(&self) -> Option<Channel> {
        self.channel("speed")?.converted("km/h")
    }

    pub fn path(&self) -> Option<Path> {
        Path::new(
            self.channel("latitude")?,
            self.channel("longitude")?,
            self.speed().as_ref(),
        )
    }

    fn add(&mut self, table: Table, catalog: &Catalog) {
        let named: Vec<(Option<String>, String, Column)> = table
            .columns
            .into_iter()
            .map(|column| {
                let field = catalog.field(&table.name, &foreign::slug(&column.name));
                let style = field
                    .channel
                    .as_ref()
                    .and_then(|it| catalog.channels.get(it));
                let unit = column
                    .unit
                    .clone()
                    .or(field.unit)
                    .or_else(|| style?.unit.clone())
                    .unwrap_or_default();
                (field.channel, unit, column)
            })
            .collect();
        let find = |channel: &str| named.iter().find(|it| it.0.as_deref() == Some(channel));
        let Some((_, unit, time)) = find("time") else {
            return;
        };
        let scale = Unit::parse(unit).map_or(1.0, |it| it.scale);
        let mut last = f64::NEG_INFINITY;
        // Not the rows that go back in time, and positions without a fix.
        let place = find("latitude").zip(find("longitude"));
        let good: Vec<usize> = (0..time.values.len())
            .filter(|&row| {
                let nowhere = place
                    .is_some_and(|(lat, lon)| lat.2.values[row] == 0.0 && lon.2.values[row] == 0.0);
                let good = time.values[row] > last && !nowhere;
                if good {
                    last = time.values[row];
                }
                good
            })
            .collect();
        if good.is_empty() {
            return;
        }
        let shared: Arc<Vec<f64>> =
            Arc::new(good.iter().map(|row| time.values[*row] * scale).collect());
        for (channel, unit, column) in named {
            if channel.as_deref() == Some("time") {
                continue;
            }
            let own = format!("{}.{}", table.name, foreign::slug(&column.name));
            let standard = channel.filter(|it| self.channel(it).is_none());
            let id = standard.clone().unwrap_or_else(|| self.free_id(own));
            self.channels.push(Channel {
                step: catalog.channels.get(&id).is_some_and(|it| it.hold),
                name: standard.is_none().then_some(column.name),
                id,
                unit,
                time: Arc::clone(&shared),
                values: Arc::new(good.iter().map(|row| column.values[*row]).collect()),
            });
        }
    }

    /// A second one with the same ID gets a number.
    fn free_id(&self, id: String) -> String {
        if self.channel(&id).is_none() {
            return id;
        }
        (2..)
            .map(|number| format!("{id}_{number}"))
            .find(|it| self.channel(it).is_none())
            .unwrap_or(id)
    }

    fn add_lean(&mut self) {
        let three = |ids: [&str; 3], unit| -> Option<[Channel; 3]> {
            let [x, y, z] = ids.map(|it| self.channel(it)?.converted(unit));
            Some([x?, y?, z?])
        };
        let lean = || {
            let accel = three(["accel_x", "accel_y", "accel_z"], "g")?;
            let turn = three(["turn_x", "turn_y", "turn_z"], "°/s")?;
            // Six channels of the same sensor.
            let together = |it: &Channel| Arc::ptr_eq(&it.time, &accel[0].time);
            let sensor = accel.iter().chain(&turn).all(together);
            sensor.then(|| lean::estimate(accel.each_ref(), turn.each_ref(), &self.speed()?))?
        };
        if self.channel("lean").is_none()
            && let Some(lean) = lean()
        {
            self.channels.push(lean);
        }
    }
}

fn load(file: &FilePath) -> Option<Table> {
    avro::read(&std::fs::read(file).ok()?).ok()
}

/// Looks for the streams, and for files of other programs.
fn find(
    folder: &FilePath,
    streams: &mut Vec<Vec<PathBuf>>,
    others: &mut Vec<PathBuf>,
    alfano_dirs: &mut Vec<PathBuf>,
) -> Result<()> {
    if alfano::is_folder(folder) {
        alfano_dirs.push(folder.to_owned());
        return Ok(());
    }
    let mut entries = std::fs::read_dir(folder)?
        .map(|it| Ok(it?.path()))
        .collect::<Result<Vec<_>>>()?;
    let number = |path: &PathBuf| -> u32 {
        let digits = path.file_stem().and_then(|it| it.to_str()?.parse().ok());
        digits.unwrap_or(u32::MAX)
    };
    entries.sort_by_cached_key(|it| (number(it), it.clone()));
    let mut files = Vec::new();
    for path in entries {
        if path.is_dir() {
            find(&path, streams, others, alfano_dirs)?;
        } else if path
            .extension()
            .is_some_and(|it| it == "ocf" || it == "avro")
        {
            files.push(path);
        } else if foreign::reads(&path) {
            others.push(path);
        }
    }
    if !files.is_empty() {
        streams.push(files);
    }
    Ok(())
}

fn join(mut parts: impl Iterator<Item = Table>) -> Option<Table> {
    let mut whole = parts.next()?;
    for part in parts {
        // The same fields, unless the logger's software changed in between.
        if part.columns.len() != whole.columns.len() {
            continue;
        }
        for (column, more) in whole.columns.iter_mut().zip(part.columns) {
            column.values.extend(more.values);
        }
    }
    Some(whole)
}
