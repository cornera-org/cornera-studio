//! Replays of Assetto Corsa (`.acreplay`, version 16). The format is not
//! documented; people worked it out, and the numbers fit: positions agree with
//! speeds, and laps with the times that the game shows.
//!
//! A header, what moves beside the track, and then each car: its names, and a
//! record of the same size for every frame. After the last car, mods may add
//! more, which nobody needs here.

use crate::avro::{Column, Table};
use crate::catalog::Catalog;
use crate::channel::MAX_GAP;
use crate::foreign::{Choice, Found, Simulation};
use crate::geo::distance;
use crate::world::World;

pub const EXTENSION: &str = "acreplay";
const VERSION: u32 = 16;
/// Of one car at one moment, without its wings.
const RECORD: usize = 276;
/// Nothing drives faster, in m/s. The game puts a car back into the pits at once.
const FASTEST: f64 = 150.0;
/// Slower than this, a car has no direction, in m/s.
const MOVING: f64 = 1.0;

struct Reader<'a> {
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.bytes.split_at_checked(count)?;
        self.bytes = rest;
        Some(taken)
    }

    /// Many of the same size.
    fn skip(&mut self, count: usize, size: usize) -> Option<&'a [u8]> {
        self.take(count.checked_mul(size)?)
    }

    fn whole(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    fn count(&mut self) -> Option<usize> {
        self.whole()?.try_into().ok()
    }

    fn text(&mut self) -> Option<String> {
        let count = self.count()?;
        let text = self.take(count)?;
        Some(String::from_utf8_lossy(text).trim().to_owned())
    }
}

/// A number with 16 bits.
fn half(bits: u16) -> f64 {
    let sign = if bits & 0x8000 == 0 { 1.0 } else { -1.0 };
    let (exponent, part) = (i32::from(bits >> 10 & 31), f64::from(bits & 1023));
    sign * match exponent {
        0 => part * 2f64.powi(-24),
        31 => f64::NAN,
        _ => (1.0 + part / 1024.0) * 2f64.powi(exponent - 15),
    }
}

/// One car at one moment.
struct Frame<'a>(&'a [u8]);

impl Frame<'_> {
    fn half(&self, at: usize) -> f64 {
        half(u16::from_le_bytes([self.0[at], self.0[at + 1]]))
    }

    fn float(&self, at: usize) -> f64 {
        let bytes = [0, 1, 2, 3].map(|it| self.0[at + it]);
        f32::from_le_bytes(bytes).into()
    }

    /// Milliseconds as seconds.
    fn seconds(&self, at: usize) -> f64 {
        let bytes = [0, 1, 2, 3].map(|it| self.0[at + it]);
        f64::from(u32::from_le_bytes(bytes)) / 1000.0
    }

    /// Metres to the east, up, and to the north.
    fn position(&self) -> [f64; 3] {
        [self.float(20), self.float(24), -self.float(28)]
    }

    fn velocity(&self) -> [f64; 3] {
        [self.half(184), self.half(186), -self.half(188)]
    }

    fn rpm(&self) -> f64 {
        self.half(190)
    }

    fn steering(&self) -> f64 {
        self.half(232)
    }

    /// Since this lap began.
    fn lap_time(&self) -> f64 {
        self.seconds(240)
    }

    fn last_lap(&self) -> f64 {
        self.seconds(244)
    }

    /// 0 is neutral, -1 reverse.
    fn gear(&self) -> f64 {
        f64::from(self.0[254]) - 1.0
    }

    fn throttle(&self) -> f64 {
        f64::from(self.0[264]) / 2.55
    }

    fn brake(&self) -> f64 {
        f64::from(self.0[265]) / 2.55
    }

    fn lap(&self) -> u8 {
        self.0[266]
    }
}

pub fn read(bytes: &[u8], catalog: &Catalog, choice: &Choice) -> Option<Found> {
    let mut reader = Reader { bytes };
    if reader.whole()? != VERSION {
        return None;
    }
    // In milliseconds.
    let interval = f64::from_le_bytes(reader.take(8)?.try_into().ok()?);
    if !(1.0..=1000.0).contains(&interval) {
        return None;
    }
    let _weather = reader.text()?;
    let (track, layout) = (reader.text()?, reader.text()?);
    let (count, _, frames, objects) = (
        reader.count()?,
        reader.count()?,
        reader.count()?,
        reader.count()?,
    );
    reader.skip(frames, objects.checked_mul(12)?.checked_add(4)?)?;

    let mut cars = Vec::new();
    let mut chosen = None;
    for index in 0..count {
        let (model, driver) = (reader.text()?, reader.text()?);
        let _nation_team_skin = [reader.text()?, reader.text()?, reader.text()?];
        let (frames, wings) = (reader.count()?, reader.count()?);
        let size = wings.checked_mul(4)?.checked_add(RECORD)?;
        let records = reader.skip(frames, size)?;
        let more = reader.count()?;
        reader.skip(more, 8)?;
        let names = [driver, model].into_iter().filter(|it| !it.is_empty());
        cars.push(names.collect::<Vec<_>>().join(" · "));
        if index == choice.car {
            chosen = Some((records, size));
        }
    }
    let (records, size) = chosen?;
    let frames: Vec<Frame> = records.chunks_exact(size).map(Frame).collect();

    let known = choice
        .place
        .or_else(|| catalog.world(EXTENSION, &track, &layout));
    let world = known.unwrap_or_else(|| World::somewhere(&track));
    let interval = interval / 1000.0;
    let (rows, jumps) = rows(&frames, interval);
    let each = |name: &str, unit: &str, value: &dyn Fn(&Frame) -> f64| Column {
        name: name.to_owned(),
        unit: Some(unit.to_owned()),
        values: rows.iter().map(|row| value(&frames[*row])).collect(),
    };
    let place = |frame: &Frame| {
        let [x, _, y] = frame.position();
        world.place([x, y])
    };
    let speed = |frame: &Frame| {
        let [x, up, y] = frame.velocity();
        x.hypot(y).hypot(up)
    };
    let mut heading = each("heading", "°", &|it| {
        let [x, _, y] = it.velocity();
        if x.hypot(y) < MOVING {
            f64::NAN
        } else {
            world.heading([x, y])
        }
    });
    hold(&mut heading.values);
    let columns = vec![
        Column {
            name: "time".into(),
            unit: Some("s".into()),
            values: rows.iter().map(|row| *row as f64 * interval).collect(),
        },
        each("latitude", "°", &|it| place(it)[0]),
        each("longitude", "°", &|it| place(it)[1]),
        each("altitude", "m", &|it| it.position()[1]),
        each("speed", "km/h", &|it| speed(it) * 3.6),
        heading,
        each("rpm", "rpm", &|it| it.rpm()),
        each("gear", "", &|it| it.gear()),
        each("throttle", "%", &|it| it.throttle()),
        each("brake", "%", &|it| it.brake()),
        each("steering", "°", &|it| it.steering()),
    ];
    let names = [track, layout].into_iter().filter(|it| !it.is_empty());
    Some(Found {
        tables: vec![Table {
            name: EXTENSION.into(),
            created: None,
            columns,
        }],
        laps: laps(&frames, interval, &jumps),
        simulation: Some(Simulation {
            track: names.collect::<Vec<_>>().join(" "),
            cars,
            world,
            placed: known.is_some(),
        }),
        ..Found::default()
    })
}

/// The frames to use, and those where the car was somewhere else at once.
/// Afterwards some are left out, so that nobody takes the jump for driving.
fn rows(frames: &[Frame], interval: f64) -> (Vec<usize>, Vec<usize>) {
    let ground = |it: &Frame| {
        let [x, _, y] = it.position();
        [x, y]
    };
    let jumps: Vec<usize> = (1..frames.len())
        .filter(|&row| {
            let moved = distance(ground(&frames[row - 1]), ground(&frames[row]));
            moved > 10.0 + FASTEST * interval
        })
        .collect();
    let pause = (MAX_GAP / interval) as usize + 1;
    let mut wait = 0;
    let mut next = jumps.iter().peekable();
    let rows = (0..frames.len()).filter(|&row| {
        if next.next_if_eq(&&row).is_some() {
            wait = row + pause;
        }
        row >= wait
    });
    (rows.collect(), jumps)
}

/// The game counts and times them, to the millisecond.
fn laps(frames: &[Frame], interval: f64, jumps: &[usize]) -> Vec<(f64, f64)> {
    let mut laps = Vec::new();
    for (row, two) in frames.windows(2).enumerate() {
        let after = &two[1];
        if after.lap() <= two[0].lap() {
            continue;
        }
        let end = (row + 1) as f64 * interval - after.lap_time();
        let start = end - after.last_lap();
        let whole = after.last_lap() > 0.0 && start >= 0.0;
        let jumped = jumps
            .iter()
            .any(|it| (start..end).contains(&(*it as f64 * interval)));
        if whole && !jumped {
            laps.push((start, end));
        }
    }
    laps
}

/// Puts the last value where there is none, and the first one before it.
fn hold(values: &mut [f64]) {
    let first = values.iter().copied().find(|it| !it.is_nan());
    let mut last = first.unwrap_or(0.0);
    for value in values {
        if value.is_nan() {
            *value = last;
        }
        last = *value;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_half_numbers() {
        for (bits, value) in [
            (0x3c00, 1.0),
            (0xc000, -2.0),
            (0x7bff, 65_504.0),
            (0x0001, 2f64.powi(-24)),
            (0x0000, 0.0),
        ] {
            assert!((half(bits) - value).abs() < 1e-12, "{bits:x}");
        }
    }

    #[test]
    fn refuses_what_is_cut_off() {
        let catalog = Catalog::load([]).0;
        let mut file = VERSION.to_le_bytes().to_vec();
        file.extend(30f64.to_le_bytes());
        for length in 0..=file.len() {
            assert!(read(&file[..length], &catalog, &Choice::default()).is_none());
        }
        // A text longer than the file, and more frames than there can be.
        file.extend([0xff; 64]);
        assert!(read(&file, &catalog, &Choice::default()).is_none());
    }
}
