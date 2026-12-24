//! Sessions that people look at: in memory, with what was worked out of them.

use crate::library::Summary;
use crate::store::lock;
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ops::Range;
use std::sync::{Arc, Mutex, OnceLock};
use studio_engine::corners::{self, CornerReport, Driven};
use studio_engine::geo::Path;
use studio_engine::grid::{Axis, Grid};
use studio_engine::maths::{self, Constant, Context, Formula, Found, Mistake, Problem};
use studio_engine::stats::{Stats, stats};
use studio_engine::track::Line;
use studio_engine::units::{Unit, choices};
use studio_engine::{Catalog, Channel, Lap, Session, Track};

/// The channel of a formula has this before its name.
const MATHS: &str = "math.";
/// An ID that begins like this is a formula itself.
const FORMULA: char = '=';

/// What the values of a session depend on, besides its files.
#[derive(Clone, Default)]
pub struct Setup {
    pub catalog: Arc<Catalog>,
    pub formulas: Arc<Vec<Formula>>,
    pub constants: Vec<Constant>,
}

pub struct Opened {
    session: Arc<Session>,
    setup: Setup,
    laps: Vec<Lap>,
    track: Option<Track>,
    /// Both in the metres of the track, if there is one.
    line: Option<Line>,
    path: Option<Path>,
    grids: Mutex<HashMap<(u32, Axis), Arc<Grid>>>,
    maths: Mutex<HashMap<String, Result<Arc<Channel>, Mistake>>>,
    /// In the units that people chose.
    shown: Mutex<HashMap<String, Arc<Channel>>>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct LapInfo {
    pub number: u32,
    pub start: f64,
    pub end: f64,
    /// In seconds each.
    pub sectors: Vec<f64>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChannelInfo {
    pub id: String,
    /// What the recording calls it, if it is not a standard channel.
    pub name: Option<String>,
    pub unit: String,
    /// Others that it can be shown in.
    pub units: Vec<String>,
    /// Holds its value until the next one.
    pub step: bool,
    /// In samples per second.
    pub rate: f64,
    /// Of the whole session.
    pub min: Option<f64>,
    pub max: Option<f64>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SessionDetail {
    pub id: String,
    /// In seconds.
    pub end: f64,
    pub laps: Vec<LapInfo>,
    pub channels: Vec<ChannelInfo>,
    pub track: Option<Track>,
    /// Of the track, in metres.
    pub length: Option<f64>,
    /// Latitude and longitude of where `lap.x` and `lap.y` are 0.
    pub origin: Option<[f64; 2]>,
    /// Formulas that do not work with this session.
    pub mistakes: Vec<(String, Mistake)>,
}

/// Which part of a session.
#[derive(Clone, Copy, Debug, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Part {
    /// 0 is the whole session, which only has a time axis.
    pub lap: u32,
    pub axis: Axis,
    /// Along the axis. Nothing is all of it.
    pub range: Option<(f64, f64)>,
}

impl Opened {
    pub fn new(
        session: Arc<Session>,
        summary: &Summary,
        track: Option<Track>,
        setup: Setup,
    ) -> Self {
        let line = track.as_ref().and_then(Track::measured);
        let path = session.path().map(|it| match &line {
            Some(line) => line.localize(&it),
            None => it,
        });
        Self {
            session,
            setup,
            laps: summary.laps.clone(),
            track,
            line,
            path,
            grids: Mutex::default(),
            maths: Mutex::default(),
            shown: Mutex::default(),
        }
    }

    /// The same recording for another setup, without reading it again.
    pub fn renewed(&self, summary: &Summary, track: Option<Track>, setup: Setup) -> Self {
        Self::new(Arc::clone(&self.session), summary, track, setup)
    }

    pub fn detail(&self, id: &str) -> SessionDetail {
        let mut channels: Vec<ChannelInfo> = Vec::new();
        let mut mistakes = Vec::new();
        for channel in &self.session.channels {
            channels.extend(self.shown(&channel.id).ok().map(|it| describe(&it)));
        }
        for formula in self.setup.formulas.iter() {
            match self.shown(&format!("{MATHS}{}", formula.name)) {
                Ok(channel) => channels.push(describe(&channel)),
                Err(mistake) => mistakes.push((formula.name.clone(), mistake)),
            }
        }
        let sectors = |lap: &Lap| match (
            &self.track,
            &self.line,
            self.grid(lap.number, Axis::Distance),
        ) {
            (Some(track), Some(line), Ok(grid)) => corners::sectors(track, line.length, &grid),
            _ => Vec::new(),
        };
        let laps = self.laps.iter().map(|it| LapInfo {
            number: it.number,
            start: it.start,
            end: it.end,
            sectors: sectors(it),
        });
        SessionDetail {
            id: id.to_owned(),
            end: self.session.end(),
            laps: laps.collect(),
            channels,
            track: self.track.clone(),
            length: self.line.as_ref().map(|it| it.length),
            origin: self.path.as_ref().map(|it| it.frame.place([0.0, 0.0])),
            mistakes,
        }
    }

    fn lap(&self, number: u32) -> Result<Lap> {
        if number == 0 {
            return Ok(Lap {
                number,
                start: 0.0,
                end: self.session.end(),
            });
        }
        let found = self.laps.iter().find(|it| it.number == number);
        found.copied().ok_or(Error::NotFound)
    }

    fn grid(&self, number: u32, axis: Axis) -> Result<Arc<Grid>> {
        if let Some(grid) = lock(&self.grids).get(&(number, axis)) {
            return Ok(Arc::clone(grid));
        }
        let lap = self.lap(number)?;
        let grid = match (axis, &self.line, &self.path) {
            (Axis::Time, _, _) => Grid::over_time(&lap),
            (Axis::Distance, Some(line), Some(path)) if number > 0 => {
                Grid::over_distance(line, path, &lap)
            }
            _ => return Err(Error::NoDistance),
        };
        let grid = Arc::new(grid);
        lock(&self.grids).insert((number, axis), Arc::clone(&grid));
        Ok(grid)
    }

    /// As the recording or the formula has it.
    fn channel(&self, id: &str, asking: &mut Vec<String>) -> Result<Arc<Channel>, Mistake> {
        if let Some(channel) = self.session.channel(id) {
            return Ok(Arc::new(channel.clone()));
        }
        let missing = || Problem::MissingChannel { name: id.into() }.at(0);
        let (key, text) = if let Some(text) = id.strip_prefix(FORMULA) {
            (id.to_owned(), text)
        } else {
            let name = id.strip_prefix(MATHS).unwrap_or(id);
            let formula = self.setup.formulas.iter().find(|it| it.name == name);
            (
                format!("{MATHS}{name}"),
                formula.ok_or_else(missing)?.text.as_str(),
            )
        };
        if asking.contains(&key) {
            return Err(Problem::Circle { name: id.into() }.at(0));
        }
        if let Some(known) = lock(&self.maths).get(&key) {
            return known.clone();
        }
        asking.push(key.clone());
        let found = self.evaluate(&key, text, asking);
        asking.pop();
        lock(&self.maths).insert(key, found.clone());
        found
    }

    fn evaluate(
        &self,
        id: &str,
        text: &str,
        asking: &mut Vec<String>,
    ) -> Result<Arc<Channel>, Mistake> {
        let asking = std::cell::RefCell::new(asking);
        let channel = |name: &str| match self.channel(name, &mut asking.borrow_mut()) {
            Ok(channel) => Found::Channel(channel),
            Err(Mistake {
                problem: Problem::Circle { .. },
                ..
            }) => Found::Circle,
            // The mistake shows up at the other formula.
            Err(_) => Found::Missing,
        };
        let context = Context {
            constants: &self.setup.constants,
            laps: &self.laps,
            channel: &channel,
        };
        maths::evaluate(id, text, &context).map(Arc::new)
    }

    /// In the unit that people chose for it.
    fn shown(&self, id: &str) -> Result<Arc<Channel>, Mistake> {
        if let Some(channel) = lock(&self.shown).get(id) {
            return Ok(Arc::clone(channel));
        }
        let channel = self.channel(id, &mut Vec::new())?;
        let style = self.setup.catalog.channels.get(&channel.id);
        let converted = style
            .and_then(|it| channel.converted(it.unit.as_deref()?))
            .map_or(channel, Arc::new);
        // Conditions come and go while people type.
        if !id.starts_with(FORMULA) {
            lock(&self.shown).insert(id.to_owned(), Arc::clone(&converted));
        }
        Ok(converted)
    }

    /// Tries a formula out.
    pub fn check(&self, name: &str, text: &str) -> Result<ChannelInfo, Mistake> {
        let id = format!("{MATHS}{name}");
        let channel = self.evaluate(&id, text, &mut vec![id.clone()])?;
        Ok(describe(&channel))
    }

    /// The lines of a plot, on an even grid. In little endian: the step of the
    /// grid as f64, how many points and how many channels as u32, a u32 for each
    /// channel that is 1 if it is there, and then all points of each channel
    /// that is, as f32.
    pub fn series(&self, part: Part, channels: &[String]) -> Result<Vec<u8>> {
        let grid = self.grid(part.lap, part.axis)?;
        let found: Vec<Option<Vec<f32>>> = std::thread::scope(|scope| {
            let running: Vec<_> = channels
                .iter()
                .map(|id| scope.spawn(|| self.line_of(id, part, &grid)))
                .collect();
            running
                .into_iter()
                .map(|it| it.join().unwrap_or_default())
                .collect()
        });
        let points = grid.time.len();
        let there = found.iter().flatten().count();
        let mut out = Vec::with_capacity(16 + 4 * channels.len() + 4 * points * there);
        out.extend(grid.step.to_le_bytes());
        out.extend((points as u32).to_le_bytes());
        out.extend((channels.len() as u32).to_le_bytes());
        for line in &found {
            out.extend(u32::from(line.is_some()).to_le_bytes());
        }
        for value in found.iter().flatten().flatten() {
            out.extend(value.to_le_bytes());
        }
        Ok(out)
    }

    /// Besides the channels there are the time and the distance since the lap
    /// began, and where it went on the map, in metres east and north.
    fn line_of(&self, id: &str, part: Part, grid: &Grid) -> Option<Vec<f32>> {
        match id {
            "lap.time" => Some(grid.elapsed()),
            "lap.distance" => {
                let along = self.grid(part.lap, Axis::Distance).ok()?;
                let places = grid.time.iter().map(|it| along.place_at(*it) as f32);
                Some(places.collect())
            }
            "lap.x" => Some(grid.places(self.path.as_ref()?).0),
            "lap.y" => Some(grid.places(self.path.as_ref()?).1),
            _ => Some(grid.sample(&*self.shown(id).ok()?)),
        }
    }

    fn times(&self, part: Part) -> Result<Range<f64>> {
        let lap = self.lap(part.lap)?;
        let Some((from, to)) = part.range else {
            return Ok(lap.start..lap.end);
        };
        let grid = self.grid(part.lap, part.axis)?;
        Ok(grid.time_at(from)..grid.time_at(to))
    }

    /// For each part, the statistics of each channel.
    pub fn stats(
        &self,
        parts: &[Part],
        channels: &[String],
        condition: Option<&str>,
    ) -> Result<Vec<Vec<Option<Stats>>>> {
        let condition = condition
            .map(|it| self.channel(&format!("{FORMULA}{it}"), &mut Vec::new()))
            .transpose()?;
        let channels: Vec<_> = channels.iter().map(|it| self.shown(it).ok()).collect();
        parts
            .iter()
            .map(|part| {
                let times = self.times(*part)?;
                let of = |channel: &Option<Arc<Channel>>| {
                    stats(
                        channel.as_ref()?,
                        times.start,
                        times.end,
                        condition.as_deref(),
                    )
                };
                Ok(channels.iter().map(of).collect())
            })
            .collect()
    }

    fn speeds(&self, grid: &Grid) -> Result<Vec<f64>> {
        let speed = self.session.speed().ok_or(Error::NoDistance)?;
        Ok(corners::speed_on(grid, &speed))
    }

    /// Where a lap lost time against one of the same track. Speeds are in the
    /// unit of the speed channel.
    pub fn corners(&self, lap: u32, other: &Self, reference: u32) -> Result<Vec<CornerReport>> {
        let (Some(track), Some(line)) = (&self.track, &self.line) else {
            return Err(Error::NoDistance);
        };
        if other.track.as_ref().map(|it| &it.id) != Some(&track.id) {
            return Err(Error::OtherTrack);
        }
        let grid = self.grid(lap, Axis::Distance)?;
        let other_grid = other.grid(reference, Axis::Distance)?;
        let (speed, other_speed) = (self.speeds(&grid)?, other.speeds(&other_grid)?);
        let own = Driven {
            grid: &grid,
            speed: &speed,
        };
        let reference = Driven {
            grid: &other_grid,
            speed: &other_speed,
        };
        let mut report = corners::report(track, line.length, own, reference);
        let unit = self
            .setup
            .catalog
            .channels
            .get("speed")
            .and_then(|it| it.unit.as_deref());
        let factor = unit.and_then(Unit::parse).map_or(3.6, |it| 1.0 / it.scale);
        for corner in &mut report {
            corner.speed *= factor;
            corner.reference_speed *= factor;
        }
        Ok(report)
    }

    /// For a file: the channels with the names that people gave them, for some
    /// laps or everything.
    pub fn csv(&self, to: &std::path::Path, channels: &[(String, String)], lap: u32) -> Result<()> {
        let lap = self.lap(lap)?;
        let found: Vec<(String, Arc<Channel>)> = channels
            .iter()
            .filter_map(|(id, name)| Some((name.clone(), self.shown(id).ok()?)))
            .collect();
        let columns: Vec<(String, &Channel)> = found
            .iter()
            .map(|(name, it)| (name.clone(), &**it))
            .collect();
        let fastest = columns.iter().map(|it| it.1.rate()).fold(1.0, f64::max);
        let mut out = std::io::BufWriter::new(std::fs::File::create(to)?);
        let range = (lap.start, lap.end);
        studio_engine::export::csv(&mut out, &columns, &self.laps, range, fastest.round())?;
        std::io::Write::flush(&mut out)?;
        Ok(())
    }

    /// Roughly how much memory it takes, in values.
    fn size(&self) -> usize {
        self.session.channels.iter().map(|it| it.values.len()).sum()
    }
}

fn describe(channel: &Channel) -> ChannelInfo {
    let good = || channel.values.iter().copied().filter(|it| it.is_finite());
    ChannelInfo {
        id: channel.id.clone(),
        name: channel.name.clone(),
        unit: channel.unit.clone(),
        units: choices(&channel.unit)
            .into_iter()
            .map(str::to_owned)
            .collect(),
        step: channel.step,
        rate: channel.rate(),
        min: good().reduce(f64::min),
        max: good().reduce(f64::max),
    }
}

type Slot = Arc<OnceLock<Result<Arc<Opened>>>>;

/// The sessions that were used last. Two that want the same one at the same
/// time wait for each other instead of reading it twice.
#[derive(Default)]
pub struct Shelf {
    slots: Mutex<Vec<(String, Slot)>>,
}

impl Shelf {
    /// About 800 MB.
    const MAX_VALUES: usize = 100_000_000;

    pub fn get(&self, id: &str, open: impl FnOnce() -> Result<Opened>) -> Result<Arc<Opened>> {
        let slot = {
            let mut slots = lock(&self.slots);
            let at = slots.iter().position(|it| it.0 == id);
            let slot = at.map_or_else(|| (id.to_owned(), Slot::default()), |it| slots.remove(it));
            slots.push(slot.clone());
            slot.1
        };
        let opened = slot.get_or_init(|| open().map(Arc::new)).clone();
        if opened.is_err() {
            self.drop(id); // To try again the next time.
        }
        self.shrink();
        opened
    }

    pub fn drop(&self, id: &str) {
        lock(&self.slots).retain(|it| it.0 != id);
    }

    /// Changes the ones that are open. Without a new one it is gone.
    pub fn renew(&self, renew: impl Fn(&str, &Opened) -> Option<Opened>) {
        lock(&self.slots).retain_mut(|(id, slot)| {
            let next = match slot.get() {
                Some(Ok(it)) => renew(id, it),
                _ => None,
            };
            let there = next.is_some();
            if let Some(next) = next {
                *slot = Arc::new(OnceLock::from(Ok(Arc::new(next))));
            }
            there
        });
    }

    fn shrink(&self) {
        let mut slots = lock(&self.slots);
        let mut total = 0;
        let mut keep = 0;
        for (_, slot) in slots.iter().rev() {
            total += match slot.get() {
                Some(Ok(it)) => it.size(),
                _ => 0,
            };
            if keep > 0 && total > Self::MAX_VALUES {
                break;
            }
            keep += 1;
        }
        let old = slots.len() - keep;
        slots.drain(..old);
    }
}
