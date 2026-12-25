//! AiM's XRK files, and XRZ, which are the same ones compressed. AiM does not
//! say how they work. What is known is from libxrk by Scott Smith and
//! Christopher Dewan, <https://github.com/m3rlin45/libxrk>.
//!
//! A file is a row of messages. Those with a name, such as `<hCNF`, tell what
//! there is, and the short ones have samples of it. All times are milliseconds
//! since the logger was turned on.

use crate::avro::{Column, Table};
use crate::foreign::{Found, column, instant};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;

/// The name of its streams, for the catalog.
const NAME: &str = "aim";
/// How far from the finish line a lap may end, in metres.
const NEAR: f64 = 30.0;
/// From the beginning of Unix time to the one of GPS, without leap seconds, and
/// how many of those there were since. The last one so far was in 2016.
const GPS_BEGIN: f64 = 315_964_800.0 - 18.0;
const WEEK: i64 = 7 * 24 * 3600 * 1000;

/// By their numbers. The highest bit of a number is not one of them.
#[rustfmt::skip]
const UNITS: [&str; 39] = [
    "", "%", "%/s", "g", "°", "°/s", "", "", "m", "Hz", "kg/s", "", "mm", "kW", "bar", "rpm",
    "km/h", "°C", "ms", "Nm", "km/h", "mV", "", "", "", "", "", "A", "%", "rpm/s", "", "", "V",
    "%", "", "", "ft/s²", "", "",
];
/// Millivolts that are shown as volts.
const VOLTS: u8 = 0x80 | 21;

/// A channel, and its samples so far.
#[derive(Default)]
struct Channel {
    name: String,
    unit: u8,
    decoder: u8,
    /// Of a sample, in bytes.
    size: usize,
    /// Between two samples, in milliseconds.
    period: i32,
    /// Of a sensor on an expansion bus: what sorts it among the others there.
    bus: Option<(u32, u16)>,
    last: Option<i32>,
    time: Vec<i32>,
    values: Vec<f64>,
}

impl Channel {
    /// Some messages come twice.
    fn add(&mut self, time: i32, sample: &[u8]) {
        if self.last.is_none_or(|it| time > it)
            && let Some(value) = self.decode(sample)
        {
            self.last = Some(time);
            self.time.push(time);
            self.values.push(value);
        }
    }

    fn decode(&self, sample: &[u8]) -> Option<f64> {
        if ["Calculated_Gear", "PreCalcGear"].contains(&self.name.as_str()) {
            let bits = u32::from_le_bytes(*sample.first_chunk()?);
            let neutral = bits & 0x8_0000 != 0;
            return Some(if neutral {
                0.0
            } else {
                f64::from(bits >> 16 & 7)
            });
        }
        let value = match self.decoder {
            0 | 3 | 8 | 12 | 22 | 24 | 26 | 27 | 31..=33 | 37..=39 => {
                i32::from_le_bytes(*sample.first_chunk()?).into()
            }
            1 => u16::from_le_bytes(*sample.first_chunk()?).into(),
            4 | 11 => i16::from_le_bytes(*sample.first_chunk()?).into(),
            6 => f32::from_le_bytes(*sample.first_chunk()?).into(),
            13 => f64::from(*sample.first()?),
            // Gears are letters. Other numbers are what they are.
            15 => match u16::from_le_bytes(*sample.first_chunk()?) {
                0x4e => 0.0,
                letter @ 0x31..=0x39 => f64::from(letter - 0x30),
                number => number.into(),
            },
            20 => half(u16::from_le_bytes(*sample.first_chunk()?)),
            _ => return None,
        };
        // Infinity means that there is nothing.
        let value = if value.is_finite() { value } else { f64::NAN };
        Some(if self.unit == VOLTS {
            value / 1000.0
        } else {
            value
        })
    }

    fn unit(&self) -> &'static str {
        if self.unit == VOLTS {
            return "V";
        }
        UNITS.get(usize::from(self.unit & 0x7f)).unwrap_or(&"")
    }
}

/// A number with 16 bits.
fn half(bits: u16) -> f64 {
    let (exponent, part) = (i32::from(bits >> 10 & 31), f64::from(bits & 1023));
    let size = match exponent {
        0 => part * 2_f64.powi(-24),
        31 => f64::INFINITY,
        _ => (1024.0 + part) * 2_f64.powi(exponent - 25),
    };
    if bits >> 15 == 1 { -size } else { size }
}

/// Where the logger was, from the centre of the earth, in metres.
struct Fix {
    time: i32,
    /// Milliseconds since the beginning of GPS time.
    clock: i64,
    place: [f64; 3],
    /// In m/s.
    speed: [f64; 3],
    satellites: u8,
}

impl Fix {
    fn read(bytes: &[u8]) -> Option<Self> {
        let number = |at: usize| Some(i32::from_le_bytes(*bytes.get(at..)?.first_chunk()?));
        let three = |at: usize| -> Option<[f64; 3]> {
            let part = |index: usize| Some(f64::from(number(at + 4 * index)?) / 100.0);
            Some([part(0)?, part(1)?, part(2)?])
        };
        let week = i64::from(u16::from_le_bytes([*bytes.get(12)?, *bytes.get(13)?]));
        let place = three(16)?;
        // Without a fix, all of it is 0.
        (*bytes.get(14)? > 0 && place != [0.0; 3]).then_some(Self {
            time: number(0)?,
            clock: week * WEEK + i64::from(number(4)?),
            place,
            speed: three(32)?,
            satellites: *bytes.get(51)?,
        })
    }

    /// Latitude, longitude in radians, and altitude.
    fn position(&self) -> [f64; 3] {
        const RADIUS: f64 = 6_378_137.0;
        const FLAT: f64 = 6.694_379_990_141_317e-3;
        let [x, y, z] = self.place;
        let out = x.hypot(y);
        let mut lat = z.atan2(out * (1.0 - FLAT));
        let mut round = RADIUS;
        // Each time, the error becomes a hundred times smaller.
        for _ in 0..6 {
            round = RADIUS / (1.0 - FLAT * lat.sin().powi(2)).sqrt();
            lat = (z + FLAT * round * lat.sin()).atan2(out);
        }
        [
            lat,
            y.atan2(x),
            out * lat.cos() + z * lat.sin() - RADIUS * RADIUS / round,
        ]
    }

    /// Where it goes, in degrees from north.
    fn heading(&self, [lat, lon, _]: [f64; 3]) -> f64 {
        let [x, y, z] = self.speed;
        let east = y * lon.cos() - x * lon.sin();
        let north = z * lat.cos() - lat.sin() * (x * lon.cos() + y * lon.sin());
        east.atan2(north).to_degrees().rem_euclid(360.0)
    }
}

/// A sample of a sensor on an expansion bus: the time, the bytes, and which one
/// is right if two have the same time.
type Spread = BTreeMap<i32, ([u8; 2], u8)>;

#[derive(Default)]
struct Reader {
    /// By their numbers. Not all of them exist.
    channels: Vec<Channel>,
    /// The channels that come together in one message.
    groups: BTreeMap<u16, Vec<usize>>,
    fixes: Vec<Fix>,
    /// Number, start and end.
    laps: Vec<(u16, i32, i32)>,
    /// By their numbers on the bus, which are others.
    spread: BTreeMap<u16, Spread>,
    /// Of the last message for the sensor, and whether it was the first half.
    before: BTreeMap<u16, (i32, bool)>,
    date: String,
    clock: String,
}

/// The bytes after a message, or nothing if it is none.
type Rest<'a> = Option<&'a [u8]>;

fn short(bytes: &[u8]) -> Option<u16> {
    Some(u16::from_le_bytes(*bytes.first_chunk()?))
}

fn long(bytes: &[u8]) -> Option<i32> {
    Some(i32::from_le_bytes(*bytes.first_chunk()?))
}

/// Up to the first 0.
fn text(bytes: &[u8]) -> String {
    let letters = bytes.iter().take_while(|it| **it != 0);
    letters
        .map(|it| char::from(*it))
        .collect::<String>()
        .trim()
        .to_owned()
}

/// Takes a message with this many bytes, which ends with a bracket.
fn closed(bytes: &[u8], length: usize) -> Option<(&[u8], &[u8])> {
    let (content, rest) = bytes.split_at_checked(length)?;
    Some((content, rest.strip_prefix(b")")?))
}

impl Reader {
    fn read(&mut self, mut bytes: &[u8]) {
        while bytes.len() > 9 {
            // After something damaged, there may be more of them.
            bytes = self.message(bytes).unwrap_or(&bytes[1..]);
        }
    }

    fn message<'a>(&mut self, bytes: &'a [u8]) -> Rest<'a> {
        let (kind, content) = bytes.split_at_checked(2)?;
        match kind {
            b"<h" => self.named(content),
            b"(S" => {
                let channel = self
                    .channels
                    .get_mut(usize::from(short(content.get(4..)?)?))?;
                let (content, rest) = closed(content, 6 + channel.size)?;
                channel.add(long(content)?, &content[6..]);
                Some(rest)
            }
            b"(M" => {
                let channel = self
                    .channels
                    .get_mut(usize::from(short(content.get(4..)?)?))?;
                let count = usize::from(short(content.get(6..)?)?);
                let (content, rest) = closed(content, 8 + channel.size * count)?;
                let mut time = long(content)?;
                for sample in content[8..].chunks_exact(channel.size.max(1)) {
                    channel.add(time, sample);
                    time = time.checked_add(channel.period)?;
                }
                Some(rest)
            }
            b"(G" => {
                let members = self.groups.get(&short(content.get(4..)?)?)?;
                let size: usize = members.iter().map(|it| self.channels[*it].size).sum();
                let (content, rest) = closed(content, 6 + size)?;
                let mut samples = &content[6..];
                for member in members {
                    let channel = &mut self.channels[*member];
                    let (sample, more) = samples.split_at(channel.size);
                    channel.add(long(content)?, sample);
                    samples = more;
                }
                Some(rest)
            }
            b"(c" => self.expansion(content),
            _ => None,
        }
    }

    /// Sensors on an expansion bus come one by one, or in halves of a
    /// hundredth of a second with five samples.
    fn expansion<'a>(&mut self, content: &'a [u8]) -> Rest<'a> {
        let number = short(content.get(1..)?)?;
        let time = || long(content.get(5..)?);
        let two = |at: usize| -> Option<[u8; 2]> { content.get(at..)?.first_chunk().copied() };
        let first = number & 4 != 0;
        match (content[0], content.get(3..5)?) {
            (0, [0x84, 6]) => {
                let channel = self.channels.get_mut(usize::from(number >> 3))?;
                let (content, rest) = closed(content, 9 + channel.size)?;
                channel.add(long(&content[5..])?, &content[9..]);
                Some(rest)
            }
            (0, [0x84, 8]) => {
                let (_, rest) = closed(content, 13)?;
                let time = time()?;
                self.before.insert(number | 4, (time, first));
                let (late, sure) = if first { (time - 2, 1) } else { (time, 3) };
                self.spread(number, late, two(9)?, sure);
                self.spread(number, time - 4, two(11)?, sure);
                Some(rest)
            }
            (1, [0x84, 2]) => {
                let (_, rest) = closed(content, 7)?;
                if let Some((time, first)) = self.before.get(&(number | 4)) {
                    let time = if *first { time + 2 } else { time - 2 };
                    self.spread(number, time, two(5)?, 2);
                }
                Some(rest)
            }
            _ => None,
        }
    }

    fn spread(&mut self, number: u16, time: i32, sample: [u8; 2], sure: u8) {
        let samples = self.spread.entry(number).or_default();
        let known = samples.entry(time).or_insert((sample, sure));
        if sure > known.1 {
            *known = (sample, sure);
        }
    }

    /// Both have an order, and that is all there is to tell which number on the
    /// bus is which channel. Those in halves are the fast ones.
    fn gather(&mut self) {
        let numbers: BTreeSet<u16> = self.spread.keys().copied().collect();
        let halves = |it: &u16| numbers.contains(&(it | 4)) && numbers.contains(&(it & !4));
        let sensors = |fast: bool| {
            let mut found: Vec<_> = (0..self.channels.len())
                .filter(|it| {
                    let period = self.channels[*it].period;
                    (if fast { 0..=5 } else { 6..=15 }).contains(&period)
                })
                .filter_map(|it| Some((self.channels[it].bus?, it)))
                .collect();
            found.sort_unstable();
            found.into_iter().map(|it| it.1)
        };
        let fast = numbers.iter().filter(|it| *it & 4 == 0 && halves(it));
        let slow = numbers.iter().filter(|it| !halves(it));
        let pairs: Vec<(u16, usize)> = (fast.copied().zip(sensors(true)))
            .chain(slow.copied().zip(sensors(false)))
            .collect();
        for (number, channel) in pairs {
            let mut samples = self.spread.remove(&number).unwrap_or_default();
            for (time, (sample, sure)) in self.spread.remove(&(number | 4)).unwrap_or_default() {
                let known = samples.entry(time).or_insert((sample, sure));
                if sure > known.1 {
                    *known = (sample, sure);
                }
            }
            for (time, (sample, _)) in samples {
                self.channels[channel].add(time, &sample);
            }
        }
    }

    fn named<'a>(&mut self, bytes: &'a [u8]) -> Rest<'a> {
        let name = bytes.get(..4)?;
        let length = usize::try_from(long(&bytes[4..])?).ok()?;
        let content = bytes.get(8..)?;
        // Between them is a version.
        let (content, rest) = content
            .get(1..)?
            .strip_prefix(b">")?
            .split_at_checked(length)?;
        let (end, rest) = rest.split_at_checked(8)?;
        let sum = content
            .iter()
            .fold(0_u16, |sum, it| sum.wrapping_add((*it).into()));
        let good = end[0] == b'<' && &end[1..5] == name && short(&end[5..])? == sum;
        if !good || end[7] != b'>' {
            return None;
        }
        let short_name = name.strip_suffix(b"\0").unwrap_or(name.trim_ascii_end());
        match short_name {
            b"CNF" => {
                // Its times may begin again.
                self.channels.iter_mut().for_each(|it| it.last = None);
                self.read(content);
            }
            b"CHS" => {
                self.define(content);
            }
            b"GRP" => {
                let numbers: Vec<u16> = content.chunks(2).filter_map(short).collect();
                if let [number, _, members @ ..] = &numbers[..] {
                    let members = members.iter().map(|it| usize::from(*it));
                    self.groups.insert(*number, members.collect());
                }
            }
            b"GPS" | b"GPS1" => {
                self.fixes.extend(content.chunks(56).filter_map(Fix::read));
            }
            b"LAP" => {
                self.lap(content);
            }
            b"TMD" => self.date = text(content),
            b"TMT" => self.clock = text(content),
            _ => {}
        }
        // Not all members of a group exist.
        if short_name == b"CNF" {
            let known = |it: &usize| self.channels.get(*it).is_some_and(|it| it.size > 0);
            self.groups.values_mut().for_each(|it| it.retain(known));
        }
        Some(rest)
    }

    fn define(&mut self, content: &[u8]) -> Option<()> {
        let index = usize::from(short(content)?);
        if content.len() < 112 {
            return None;
        }
        if self.channels.len() <= index {
            self.channels.resize_with(index + 1, Channel::default);
        }
        let channel = &mut self.channels[index];
        // The last name is right. The rest stays as it is.
        channel.name = text(&content[32..56]);
        if channel.size == 0 {
            channel.unit = content[12];
            channel.decoder = content[20];
            channel.size = content[72].into();
            channel.period = long(&content[64..])? / 1000;
            let own = content[16] == 1 && content[20] == 20 && short(&content[4..])? != 0;
            let place = (long(&content[8..])?.cast_unsigned(), short(&content[6..])?);
            channel.bus = own.then_some(place);
        }
        Some(())
    }

    fn lap(&mut self, content: &[u8]) -> Option<()> {
        let number = short(content.get(2..)?)?;
        let took = long(content.get(4..)?)?;
        let end = long(content.get(if content.len() >= 32 { 28 } else { 16 }..)?)?;
        // Another part than 0 is a sector.
        let known = self.laps.last().is_some_and(|it| it.0 == number);
        if content[1] == 0 && !known {
            self.laps.push((number, end.checked_sub(took)?, end));
        }
        Some(())
    }

    /// Some loggers get the times of positions wrong by a minute. The clock of
    /// GPS tells them again.
    fn mend(&mut self) {
        let Some(first) = self.fixes.first() else {
            return;
        };
        let (clock, time) = (first.clock, i64::from(first.time));
        for fix in &mut self.fixes {
            // Only the week may be wrong at first.
            let since = (fix.clock - clock + WEEK / 2).rem_euclid(WEEK) - WEEK / 2;
            let right = time + since;
            if (i64::from(fix.time) - right).abs() > 30_000 {
                fix.time = i32::try_from(right).unwrap_or(fix.time);
            }
        }
    }

    /// Without the way out of the pits, and back to them.
    fn whole_laps(&self, begin: i32) -> Vec<(i32, i32)> {
        let mut laps: Vec<(i32, i32)> = self.laps.iter().map(|it| (it.1, it.2)).collect();
        let place = |time: i32| {
            let after = self.fixes.partition_point(|it| it.time < time);
            self.fixes.get(after).or(self.fixes.last())
        };
        if let (Some(first), Some(last)) = (laps.first(), laps.last()) {
            let away = match (place(first.1), place(last.1)) {
                (Some(a), Some(b)) => {
                    let square = |it: usize| (a.place[it] - b.place[it]).powi(2);
                    (square(0) + square(1) + square(2)).sqrt() > NEAR
                }
                // The recording ends together with the lap.
                _ => {
                    let ends = self.channels.iter().filter_map(|it| it.time.last());
                    ends.max().is_none_or(|it| it - last.1 < 1000)
                }
            };
            if away {
                laps.pop();
            }
        }
        if laps.first().is_some_and(|it| it.0 <= begin) {
            laps.remove(0);
        }
        laps
    }

    fn finish(mut self) -> Option<Found> {
        self.gather();
        self.mend();
        // Only the logger itself uses these.
        let own = ["StrtRec", "Master Clk"];
        let used = |it: &&Channel| !it.time.is_empty() && !own.contains(&it.name.as_str());
        let starts = self.channels.iter().filter_map(|it| it.time.first());
        let starts = starts.chain(self.fixes.first().map(|it| &it.time));
        let begin = *starts.chain(self.laps.first().map(|it| &it.1)).min()?;
        let seconds = |time: i32| (f64::from(time) - f64::from(begin)) / 1000.0;
        let created = match self.fixes.last() {
            Some(it) => Some(GPS_BEGIN + it.clock as f64 / 1000.0 - seconds(it.time)),
            // In the time of the place, which nothing tells.
            None => date(&self.date, &self.clock),
        };
        let table = |columns| Table {
            name: NAME.to_owned(),
            created,
            columns,
        };
        let mut tables = Vec::new();
        if !self.fixes.is_empty() {
            let positions: Vec<[f64; 3]> = self.fixes.iter().map(Fix::position).collect();
            let each = |value: &dyn Fn(&Fix, [f64; 3]) -> f64| -> Vec<f64> {
                let both = self.fixes.iter().zip(&positions);
                both.map(|(fix, position)| value(fix, *position)).collect()
            };
            let speed = |[x, y, z]: [f64; 3]| (x * x + y * y + z * z).sqrt();
            tables.push(table(vec![
                column("time", "s", each(&|fix, _| seconds(fix.time))),
                column("GPS Speed", "m/s", each(&|fix, _| speed(fix.speed))),
                column("GPS Latitude", "°", each(&|_, it| it[0].to_degrees())),
                column("GPS Longitude", "°", each(&|_, it| it[1].to_degrees())),
                column("GPS Altitude", "m", each(&|_, it| it[2])),
                column("GPS Heading", "°", each(&Fix::heading)),
                column("GPS Nsat", "", each(&|fix, _| fix.satellites.into())),
            ]));
        }
        let laps = self.whole_laps(begin).into_iter();
        let laps = laps.map(|(start, end)| (seconds(start), seconds(end)));
        let laps = laps.collect();
        tables.extend(self.channels.iter().filter(used).map(|it| {
            table(vec![
                column("time", "s", it.time.iter().map(|it| seconds(*it)).collect()),
                Column {
                    name: it.name.clone(),
                    unit: Some(it.unit().to_owned()),
                    values: it.values.clone(),
                },
            ])
        }));
        Some(Found {
            tables,
            laps,
            ..Found::default()
        })
    }
}

/// From "11/30/2025" and "14:59:19".
fn date(date: &str, clock: &str) -> Option<f64> {
    let (month, rest) = date.split_once('/')?;
    let (day, year) = rest.split_once('/')?;
    instant(&format!("{year}-{month}-{day}T{clock}"))
}

pub fn read(bytes: &[u8]) -> Option<Found> {
    let mut plain = Vec::new();
    let bytes = if bytes.first() == Some(&0x78) {
        // A part of a file is better than nothing.
        let _ = flate2::read::ZlibDecoder::new(bytes).read_to_end(&mut plain);
        &plain[..]
    } else {
        bytes
    };
    let mut reader = Reader::default();
    reader.read(bytes);
    reader.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn named(name: &str, content: &[u8]) -> Vec<u8> {
        let mut name = name.as_bytes().to_vec();
        name.resize(4, 0);
        let sum = content.iter().fold(0_u16, |sum, it| sum + u16::from(*it));
        let length = content.len() as u32;
        let parts: [&[u8]; 9] = [
            b"<h",
            &name,
            &length.to_le_bytes(),
            b"\x01>",
            content,
            b"<",
            &name,
            &sum.to_le_bytes(),
            b">",
        ];
        parts.concat()
    }

    fn channel(index: u8, name: &str, unit: u8, decoder: u8, size: u8) -> Vec<u8> {
        let mut content = [0; 112];
        content[0] = index;
        (content[12], content[20], content[72]) = (unit, decoder, size);
        content[32..32 + name.len()].copy_from_slice(name.as_bytes());
        content[64..68].copy_from_slice(&20_000_u32.to_le_bytes());
        named("CHS", &content)
    }

    fn sample(kind: &[u8], time: i32, rest: &[&[u8]]) -> Vec<u8> {
        [kind, &time.to_le_bytes(), &rest.concat(), b")"].concat()
    }

    fn lap(number: u8, took: i32, end: i32) -> Vec<u8> {
        let mut content = [0; 20];
        content[2] = number;
        content[4..8].copy_from_slice(&took.to_le_bytes());
        content[16..].copy_from_slice(&end.to_le_bytes());
        named("LAP", &content)
    }

    /// At a place on the equator, going north with 10 m/s.
    fn fix(time: i32, clock: i32) -> Vec<u8> {
        let mut content = [0; 56];
        content[..4].copy_from_slice(&time.to_le_bytes());
        content[4..8].copy_from_slice(&clock.to_le_bytes());
        content[12..15].copy_from_slice(&[0, 9, 3]);
        content[16..20].copy_from_slice(&637_813_700_i32.to_le_bytes());
        content[40..44].copy_from_slice(&1000_i32.to_le_bytes());
        content[51] = 9;
        named("GPS", &content)
    }

    fn recording() -> Vec<u8> {
        let group = [7_u16, 2, 2, 9].map(u16::to_le_bytes).concat();
        let about = [
            channel(0, "RPM", 15, 6, 4),
            channel(1, "Battery", VOLTS, 4, 2),
            channel(2, "Gear", 31, 15, 2),
            named("GRP", &group),
        ];
        let float = |it: f32| it.to_le_bytes();
        [
            named("CNF", &about.concat()),
            sample(b"(S", 1000, &[&[0, 0], &float(5000.0)]),
            // The same once more, something damaged, and nothing measured.
            sample(b"(S", 1000, &[&[0, 0], &float(5000.0)]),
            b"(S\x01\x02(M<h".to_vec(),
            sample(b"(S", 1100, &[&[0, 0], &float(f32::INFINITY)]),
            sample(
                b"(M",
                1000,
                &[&[1, 0, 2, 0], &12_000_i16.to_le_bytes(), &[0, 0]],
            ),
            sample(b"(G", 1010, &[&[7, 0], b"3\0"]),
            sample(b"(G", 1020, &[&[7, 0], b"N\0"]),
            fix(1000, 500_000),
            fix(1040 + 65_536, 500_040),
            lap(1, 500, 1500),
            lap(2, 60_000, 61_500),
        ]
        .concat()
    }

    #[test]
    fn reads_channels_positions_and_laps() {
        let found = read(&recording()).unwrap();
        let get = |name: &str| {
            let mut all = found.tables.iter();
            let table = all.find(|it| it.column(name).is_some()).unwrap();
            let values = |name| table.column(name).unwrap().values.clone();
            (values("time"), values(name))
        };
        // The first lap began before anything else.
        assert_eq!(get("RPM").0, [0.0, 0.1]);
        assert_eq!(get("RPM").1[0], 5000.0);
        assert!(get("RPM").1[1].is_nan());
        assert_eq!(get("Battery"), (vec![0.0, 0.02], vec![12.0, 0.0]));
        assert_eq!(get("Gear"), (vec![0.01, 0.02], vec![3.0, 0.0]));
        let (time, speed) = get("GPS Speed");
        assert_eq!((time, speed), (vec![0.0, 0.04], vec![10.0, 10.0]));
        assert!(get("GPS Latitude").1[0].abs() < 1e-9 && get("GPS Altitude").1[0].abs() < 1e-3);
        assert_eq!(get("GPS Heading").1[0], 0.0);
        assert_eq!(found.laps, [(0.5, 60.5)]);
        let created = found.tables[0].created.unwrap();
        assert_eq!(created, GPS_BEGIN + 2304.0 * 604_800.0 + 500.0);
    }

    #[test]
    fn reads_what_is_there_of_a_compressed_one() {
        let mut packed = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::new(6));
        packed.write_all(&recording()).unwrap();
        let packed = packed.finish().unwrap();
        assert_eq!(read(&packed).unwrap().tables.len(), 4);
        assert!(read(&packed[..packed.len() - 40]).is_some());
        assert!(read(b"something else").is_none());
    }

    #[test]
    fn reads_small_numbers() {
        let read = [0x3c00, 0xc000, 0x3555, 0x0001].map(half);
        assert_eq!(read[..2], [1.0, -2.0]);
        assert!((read[2] - 0.333_252).abs() < 1e-6 && read[3] == 2_f64.powi(-24));
    }

    #[test]
    fn reads_dates() {
        let wanted = instant("2025-11-30T14:59:19Z");
        assert_eq!(date("11/30/2025", "14:59:19"), wanted);
        assert_eq!(date("", ""), None);
    }
}
