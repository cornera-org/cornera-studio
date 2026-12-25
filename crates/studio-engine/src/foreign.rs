//! Files of other loggers, apps and games, read as they are: CSV, GPX, Racelogic
//! VBO, AiM XRK, and replays. What their columns mean is up to the catalog.

use crate::aim;
use crate::avro::{Column, Table};
use crate::catalog::Catalog;
use crate::units::Unit;
use crate::world::World;
use crate::{Error, Result, replay};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const EXTENSIONS: [&str; 6] = ["csv", "gpx", "vbo", "xrk", "xrz", replay::EXTENSION];

/// What to read of a file that has more than one session can show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Choice {
    /// Which car. The first one is that of the player.
    pub car: usize,
    /// Where its track is, if the catalog does not tell.
    pub place: Option<World>,
}

/// What there is in a file.
#[derive(Clone, Debug, Default)]
pub struct Found {
    pub tables: Vec<Table>,
    /// As the file has them: start and end, in seconds since the beginning.
    pub laps: Vec<(f64, f64)>,
    /// Session name from the recording, if any.
    pub name: Option<String>,
    /// Track name hint from the recording, if any.
    pub track: Option<String>,
    /// Its time of day is that of the place, and nobody knows which zone.
    pub local_time: bool,
    pub simulation: Option<Simulation>,
}

/// What only games know.
#[derive(Clone, Debug)]
pub struct Simulation {
    /// As the game calls it.
    pub track: String,
    /// Who drives them, and what they are.
    pub cars: Vec<String>,
    /// Where its track lies...
    pub world: World,
    /// ...and whether it really is there.
    pub placed: bool,
}

impl From<Table> for Found {
    fn from(table: Table) -> Self {
        Self {
            tables: vec![table],
            ..Self::default()
        }
    }
}

fn extension(path: &Path) -> Option<String> {
    Some(path.extension()?.to_str()?.to_lowercase())
}

pub fn reads(path: &Path) -> bool {
    extension(path).is_some_and(|it| EXTENSIONS.contains(&it.as_str()))
}

pub fn read(path: &Path, catalog: &Catalog, choice: &Choice) -> Result<Found> {
    let bytes = std::fs::read(path)?;
    let kind = extension(path).unwrap_or_default();
    let mut found = match kind.as_str() {
        replay::EXTENSION => replay::read(&bytes, catalog, choice),
        "xrk" | "xrz" => aim::read(&bytes),
        _ => text(bytes, &kind, catalog),
    }
    .unwrap_or_default();
    let filled = |it: &Table| it.rows() > 1 && it.columns.len() > 1;
    found.tables.retain(filled);
    if found.tables.is_empty() {
        return Err(Error::NotARecording);
    }
    Ok(found)
}

fn text(bytes: Vec<u8>, kind: &str, catalog: &Catalog) -> Option<Found> {
    // Old programs write Latin-1, where only units have special letters.
    let text = String::from_utf8(bytes)
        .unwrap_or_else(|it| it.as_bytes().iter().map(|it| char::from(*it)).collect());
    let text = text.trim_start_matches('\u{feff}');
    match kind {
        "csv" => crate::alfano::read_csv(text).or_else(|| csv(text, catalog)),
        "gpx" => gpx(text).map(Found::from),
        "vbo" => vbo(text).map(Found::from),
        _ => None,
    }
}

/// A name that formulas can use: lower case, with underscores.
pub fn slug(name: &str) -> String {
    let mut slug = String::new();
    for letter in name.chars() {
        if letter.is_alphanumeric() {
            slug.extend(letter.to_lowercase());
        } else if !slug.is_empty() && !slug.ends_with('_') {
            slug.push('_');
        }
    }
    slug.trim_end_matches('_').to_owned()
}

pub fn column(name: &str, unit: &str, values: Vec<f64>) -> Column {
    Column {
        name: name.to_owned(),
        unit: Some(unit.to_owned()),
        values,
    }
}

/// Makes the time begin at 0. Returns when that was.
fn rebase(time: &mut [f64]) -> f64 {
    let start = time.first().copied().unwrap_or(0.0);
    time.iter_mut().for_each(|it| *it -= start);
    start
}

/// Takes the unit out of "Speed (km/h)" or "Speed [km/h]".
fn split_unit(title: &str) -> (&str, Option<&str>) {
    let title = title.trim();
    let open = title.rfind(['(', '[']);
    match open {
        Some(open) if title.ends_with([')', ']']) => (
            title[..open].trim(),
            Some(title[open + 1..title.len() - 1].trim()),
        ),
        _ => (title, None),
    }
}

/// Units as others write them.
fn unit(text: &str) -> Option<&str> {
    let text = match text {
        "kmh" | "kph" | "km/hr" => "km/h",
        "C" | "degC" | "deg C" => "°C",
        "F" | "degF" | "deg F" => "°F",
        "G" => "g",
        "degrees" => "deg",
        "sec" => "s",
        "RPM" | "1/min" => "rpm",
        "volts" => "V",
        _ => text,
    };
    Unit::parse(text).map(|_| text)
}

pub(crate) fn split_line(line: &str, separator: char) -> Vec<String> {
    let mut cells = vec![String::new()];
    let mut quoted = false;
    for letter in line.chars() {
        match letter {
            '"' => quoted = !quoted,
            _ if letter == separator && !quoted => cells.push(String::new()),
            _ => cells.last_mut().expect("never empty").push(letter),
        }
    }
    cells.iter().map(|it| it.trim().to_owned()).collect()
}

fn number(cell: &str, decimal_comma: bool) -> Option<f64> {
    if decimal_comma {
        cell.replace(',', ".").parse().ok()
    } else {
        cell.parse().ok()
    }
}

/// The titles are the last line above the numbers, or the one before it if that
/// one has the units.
fn csv(text: &str, catalog: &Catalog) -> Option<Found> {
    let lines: Vec<&str> = text.lines().filter(|it| !it.trim().is_empty()).collect();
    let sample = lines.get(lines.len() / 2)?;
    let separator = [';', '\t', ',']
        .into_iter()
        .find(|it| sample.contains(*it))?;
    let decimal_comma = separator != ',' && sample.contains(',') && !sample.contains('.');
    let width = split_line(sample, separator).len();
    let rows: Vec<Vec<String>> = lines.iter().map(|it| split_line(it, separator)).collect();
    let is_data =
        |row: &Vec<String>| row.len() == width && number(&row[0], decimal_comma).is_some();
    let first = rows.iter().position(is_data)?;
    let above = |lines: usize| {
        let row = rows.get(first.checked_sub(lines)?)?;
        (row.len() == width).then_some(row)
    };
    // Some units may be unknown here.
    let is_units = |row: &&Vec<String>| {
        let named = row.iter().filter(|it| !it.is_empty());
        let known = named.clone().filter(|it| unit(it).is_some()).count();
        known > 0 && known * 2 >= named.count()
    };
    let units = above(1).filter(is_units).filter(|_| above(2).is_some());
    let titles = above(if units.is_some() { 2 } else { 1 })?;

    let mut columns: Vec<Column> = titles
        .iter()
        .enumerate()
        .map(|(index, title)| {
            let (name, own) = split_unit(title);
            let symbol = own.or(units.map(|it| it[index].as_str())).and_then(unit);
            Column {
                name: name.to_owned(),
                unit: Some(symbol.unwrap_or_default().to_owned()),
                values: Vec::new(),
            }
        })
        .collect();
    for row in rows[first..].iter().filter(|it| is_data(it)) {
        for (column, cell) in columns.iter_mut().zip(row) {
            // An empty cell means that nothing changed.
            let value = number(cell, decimal_comma)
                .or(column.values.last().copied())
                .unwrap_or(f64::NAN);
            column.values.push(value);
        }
    }
    columns.retain(|it| !it.name.is_empty() && it.values.iter().any(|it| it.is_finite()));

    let is_time = |it: &Column| {
        let field = catalog.field("csv", &slug(&it.name));
        field.channel.as_deref() == Some("time")
    };
    let place = columns.iter().position(is_time)?;
    let mut time = columns.remove(place);
    let start = rebase(&mut time.values);
    let own = time.unit.take().filter(|it| !it.is_empty());
    let unit = own.unwrap_or_else(|| "s".to_owned());
    let start = start * Unit::parse(&unit)?.scale;
    columns.insert(0, column("time", &unit, time.values));
    // AiM's Race Studio tells when the car was at the finish line, in seconds.
    let beacons = rows[..first]
        .iter()
        .find(|it| slug(&it[0]) == "beacon_markers");
    let beacons: Vec<f64> = beacons
        .into_iter()
        .flat_map(|it| &it[1..])
        .filter_map(|it| Some(number(it, decimal_comma)? - start))
        .collect();
    Some(Found {
        tables: vec![Table {
            name: "csv".into(),
            // Only a date is that large.
            created: (start > 1e8).then_some(start),
            columns,
        }],
        laps: beacons.windows(2).map(|it| (it[0], it[1])).collect(),
        ..Found::default()
    })
}

/// "2026-09-12T09:40:00.5Z" as Unix time.
pub fn instant(text: &str) -> Option<f64> {
    let (date, clock) = text.trim().trim_end_matches('Z').split_once('T')?;
    let mut date = date.split('-').map(|it| it.parse::<i64>().ok());
    let (year, month, day) = (date.next()??, date.next()??, date.next()??);
    let clock = clock.split(['+', '-']).next()?;
    let mut clock = clock.split(':').map(|it| it.parse::<f64>().ok());
    let seconds = clock.next()?? * 3600.0 + clock.next()?? * 60.0 + clock.next()??;
    // Days since 1970, with the year beginning in March.
    let (year, month) = (year - i64::from(month <= 2), (month + 9) % 12);
    let days = year * 365 + year.div_euclid(4) - year.div_euclid(100)
        + year.div_euclid(400)
        + (month * 153 + 2) / 5
        + day
        - 1
        - 719_468;
    Some(days as f64 * 86_400.0 + seconds)
}

fn gpx(text: &str) -> Option<Table> {
    use quick_xml::events::Event;

    let mut reader = quick_xml::Reader::from_str(text);
    let (mut time, mut lat, mut lon) = (Vec::new(), Vec::new(), Vec::new());
    let (mut alt, mut speed) = (Vec::new(), Vec::new());
    let mut inside = String::new();
    loop {
        match reader.read_event().ok()? {
            Event::Start(tag) => {
                let name = tag.local_name().as_ref().to_owned();
                if name == "trkpt" {
                    let read = |name: &str| -> Option<f64> {
                        let value = tag.try_get_attribute(name).ok()??;
                        value.value.parse().ok()
                    };
                    lat.push(read("lat")?);
                    lon.push(read("lon")?);
                    for column in [&mut time, &mut alt, &mut speed] {
                        column.push(f64::NAN);
                    }
                }
                inside = name;
            }
            Event::Text(content) => {
                let (column, value) = match inside.as_str() {
                    "time" => (&mut time, instant(&content)),
                    "ele" => (&mut alt, content.trim().parse().ok()),
                    "speed" => (&mut speed, content.trim().parse().ok()),
                    _ => continue,
                };
                if let (Some(last), Some(value)) = (column.last_mut(), value) {
                    *last = value;
                }
            }
            Event::End(_) => inside.clear(),
            Event::Eof => break,
            _ => {}
        }
    }
    let created = rebase(&mut time);
    if !created.is_finite() {
        return None;
    }
    let mut columns = vec![
        column("time", "s", time),
        column("latitude", "°", lat),
        column("longitude", "°", lon),
    ];
    if speed.iter().all(|it| it.is_finite()) {
        let speed = speed.iter().map(|it| it * 3.6).collect();
        columns.push(column("speed", "km/h", speed));
    }
    if alt.iter().all(|it| it.is_finite()) {
        columns.push(column("altitude", "m", alt));
    }
    Some(Table {
        name: "gpx".into(),
        created: Some(created),
        columns,
    })
}

/// Racelogic: sections in brackets, numbers between spaces, positions in
/// minutes with west as positive.
fn vbo(text: &str) -> Option<Table> {
    let section = |name: &str| {
        let begin = text.lines().position(|it| it.trim() == name)?;
        let lines = text.lines().skip(begin + 1);
        Some(lines.take_while(|it| !it.trim_start().starts_with('[')))
    };
    let names: Vec<&str> = section("[column names]")?
        .flat_map(str::split_whitespace)
        .collect();
    let mut columns: Vec<Vec<f64>> = vec![Vec::new(); names.len()];
    for line in section("[data]")? {
        let row: Vec<f64> = line
            .split_whitespace()
            .map_while(|it| it.parse().ok())
            .collect();
        if row.len() == names.len() {
            for (column, value) in columns.iter_mut().zip(row) {
                column.push(value);
            }
        }
    }
    let columns = names.into_iter().zip(columns).map(|(name, mut values)| {
        let mut change = |change: &dyn Fn(f64) -> f64| {
            values.iter_mut().for_each(|it| *it = change(*it));
        };
        let unit = match name {
            "time" => {
                // 094000.50 is 9:40:00.5.
                change(&|it| {
                    let (hours, minutes) = ((it / 1e4).floor(), (it / 100.0).floor() % 100.0);
                    hours * 3600.0 + minutes * 60.0 + it % 100.0
                });
                rebase(&mut values);
                "s"
            }
            "lat" | "latitude" => {
                change(&|it| it / 60.0);
                "°"
            }
            "long" | "longitude" => {
                change(&|it| -it / 60.0);
                "°"
            }
            "velocity" => "km/h",
            "heading" => "°",
            "height" => "m",
            _ => "",
        };
        column(name, unit, values)
    });
    Some(Table {
        name: "vbo".into(),
        created: None,
        columns: columns.collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values<'a>(found: &'a Table, name: &str) -> &'a [f64] {
        &found.column(name).unwrap().values
    }

    fn csv(text: &str) -> Table {
        super::csv(text, &Catalog::load([]).0)
            .unwrap()
            .tables
            .remove(0)
    }

    #[test]
    fn reads_csv_with_units_in_the_titles() {
        let found = csv(
            "Logger 5\nTime (s),Latitude,Longitude,Speed (mph),Oil Temp [C]\n\
             0.1,46.1,3.1,100,80\n0.2,46.2,3.2,,81\n",
        );
        assert_eq!(values(&found, "time"), [0.0, 0.1]);
        assert_eq!(values(&found, "Speed"), [100.0, 100.0]);
        assert_eq!(found.column("Speed").unwrap().unit.as_deref(), Some("mph"));
        let oil = found.column("Oil Temp").unwrap();
        assert_eq!(oil.unit.as_deref(), Some("°C"));
        assert_eq!(oil.values, [80.0, 81.0]);
    }

    #[test]
    fn reads_csv_with_a_line_of_units_and_decimal_commas() {
        let found = csv("Time;RPM;Name\ns;rpm;\n1,5;9000;x\n1,6;9100;x\n1,7;9200;x\n");
        assert_eq!(found.columns.len(), 2);
        assert_eq!(values(&found, "RPM"), [9000.0, 9100.0, 9200.0]);
        assert!((values(&found, "time")[2] - 0.2).abs() < 1e-9);
    }

    /// As AiM's Race Studio 3 exports it.
    #[test]
    fn reads_csv_below_a_description() {
        let found = csv(
            "\"Format\",\"AIM CSV File\"\n\"Session\",\"Le Mans\"\n\"Sample Rate\",\"20\"\n\n\
             \"Time\",\"GPS Speed\",\"GPS Nsat\",\"GPS Latitude\",\"Water Temp\"\n\
             \"s\",\"km/h\",\"#\",\"deg\",\"C\"\n\n\
             \"0.000\",\"101.5\",\"9\",\"47.95\",\"81\"\n\"0.050\",\"102.5\",\"9\",\"47.96\",\"81\"\n",
        );
        assert_eq!(values(&found, "GPS Speed"), [101.5, 102.5]);
        assert_eq!(
            found.column("Water Temp").unwrap().unit.as_deref(),
            Some("°C")
        );
        assert_eq!(found.column("GPS Nsat").unwrap().unit.as_deref(), Some(""));
    }

    #[test]
    fn takes_the_laps_of_race_studio() {
        let text = "\"Format\",\"AiM CSV File\"\n\"Beacon Markers\",\"1.5\",\"3.25\",\"4\"\n\n\
                    \"Time\",\"RPM\"\n\"s\",\"rpm\"\n\n\"0.5\",\"9000\"\n\"1.0\",\"9100\"\n";
        let found = super::csv(text, &Catalog::load([]).0).unwrap();
        assert_eq!(found.laps, [(1.0, 2.75), (2.75, 3.5)]);
    }

    #[test]
    fn reads_gpx() {
        let text = r#"<?xml version="1.0"?><gpx><trk><trkseg>
            <trkpt lat="46.1" lon="3.1"><ele>200</ele><time>2026-09-12T09:40:00Z</time></trkpt>
            <trkpt lat="46.2" lon="3.2"><ele>201</ele><time>2026-09-12T09:40:01.5Z</time></trkpt>
            </trkseg></trk></gpx>"#;
        let found = gpx(text).unwrap();
        assert_eq!(found.created, Some(1_789_206_000.0));
        assert_eq!(values(&found, "time"), [0.0, 1.5]);
        assert_eq!(values(&found, "altitude"), [200.0, 201.0]);
    }

    #[test]
    fn reads_vbo() {
        let text = "File created\n\n[column names]\nsats time lat long velocity RPM\n\n[data]\n\
                    008 094059.90 2766.0 -186.0 100.5 9000\n008 094100.10 2766.6 -186.6 101 9100\n";
        let found = vbo(text).unwrap();
        assert!((values(&found, "time")[1] - 0.2).abs() < 1e-6);
        assert!((values(&found, "lat")[0] - 46.1).abs() < 1e-9);
        assert!((values(&found, "long")[0] - 3.1).abs() < 1e-9);
        assert_eq!(values(&found, "RPM"), [9000.0, 9100.0]);
    }

    #[test]
    fn knows_dates() {
        assert_eq!(instant("1970-01-01T00:00:00Z"), Some(0.0));
        assert_eq!(instant("2000-03-01T00:00:01+00:00"), Some(951_868_801.0));
    }
}
