//! Alfano data logger exports (Alfano 6 / 7).
//!
//! Supports ADA session folders and archives (`SN*.csv` plus `LAP_<n>_*.csv`),
//! standalone raw `LAP_<n>_*.csv` files, and ADA "classic Excel" single-file
//! CSV exports. Format details are informed by OpenSourceRacingAnalytics
//! (Apache-2.0) and DovesDataViewer (GPL-3.0).

use crate::avro::Table;
use crate::foreign::{Found, column, instant, split_line};
use crate::geo::{Frame, distance};
use crate::{Error, Result};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

/// The name of its streams, for the catalog.
const NAME: &str = "alfano";
const DEFAULT_RATE: f64 = 10.0;
const RPM_SUB_COLS: [&str; 5] = [
    "rpm 1 20hz",
    "rpm 2 50hz",
    "rpm 3 50hz",
    "rpm 4 50hz",
    "rpm 5 50hz",
];

/// Returns `true` when `folder` contains an Alfano session export.
pub fn is_folder(folder: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return false;
    };
    let mut has_summary = false;
    let mut laps: Vec<(u32, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|it| it.to_str()) else {
            continue;
        };
        if is_summary_file(name) {
            has_summary = true;
        } else if let Some(num) = lap_number(name) {
            laps.push((num, path));
        }
    }
    if laps.is_empty() {
        return false;
    }
    if has_summary {
        return true;
    }
    laps.sort_by_key(|(num, path)| (*num, path.clone()));
    let Some((_, first)) = laps.first() else {
        return false;
    };
    let Ok(bytes) = std::fs::read(first) else {
        return false;
    };
    let text = decode(&bytes);
    text.lines()
        .find(|line| !line.trim().is_empty())
        .is_some_and(is_raw_lap_header)
}

/// Reads an Alfano session folder (`SN*.csv` + `LAP_<n>_*.csv`).
pub fn read_folder(folder: &Path) -> Result<Found> {
    let mut summary_path: Option<PathBuf> = None;
    let mut lap_files: Vec<(u32, PathBuf)> = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let path = entry?.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|it| it.to_str()) else {
            continue;
        };
        if summary_path.is_none() && is_summary_file(name) {
            summary_path = Some(path);
        } else if let Some(num) = lap_number(name) {
            lap_files.push((num, path));
        }
    }
    if lap_files.is_empty() {
        return Err(Error::NotARecording);
    }
    lap_files.sort_by_key(|(num, path)| (*num, path.clone()));

    let summary = summary_path
        .as_deref()
        .and_then(|path| std::fs::read(path).ok())
        .map(|bytes| parse_summary(&decode(&bytes)))
        .unwrap_or_default();

    let mut headers: Vec<String> = Vec::new();
    let mut raw_cols: Vec<Vec<f64>> = Vec::new();
    let mut saw_decimal: Vec<bool> = Vec::new();
    let mut times: Vec<f64> = Vec::new();
    let mut laps: Vec<(f64, f64)> = Vec::new();
    // Rows where one lap ends and the next begins.
    let mut joints: Vec<usize> = Vec::new();
    let mut cursor_time = 0.0;
    let mut lap_index = 0usize;

    for (lap_num, path) in &lap_files {
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        let text = decode(&bytes);
        let Some(parsed) = parse_raw_lap(&text) else {
            continue;
        };
        if parsed.rows.is_empty() {
            continue;
        }

        if headers.is_empty() {
            headers = parsed.headers.clone();
            raw_cols = vec![Vec::new(); headers.len()];
            saw_decimal = vec![false; headers.len()];
        }
        let col_map: Vec<Option<usize>> = headers
            .iter()
            .map(|h| {
                let target = h.to_lowercase();
                parsed
                    .headers
                    .iter()
                    .position(|p| p.to_lowercase() == target)
            })
            .collect();
        for (dst, src) in col_map.iter().enumerate() {
            if let Some(src) = *src {
                saw_decimal[dst] |= parsed.saw_decimal[src];
            }
        }

        let n = parsed.rows.len();
        let start_row = usize::from(lap_index > 0);
        let timed = summary
            .lap_times
            .get(lap_num)
            .copied()
            .filter(|&d| d > 0.0 && n >= 2);
        if let Some(duration) = timed {
            let lap_start = cursor_time;
            let lap_end = cursor_time + duration;
            laps.push((lap_start, lap_end));
            for (i, row) in parsed.rows.iter().enumerate().skip(start_row) {
                times.push(lap_start + duration * (i as f64 / (n - 1) as f64));
                push_mapped_row(&mut raw_cols, &col_map, row);
            }
            cursor_time = lap_end;
            joints.push(times.len() - 1);
        } else {
            let step = 1.0 / summary.sample_rate;
            for (i, row) in parsed.rows.iter().enumerate().skip(start_row) {
                times.push(cursor_time + i as f64 * step);
                push_mapped_row(&mut raw_cols, &col_map, row);
            }
            cursor_time += n.saturating_sub(1) as f64 * step;
        }
        lap_index += 1;
    }

    if times.len() <= 1 || headers.is_empty() {
        return Err(Error::NotARecording);
    }

    // There, the logger puts a point of its finish line instead of the position,
    // which can be many metres to the side.
    for (header, values) in headers.iter().zip(&mut raw_cols) {
        if matches!(header.to_lowercase().as_str(), "lat." | "lon.") {
            for &row in &joints {
                if row > 0 && row + 1 < values.len() {
                    values[row] = f64::midpoint(values[row - 1], values[row + 1]);
                }
            }
        }
    }

    let tables = build_raw_tables(
        &headers,
        &raw_cols,
        &saw_decimal,
        &times,
        summary.created,
        summary.sample_rate,
    );
    if tables.is_empty() {
        return Err(Error::NotARecording);
    }
    Ok(Found {
        tables,
        laps,
        name: summary.name,
        track: summary.track,
        local_time: true,
        simulation: None,
    })
}

/// Reads a single Alfano CSV file (standalone raw `LAP_*.csv` or ADA "classic Excel" CSV).
/// Returns `None` for non-Alfano CSVs so `foreign::csv` handles them unchanged.
pub fn read_csv(text: &str) -> Option<Found> {
    let lines: Vec<&str> = text.lines().filter(|it| !it.trim().is_empty()).collect();
    let first = *lines.first()?;

    if is_raw_lap_header(first) {
        let sep = detect_delimiter(first);
        let lower: Vec<String> = split_line(first, sep)
            .into_iter()
            .map(|it| it.to_lowercase())
            .collect();
        if !lower.iter().any(|h| h == "time" || h == "absolute time") {
            let parsed = parse_raw_lap(text)?;
            if parsed.rows.len() <= 1 {
                return None;
            }
            let n = parsed.rows.len();
            let mut raw_cols = vec![Vec::with_capacity(n); parsed.headers.len()];
            let mut times = Vec::with_capacity(n);
            for (i, row) in parsed.rows.iter().enumerate() {
                times.push(i as f64 / DEFAULT_RATE);
                for (dst, col) in raw_cols.iter_mut().enumerate() {
                    col.push(row.get(dst).copied().unwrap_or(f64::NAN));
                }
            }
            let tables = build_raw_tables(
                &parsed.headers,
                &raw_cols,
                &parsed.saw_decimal,
                &times,
                None,
                DEFAULT_RATE,
            );
            if tables.is_empty() {
                return None;
            }
            return Some(Found {
                tables,
                ..Found::default()
            });
        }
    }

    parse_ada_excel(&lines)
}

fn decode(bytes: &[u8]) -> String {
    let text = String::from_utf8(bytes.to_vec())
        .unwrap_or_else(|err| err.as_bytes().iter().map(|&b| char::from(b)).collect());
    text.trim_start_matches('\u{feff}').to_owned()
}

fn is_summary_file(name: &str) -> bool {
    let lower = name.to_lowercase();
    if !lower.starts_with("sn") || !lower.ends_with(".csv") {
        return false;
    }
    matches!(lower.as_bytes().get(2), Some(b'0'..=b'9' | b'_'))
}

fn lap_number(name: &str) -> Option<u32> {
    let lower = name.to_lowercase();
    let rest = lower.strip_prefix("lap_")?.strip_suffix(".csv")?;
    let digits = rest.split('_').next()?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

fn is_raw_lap_header(line: &str) -> bool {
    let sep = detect_delimiter(line);
    let cols: Vec<String> = split_line(line, sep)
        .into_iter()
        .map(|it| it.to_lowercase())
        .collect();
    let has_partiel = cols.iter().any(|c| c == "partiel");
    let has_signal = cols
        .iter()
        .any(|c| matches!(c.as_str(), "rpm" | "speed gps" | "lat."));
    has_partiel && has_signal
}

fn detect_delimiter(line: &str) -> char {
    let semis = line.bytes().filter(|&b| b == b';').count();
    let commas = line.bytes().filter(|&b| b == b',').count();
    if semis > commas { ';' } else { ',' }
}

fn detect_decimal_comma(lines: &[&str], delimiter: char) -> bool {
    if delimiter == ',' {
        return false;
    }
    let mut period_votes = 0usize;
    let mut comma_votes = 0usize;
    for line in lines.iter().take(50) {
        for field in split_line(line, delimiter) {
            if field.contains('.') && field.contains(',') {
                return field.rfind(',') > field.rfind('.');
            }
            if is_decimal_token(&field, '.') && !has_three_after(&field, '.') {
                period_votes += 1;
            } else if is_decimal_token(&field, ',') && !has_three_after(&field, ',') {
                comma_votes += 1;
            }
        }
    }
    comma_votes > period_votes
}

fn is_decimal_token(field: &str, sep: char) -> bool {
    let body = field.strip_prefix('-').unwrap_or(field);
    let Some((int_part, frac_part)) = body.split_once(sep) else {
        return false;
    };
    !int_part.is_empty()
        && !frac_part.is_empty()
        && int_part.bytes().all(|b| b.is_ascii_digit())
        && frac_part.bytes().all(|b| b.is_ascii_digit())
}

fn has_three_after(field: &str, sep: char) -> bool {
    field
        .rsplit_once(sep)
        .is_some_and(|(_, frac)| frac.len() == 3 && frac.bytes().all(|b| b.is_ascii_digit()))
}

fn parse_number(cell: &str, decimal_comma: bool) -> Option<f64> {
    let trimmed = cell.trim();
    if trimmed.is_empty() {
        return None;
    }
    let normalized = if decimal_comma {
        trimmed.replace('.', "").replace(',', ".")
    } else {
        trimmed.replace(',', "")
    };
    let value: f64 = normalized.parse().ok()?;
    value.is_finite().then_some(value)
}

fn parse_duration(cell: &str, decimal_comma: bool) -> Option<f64> {
    let value = parse_number(cell, decimal_comma)?;
    if value <= 0.0 {
        return None;
    }
    let has_decimal = cell.contains('.') || cell.contains(',');
    let seconds = if !has_decimal && value >= 1000.0 {
        value / 1000.0
    } else {
        value
    };
    Some(seconds)
}

struct Summary {
    created: Option<f64>,
    track: Option<String>,
    name: Option<String>,
    sample_rate: f64,
    lap_times: BTreeMap<u32, f64>,
}

impl Default for Summary {
    fn default() -> Self {
        Self {
            created: None,
            track: None,
            name: None,
            sample_rate: DEFAULT_RATE,
            lap_times: BTreeMap::new(),
        }
    }
}

fn parse_summary(text: &str) -> Summary {
    let mut lines = text.lines().filter(|it| !it.trim().is_empty());
    let Some(first) = lines.next() else {
        return Summary::default();
    };
    let sep = detect_delimiter(first);
    let meta = split_line(first, sep);
    let field = |idx: usize| meta.get(idx).map(|s| s.trim()).unwrap_or("");

    let created = parse_date_time(field(0), field(1));
    let track = clean_track(field(4));
    let parts: Vec<String> = [field(5), field(19), field(20)]
        .into_iter()
        .filter_map(clean_label)
        .collect();
    let name = (!parts.is_empty()).then(|| parts.join(" · "));
    let sample_rate = field(18)
        .parse::<f64>()
        .ok()
        .filter(|rate| (1.0..=100.0).contains(rate))
        .unwrap_or(DEFAULT_RATE);

    let mut lap_times = BTreeMap::new();
    let Some(header_line) = lines.next() else {
        return Summary {
            created,
            track,
            name,
            sample_rate,
            lap_times,
        };
    };
    let headers: Vec<String> = split_line(header_line, sep)
        .into_iter()
        .map(|it| it.to_lowercase())
        .collect();
    let lap_col = headers.iter().position(|h| h == "lap").unwrap_or(0);
    let time_col = headers.iter().position(|h| h == "time lap").unwrap_or(1);
    let rest: Vec<&str> = lines.collect();
    let decimal_comma = detect_decimal_comma(&rest, sep);
    for line in rest {
        let cells = split_line(line, sep);
        let Some(lap_str) = cells.get(lap_col) else {
            continue;
        };
        let Some(time_str) = cells.get(time_col) else {
            continue;
        };
        let Ok(lap_num) = lap_str.trim().parse::<u32>() else {
            continue;
        };
        if let Some(seconds) = parse_duration(time_str, decimal_comma) {
            lap_times.insert(lap_num, seconds);
        }
    }

    Summary {
        created,
        track,
        name,
        sample_rate,
        lap_times,
    }
}

fn parse_date_time(date: &str, clock: &str) -> Option<f64> {
    let date_parts: Vec<&str> = date.split(['-', '/']).collect();
    if date_parts.len() != 3
        || !date_parts
            .iter()
            .all(|p| p.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let (year, month, day) = if date_parts[0].len() == 4 {
        (date_parts[0], date_parts[1], date_parts[2])
    } else if date_parts[2].len() == 4 {
        (date_parts[2], date_parts[1], date_parts[0])
    } else {
        return None;
    };
    let clock_parts: Vec<&str> = clock.split(':').collect();
    let iso_clock = match clock_parts.as_slice() {
        [h, m] => format!("{h}:{m}:00"),
        [h, m, s] => format!("{h}:{m}:{s}"),
        _ => return None,
    };
    instant(&format!("{year}-{month}-{day}T{iso_clock}"))
}

fn clean_label(raw: &str) -> Option<String> {
    let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() || collapsed.eq_ignore_ascii_case("NOT USED") {
        None
    } else {
        Some(collapsed)
    }
}

fn clean_track(raw: &str) -> Option<String> {
    let mut text = raw.trim();
    if let Some(after) = text.strip_prefix('*')
        && let Some(end) = after.find('*')
        && !after[..end].contains(char::is_whitespace)
    {
        text = &after[end + 1..];
    }
    // The logger's app adds the day on which it was drawn.
    let words: Vec<&str> = text.split_whitespace().collect();
    let is_day = |it: &str| it.len() == 8 && it.split('/').filter(|it| it.len() == 2).count() == 3;
    match words.split_last() {
        Some((last, rest)) if !rest.is_empty() && is_day(last) => clean_label(&rest.join(" ")),
        _ => clean_label(text),
    }
}

struct RawLap {
    headers: Vec<String>,
    rows: Vec<Vec<f64>>,
    saw_decimal: Vec<bool>,
}

fn parse_raw_lap(text: &str) -> Option<RawLap> {
    let mut lines = text.lines().filter(|it| !it.trim().is_empty());
    let header_line = lines.next()?;
    let sep = detect_delimiter(header_line);
    let headers = split_line(header_line, sep);
    if headers.len() < 2 {
        return None;
    }
    let data_lines: Vec<&str> = lines.collect();
    let decimal_comma = detect_decimal_comma(&data_lines, sep);
    let dec_sep = if decimal_comma { ',' } else { '.' };
    let mut saw_decimal = vec![false; headers.len()];
    let mut rows = Vec::with_capacity(data_lines.len());
    for line in data_lines {
        let cells = split_line(line, sep);
        if cells.iter().all(String::is_empty) {
            continue;
        }
        let mut row = Vec::with_capacity(headers.len());
        let mut any_finite = false;
        for (col, seen) in saw_decimal.iter_mut().enumerate() {
            let cell = cells.get(col).map(String::as_str).unwrap_or("");
            match parse_number(cell, decimal_comma) {
                Some(v) => {
                    any_finite = true;
                    if cell.contains(dec_sep) {
                        *seen = true;
                    }
                    row.push(v);
                }
                None => row.push(f64::NAN),
            }
        }
        if any_finite {
            rows.push(row);
        }
    }
    Some(RawLap {
        headers,
        rows,
        saw_decimal,
    })
}

fn push_mapped_row(raw_cols: &mut [Vec<f64>], col_map: &[Option<usize>], row: &[f64]) {
    for (dst, src) in col_map.iter().enumerate() {
        let val = src
            .and_then(|idx| row.get(idx).copied())
            .unwrap_or(f64::NAN);
        raw_cols[dst].push(val);
    }
}

fn build_raw_tables(
    headers: &[String],
    raw_cols: &[Vec<f64>],
    saw_decimal: &[bool],
    times: &[f64],
    created: Option<f64>,
    sample_rate: f64,
) -> Vec<Table> {
    let lower: Vec<String> = headers.iter().map(|h| h.to_lowercase()).collect();
    let find = |name: &str| lower.iter().position(|h| h == name);

    let lat_idx = find("lat.");
    let lon_idx = find("lon.");
    let gps = scale_gps(
        lat_idx.map(|i| raw_cols[i].as_slice()),
        lon_idx.map(|i| raw_cols[i].as_slice()),
    );

    let rpm_idx = find("rpm");
    let sub_indices: Option<[usize; 5]> = RPM_SUB_COLS
        .iter()
        .map(|name| find(name))
        .collect::<Option<Vec<_>>>()
        .and_then(|v| v.try_into().ok());
    let rpm_table = unpack_rpm(
        times,
        sample_rate,
        created,
        rpm_idx.map(|i| raw_cols[i].as_slice()),
        sub_indices.map(|ids| ids.map(|i| raw_cols[i].as_slice())),
        find("rpm 1 20hz").map(|i| raw_cols[i].as_slice()),
    );

    let mut columns = vec![column("time", "s", times.to_vec())];
    for (idx, header) in headers.iter().enumerate() {
        let name = lower[idx].as_str();
        if rpm_table.is_some() && (name == "rpm" || is_rpm_sub_col(name)) {
            continue;
        }
        if is_rpm_sub_col(name) {
            continue;
        }
        if Some(idx) == lat_idx {
            if let Some((lat, _)) = &gps {
                columns.push(column(header, "°", lat.clone()));
            }
            continue;
        }
        if Some(idx) == lon_idx {
            if let Some((_, lon)) = &gps {
                columns.push(column(header, "°", lon.clone()));
            }
            continue;
        }

        let raw = &raw_cols[idx];
        let (unit, values) = match name {
            "speed gps" => {
                let scale = if saw_decimal[idx] {
                    1.0
                } else {
                    detect_speed_scale(raw, times, gps.as_ref())
                };
                ("km/h", scale_div(raw, scale))
            }
            "speed rear" | "speed sensor" => {
                if all_zero(raw) {
                    continue;
                }
                let scale = if saw_decimal[idx] { 1.0 } else { 10.0 };
                ("km/h", scale_div(raw, scale))
            }
            "t1" | "t2" | "t3" | "t4" | "t5" | "t6" => {
                if all_zero(raw) {
                    continue;
                }
                let scale = if saw_decimal[idx] { 1.0 } else { 10.0 };
                ("°C", scale_div(raw, scale))
            }
            "gf. x" | "gf. y" | "gf. z" => {
                let Some(scaled) = scale_gforce(raw, name == "gf. y") else {
                    continue;
                };
                ("g", scaled)
            }
            "orientation" => {
                if all_zero(raw) {
                    continue;
                }
                let max_val = max_finite(raw);
                let divisor = if max_val > 360.0 { 100.0 } else { 1.0 };
                let wrapped = raw
                    .iter()
                    .map(|&v| {
                        if v.is_finite() {
                            (v / divisor).rem_euclid(360.0)
                        } else {
                            f64::NAN
                        }
                    })
                    .collect();
                ("°", wrapped)
            }
            "altitude" => {
                if all_zero(raw) {
                    continue;
                }
                let scale = if saw_decimal[idx] { 1.0 } else { 10.0 };
                ("m", scale_div(raw, scale))
            }
            "gear" => {
                if all_zero(raw) {
                    continue;
                }
                ("", raw.clone())
            }
            "partiel" => {
                if distinct_count(raw) < 2 {
                    continue;
                }
                ("", raw.clone())
            }
            "lambda" => {
                if all_zero(raw) {
                    continue;
                }
                let max_val = max_finite(raw);
                let divisor = if max_val > 100.0 {
                    1000.0
                } else if max_val > 10.0 {
                    100.0
                } else {
                    1.0
                };
                ("", scale_div(raw, divisor))
            }
            "rpm" => {
                if all_zero(raw) {
                    continue;
                }
                ("rpm", raw.clone())
            }
            _ => {
                if all_zero(raw) {
                    continue;
                }
                ("", raw.clone())
            }
        };
        columns.push(column(header, unit, values));
    }

    let mut tables = Vec::new();
    if columns.len() > 1 && times.len() > 1 {
        tables.push(Table {
            name: NAME.into(),
            created,
            columns,
        });
    }
    if let Some(rpm_table) = rpm_table {
        tables.push(rpm_table);
    }
    tables
}

fn is_rpm_sub_col(lower: &str) -> bool {
    RPM_SUB_COLS.contains(&lower)
}

fn scale_gps(lat: Option<&[f64]>, lon: Option<&[f64]>) -> Option<(Vec<f64>, Vec<f64>)> {
    let (lat, lon) = (lat?, lon?);
    let has_fix = lat
        .iter()
        .zip(lon)
        .any(|(&la, &lo)| la.is_finite() && lo.is_finite() && (la != 0.0 || lo != 0.0));
    if !has_fix {
        return None;
    }
    let max_lat = lat
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .map(f64::abs)
        .fold(0.0, f64::max);
    let max_lon = lon
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .map(f64::abs)
        .fold(0.0, f64::max);
    let scale = if max_lat > 90.0 || max_lon > 180.0 {
        1_000_000.0
    } else {
        1.0
    };
    Some((scale_div(lat, scale), scale_div(lon, scale)))
}

fn detect_speed_scale(raw_speed: &[f64], times: &[f64], gps: Option<&(Vec<f64>, Vec<f64>)>) -> f64 {
    let Some((lat, lon)) = gps else {
        return 10.0;
    };
    let Some((&lat0, &lon0)) = lat
        .iter()
        .zip(lon)
        .find(|&(&la, &lo)| la.is_finite() && lo.is_finite() && (la != 0.0 || lo != 0.0))
    else {
        return 10.0;
    };
    let frame = Frame::new(lat0, lon0);
    let mut ratios = Vec::new();
    for i in 1..times.len() {
        let dt = times[i] - times[i - 1];
        if !(0.02..=0.5).contains(&dt) {
            continue;
        }
        let (la0, lo0, la1, lo1) = (lat[i - 1], lon[i - 1], lat[i], lon[i]);
        if !la0.is_finite()
            || !lo0.is_finite()
            || !la1.is_finite()
            || !lo1.is_finite()
            || (la0 == 0.0 && lo0 == 0.0)
            || (la1 == 0.0 && lo1 == 0.0)
        {
            continue;
        }
        let gps_kmh = distance(frame.point(la0, lo0), frame.point(la1, lo1)) / dt * 3.6;
        let speed = raw_speed[i];
        if gps_kmh >= 15.0 && speed.is_finite() && speed > 0.0 {
            ratios.push(speed / gps_kmh);
        }
    }
    if ratios.len() < 10 {
        return 10.0;
    }
    let Some(med) = median(&mut ratios) else {
        return 10.0;
    };
    if med > 3.5 { 10.0 } else { 1.0 }
}

fn scale_gforce(raw: &[f64], negate: bool) -> Option<Vec<f64>> {
    if all_zero(raw) {
        return None;
    }
    let mut finite: Vec<f64> = raw.iter().copied().filter(|v| v.is_finite()).collect();
    let med = median(&mut finite)?;
    let offset_encoded = (500.0..=1500.0).contains(&med);
    let values: Vec<f64> = raw
        .iter()
        .map(|&v| {
            if !v.is_finite() {
                return f64::NAN;
            }
            let g = if offset_encoded {
                (v - 1000.0) / 100.0
            } else {
                v
            };
            let g = if negate { -g } else { g };
            if g == 0.0 { 0.0 } else { g }
        })
        .collect();
    (!all_zero(&values)).then_some(values)
}

fn unpack_rpm(
    times: &[f64],
    sample_rate: f64,
    created: Option<f64>,
    base_rpm: Option<&[f64]>,
    sub_50hz: Option<[&[f64]; 5]>,
    sub_20hz: Option<&[f64]>,
) -> Option<Table> {
    if let Some(subs) = sub_50hz
        && subs.iter().any(|col| !all_zero(col))
    {
        let mut rpm_t = Vec::with_capacity(times.len() * 5);
        let mut rpm_v = Vec::with_capacity(times.len() * 5);
        let mut last_t = f64::NEG_INFINITY;
        let max_dt = 1.5 / sample_rate;
        for (idx, &t0) in times.iter().enumerate() {
            let dt = times
                .get(idx + 1)
                .map_or(1.0 / sample_rate, |&t1| (t1 - t0).min(max_dt));
            if dt <= 0.0 {
                continue;
            }
            let row_rpm = base_rpm.and_then(|c| c.get(idx).copied()).unwrap_or(0.0);
            for (sub, col) in subs.iter().enumerate() {
                let val = col[idx];
                if !val.is_finite() || (val == 0.0 && row_rpm > 0.0) {
                    continue;
                }
                let t = t0 + dt * (sub as f64 / 5.0);
                if t > last_t {
                    last_t = t;
                    rpm_t.push(t);
                    rpm_v.push(val);
                }
            }
        }
        if rpm_t.len() > 1 {
            return Some(Table {
                name: NAME.into(),
                created,
                columns: vec![column("time", "s", rpm_t), column("RPM", "rpm", rpm_v)],
            });
        }
    }

    if let (Some(base), Some(mid)) = (base_rpm, sub_20hz)
        && sub_50hz.is_none()
        && !all_zero(mid)
    {
        let mut rpm_t = Vec::with_capacity(times.len() * 2);
        let mut rpm_v = Vec::with_capacity(times.len() * 2);
        let mut last_t = f64::NEG_INFINITY;
        let max_dt = 1.5 / sample_rate;
        for (idx, &t0) in times.iter().enumerate() {
            let dt = times
                .get(idx + 1)
                .map_or(1.0 / sample_rate, |&t1| (t1 - t0).min(max_dt));
            if dt <= 0.0 {
                continue;
            }
            let v0 = base[idx];
            if v0.is_finite() && t0 > last_t {
                last_t = t0;
                rpm_t.push(t0);
                rpm_v.push(v0);
            }
            let v1 = mid[idx];
            let t1 = t0 + dt * 0.5;
            if v1.is_finite() && !(v1 == 0.0 && v0 > 0.0) && t1 > last_t {
                last_t = t1;
                rpm_t.push(t1);
                rpm_v.push(v1);
            }
        }
        if rpm_t.len() > 1 {
            return Some(Table {
                name: NAME.into(),
                created,
                columns: vec![column("time", "s", rpm_t), column("RPM", "rpm", rpm_v)],
            });
        }
    }

    None
}

fn parse_ada_excel(lines: &[&str]) -> Option<Found> {
    let mut header_idx = None;
    let mut sep = ';';
    let mut headers = Vec::new();
    for (idx, line) in lines.iter().enumerate().take(5) {
        let candidate_sep = detect_delimiter(line);
        let cols = split_line(line, candidate_sep);
        let lower: Vec<String> = cols.iter().map(|c| c.to_lowercase()).collect();
        let has_time = lower
            .iter()
            .any(|h| matches!(h.as_str(), "absolute time" | "time lap" | "time strip"));
        let has_signal = lower
            .iter()
            .any(|h| matches!(h.as_str(), "speed gps" | "gf. x" | "lat." | "orientation"));
        if has_time && has_signal {
            header_idx = Some(idx);
            sep = candidate_sep;
            headers = cols;
            break;
        }
    }
    let header_idx = header_idx?;
    let data_lines = &lines[header_idx + 1..];
    if data_lines.is_empty() {
        return None;
    }
    let decimal_comma = detect_decimal_comma(data_lines, sep);
    let lower: Vec<String> = headers.iter().map(|h| h.to_lowercase()).collect();
    let find = |name: &str| lower.iter().position(|h| h == name);

    let time_col = find("absolute time").or_else(|| find("time"))?;
    let lap_col = find("lap");
    let lap_time_col = find("time lap");

    let mut raw_time = Vec::new();
    let mut raw_cols = vec![Vec::new(); headers.len()];
    let mut lap_markers: Vec<(f64, f64)> = Vec::new();
    for line in data_lines {
        let cells = split_line(line, sep);
        if cells.iter().all(String::is_empty) {
            continue;
        }
        let Some(t_cell) = cells.get(time_col) else {
            continue;
        };
        let Some(t_val) = parse_number(t_cell, decimal_comma) else {
            continue;
        };
        if let (Some(lc), Some(tc)) = (lap_col, lap_time_col)
            && let (Some(l_cell), Some(lt_cell)) = (cells.get(lc), cells.get(tc))
            && let (Some(lap_num), Some(lap_dur)) = (
                parse_number(l_cell, decimal_comma),
                parse_duration(lt_cell, decimal_comma),
            )
            && lap_num >= 1.0
        {
            lap_markers.push((t_val, lap_dur));
        }
        raw_time.push(t_val);
        for (col, dst) in raw_cols.iter_mut().enumerate() {
            let val = cells
                .get(col)
                .and_then(|c| parse_number(c, decimal_comma))
                .unwrap_or(f64::NAN);
            dst.push(val);
        }
    }
    if raw_time.len() <= 1 {
        return None;
    }

    let time_scale = detect_time_scale(&raw_time);
    let base_time = raw_time[0];
    let times: Vec<f64> = raw_time
        .iter()
        .map(|&t| (t - base_time) * time_scale)
        .collect();
    let laps: Vec<(f64, f64)> = lap_markers
        .into_iter()
        .map(|(t, dur)| {
            let start = (t - base_time) * time_scale;
            (start, start + dur)
        })
        .collect();

    // The rest is as in the files of laps, except that all of it is to scale.
    let place = |name: &str| {
        matches!(
            name,
            "lap" | "time lap" | "strip" | "time strip" | "absolute time" | "time" | "distance"
        ) || name.starts_with("utc time")
    };
    let kept: Vec<usize> = (0..headers.len())
        .filter(|&it| !place(&lower[it]))
        .collect();
    let headers: Vec<String> = kept.iter().map(|&it| headers[it].clone()).collect();
    let columns: Vec<Vec<f64>> = kept.iter().map(|&it| raw_cols[it].clone()).collect();
    let to_scale = vec![true; headers.len()];
    let tables = build_raw_tables(&headers, &columns, &to_scale, &times, None, DEFAULT_RATE);
    (!tables.is_empty()).then(|| Found {
        tables,
        laps,
        ..Found::default()
    })
}

fn detect_time_scale(values: &[f64]) -> f64 {
    let max_val = max_finite(values);
    if max_val > 100_000.0 {
        return 0.001;
    }
    let mut deltas: Vec<f64> = values
        .windows(2)
        .map(|w| w[1] - w[0])
        .filter(|&d| d > 0.0)
        .collect();
    let Some(med) = median(&mut deltas) else {
        return 1.0;
    };
    if med >= 5.0 { 0.001 } else { 1.0 }
}

fn scale_div(values: &[f64], divisor: f64) -> Vec<f64> {
    if divisor == 1.0 {
        values.to_vec()
    } else {
        values.iter().map(|&v| v / divisor).collect()
    }
}

fn all_zero(values: &[f64]) -> bool {
    values.iter().all(|v| !v.is_finite() || *v == 0.0)
}

fn max_finite(values: &[f64]) -> f64 {
    values
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .fold(0.0, f64::max)
}

fn distinct_count(values: &[f64]) -> usize {
    let mut seen = HashSet::new();
    for &v in values {
        if v.is_finite() {
            seen.insert(v.to_bits());
        }
    }
    seen.len()
}

fn median(values: &mut [f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(f64::total_cmp);
    Some(values[values.len() / 2])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::Catalog;
    use crate::foreign::{self, Choice};
    use crate::session::Session;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let path = std::env::temp_dir().join(format!("studio-alfano-{tag}-{nanos}"));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn lap_csv(
        rows: u32,
        seed: f64,
        speed_scale: f64,
        with_gps: bool,
        glitch_zero: bool,
    ) -> String {
        let mut text = String::from(
            "Partiel,RPM,Speed GPS,T1,T2,Gf. X,Gf. Y,Orientation,Gear,Speed rear,\
             RPM 1 20Hz,RPM 2 50Hz,RPM 3 50Hz,RPM 4 50Hz,RPM 5 50Hz,Lat.,Lon.,Altitude\n",
        );
        for i in 0..rows {
            let angle = f64::from(i) * 2.0 * std::f64::consts::PI / f64::from(rows - 1);
            let (lat, lon) = if with_gps {
                let lat_deg = 45.0 + 0.002 * angle.sin();
                let lon_deg = 5.0 + 0.002 * angle.cos();
                if i == 0 && seed == 2.0 {
                    // Exercise scientific notation produced by orthogonal projection.
                    (
                        format!("{:E}", lat_deg * 1e6),
                        format!("{:E}", lon_deg * 1e6),
                    )
                } else {
                    (
                        format!("{:.0}", lat_deg * 1e6),
                        format!("{:.0}", lon_deg * 1e6),
                    )
                }
            } else {
                ("0".to_owned(), "0".to_owned())
            };
            let rpm = 8000 + (i * 10) % 4000;
            let r5 = if glitch_zero && i == 2 { 0 } else { rpm + 40 };
            let speed_kmh = 80.0 + 10.0 * angle.cos();
            let raw_speed = (speed_kmh * speed_scale).round();
            let gfx = 1000 + (50.0 * angle.sin()).round() as i32;
            let gfy = 1000 + (40.0 * angle.cos()).round() as i32;
            let orient = ((180.0 + seed * 10.0 + f64::from(i)) % 360.0) * 100.0;
            text += &format!(
                "1,{rpm},{raw_speed:.0},420,0,{gfx},{gfy},{orient:.0},0,0,\
                 {},{},{},{},{r5},{lat},{lon},510\n",
                rpm + 10,
                rpm + 20,
                rpm + 30,
                rpm + 35
            );
        }
        text
    }

    #[test]
    fn reads_full_alfano6_folder_with_numeric_lap_order() {
        let dir = TempDir::new("full");
        let mut sn = String::from(
            "14-10-2026,10:53,10,1234,*P* TEST  TRACK,DRIVER,00,',10,'',00,ALFANO 6,END,1,0, ,\
             no delete partiel,,10,NOT USED,FREE,14-10-2026,10:53,*P* TEST  TRACK,DRIVER,NOT USED,NOT USED\n\
             lap,time lap,time partiel 1\n",
        );
        for lap in 1..=10 {
            sn += &format!("{lap},{},0\n", 10_000 + lap * 100);
            let content = lap_csv(101, f64::from(lap), 10.0, true, lap == 1);
            fs::write(dir.0.join(format!("LAP_{lap}_TEST.csv")), content).unwrap();
        }
        // Extra untimed in-lap (LAP_11) plus auxiliary files that must be ignored.
        fs::write(
            dir.0.join("LAP_11_TEST.csv"),
            lap_csv(11, 11.0, 10.0, true, false),
        )
        .unwrap();
        fs::write(dir.0.join("SN1234_TEST.csv"), sn).unwrap();
        fs::write(dir.0.join("temps_moteur.csv"), "date ,14-10-2026,10:53\n").unwrap();
        fs::write(dir.0.join("info software.txt"), "ADA\n5.4.8\n").unwrap();

        assert!(is_folder(&dir.0));
        let found = read_folder(&dir.0).unwrap();
        assert_eq!(found.track.as_deref(), Some("TEST TRACK"));
        assert_eq!(
            clean_track("*P* TEST TRACK 30/09/26").as_deref(),
            Some("TEST TRACK")
        );
        assert_eq!(found.name.as_deref(), Some("DRIVER · FREE"));
        assert_eq!(found.laps.len(), 10);
        // Numeric lap order: lap 10 duration is 11.0 s, not placed after lap 1.
        assert!((found.laps[0].1 - found.laps[0].0 - 10.1).abs() < 1e-6);
        assert!((found.laps[9].1 - found.laps[9].0 - 11.0).abs() < 1e-6);
        assert!(found.tables[0].created.is_some());
        assert_eq!(found.tables.len(), 2);

        let main = &found.tables[0];
        let time = &main.column("time").unwrap().values;
        assert!(time.windows(2).all(|w| w[1] > w[0]));
        // All-zero channels (T2, Gear, Speed rear) and constant Partiel are dropped.
        assert!(main.column("T2").is_none());
        assert!(main.column("Gear").is_none());
        assert!(main.column("Speed rear").is_none());
        assert!(main.column("Partiel").is_none());
        // Scientific-notation Lat./Lon. scaled by 1e6.
        let lat = &main.column("Lat.").unwrap().values;
        assert!(lat.iter().all(|v| (44.0..46.0).contains(v)));
        // Gf. Y is negated relative to raw offset encoding.
        let gfy = &main.column("Gf. Y").unwrap().values;
        assert!((gfy[0] + 0.40).abs() < 1e-6);
        // Orientation wrapped in [0, 360).
        let orient = &main.column("Orientation").unwrap().values;
        assert!(orient.iter().all(|v| (0.0..360.0).contains(v)));
        // Altitude scaled / 10.
        assert!((main.column("Altitude").unwrap().values[0] - 51.0).abs() < 1e-6);

        // 50 Hz RPM table omits the single glitchy 0 sub-sample in lap 1 row 2.
        let rpm_table = &found.tables[1];
        let rpm_t = &rpm_table.column("time").unwrap().values;
        let rpm_v = &rpm_table.column("RPM").unwrap().values;
        assert!(rpm_t.windows(2).all(|w| w[1] > w[0]));
        assert!(rpm_v.iter().all(|&v| v > 0.0));
        assert_eq!(rpm_v.len(), (10 * 100 + 11) * 5 - 1);
    }

    #[test]
    fn detects_unscaled_speed_for_alfano7() {
        let dir = TempDir::new("a7speed");
        // Radius ~222 m -> ~1395 m circumference; over 50 s -> ~100 km/h.
        let rows = 501;
        let mut content = String::from(
            "Partiel,RPM,Speed GPS,T1,T2,Gf. X,Gf. Y,Orientation,Speed rear,Lat.,Lon.,Altitude\n",
        );
        for i in 0..rows {
            let angle = f64::from(i) * 2.0 * std::f64::consts::PI / f64::from(rows - 1);
            let lat = ((45.0 + 0.002 * angle.sin()) * 1e6).round();
            let lon = ((5.0 + 0.002 * angle.cos()) * 1e6).round();
            content += &format!("1,9000,100,400,0,1000,1000,9000,0,{lat:.0},{lon:.0},500\n");
        }
        let sn = "14-10-2026,10:53,01,9999,CIRCUIT,USER,00,',50,'',00,ALFANO 7,END,1,0, ,\
                  no delete partiel,,10,NOT USED,FREE\n\
                  lap,time lap\n1,50000\n";
        fs::write(dir.0.join("SN9999.csv"), sn).unwrap();
        fs::write(dir.0.join("LAP_1_A7.csv"), content).unwrap();

        let found = read_folder(&dir.0).unwrap();
        let speed = &found.tables[0].column("Speed GPS").unwrap().values;
        assert!((speed[10] - 100.0).abs() < 1e-6);
    }

    #[test]
    fn indoor_folder_without_gps_keeps_samples() {
        let dir = TempDir::new("nogps");
        let sn = "14-10-2026,10:53,01,1000,INDOOR,RIDER,00,',10,'',00,ALFANO 6,END,1,0, ,\
                  no delete partiel,,10,NOT USED,FREE\n\
                  lap,time lap\n1,10000\n";
        fs::write(dir.0.join("SN1000.csv"), sn).unwrap();
        fs::write(
            dir.0.join("LAP_1_INDOOR.csv"),
            lap_csv(101, 1.0, 10.0, false, false),
        )
        .unwrap();

        let (catalog, _) = Catalog::load([]);
        let session = Session::open(&dir.0, &catalog, &Choice::default()).unwrap();
        assert!(session.channel("latitude").is_none());
        assert!(session.channel("longitude").is_none());
        assert!(session.channel("rpm").is_some());
        assert!(session.channel("temp_1").is_some());
        assert_eq!(session.laps.len(), 1);
    }

    #[test]
    fn reads_standalone_raw_lap_csv() {
        let dir = TempDir::new("standalone");
        let path = dir.0.join("LAP_1_SOLO.csv");
        fs::write(&path, lap_csv(25, 1.0, 10.0, true, false)).unwrap();

        let (catalog, _) = Catalog::load([]);
        let found = foreign::read(&path, &catalog, &Choice::default()).unwrap();
        assert_eq!(found.tables[0].name, "alfano");
        let t = &found.tables[0].column("time").unwrap().values;
        assert!((t[1] - 0.1).abs() < 1e-9);
    }

    #[test]
    fn reads_ada_classic_excel_us_and_eu_locales() {
        let us = "\
Lap;Time Lap;Strip;Time Strip;Absolute Time;Time;Distance;RPM;Speed GPS;T1;T2;Gf. X;Gf. Y;Orientation;Speed rear;Lat.;Lon.;Altitude;UTC time : 144141.00
1;87.43;1;20.81;0;0;0;4,120;52.6;0;0;0.02;-0.19;17,082;0;52.3017693;-106.6489868;515;
;;;;0.01;0.01;0.15;4,173;52.7;0;0;0.02;-0.18;17,090.4;0;52.3017693;-106.6489868;515;
2;60.69;1;20.43;0.02;0;0;4,586;56.7;0;0;0.02;-0.2;17,069;0;52.3017693;-106.6489944;514;
;;;;0.03;0.01;0.2;4,600;56.8;0;0;0.02;-0.2;17,070;0;52.3017693;-106.6489944;514;
;;;;;;;;;;;;;;;;;;
";
        let found = read_csv(us).unwrap();
        assert_eq!(found.laps.len(), 2);
        assert!((found.laps[0].0 - 0.0).abs() < 1e-9);
        assert!((found.laps[0].1 - 87.43).abs() < 1e-9);
        assert!((found.laps[1].0 - 0.02).abs() < 1e-9);
        let t = &found.tables[0];
        let time = &t.column("time").unwrap().values;
        assert_eq!(time.len(), 4);
        assert!(time.windows(2).all(|w| w[1] > w[0]));
        assert!((t.column("RPM").unwrap().values[0] - 4120.0).abs() < 1e-6);
        assert!((t.column("Speed GPS").unwrap().values[0] - 52.6).abs() < 1e-6);
        assert!((t.column("Orientation").unwrap().values[0] - 170.82).abs() < 1e-6);
        assert!((t.column("Gf. Y").unwrap().values[0] - 0.19).abs() < 1e-6);
        assert!(t.column("T1").is_none());
        assert!(t.column("Speed rear").is_none());

        let eu = "\
Lap;Time Lap;Strip;Time Strip;Absolute Time;Time;Distance;RPM;Speed GPS;T1;T2;Gf. X;Gf. Y;Orientation;Speed rear;Lat.;Lon.;Altitude;UTC time : 144141.00
1;87,43;1;20,81;0;0;0;4.120;52,6;0;0;0,02;-0,19;17.082;0;52,3017693;-106,6489868;515;
;;;;0,01;0,01;0,15;4.173;52,7;0;0;0,02;-0,18;17.090,4;0;52,3017693;-106,6489868;515;
";
        let found_eu = read_csv(eu).unwrap();
        let t_eu = &found_eu.tables[0];
        assert!((t_eu.column("RPM").unwrap().values[0] - 4120.0).abs() < 1e-6);
        assert!((t_eu.column("Speed GPS").unwrap().values[0] - 52.6).abs() < 1e-6);
        assert!((t_eu.column("Orientation").unwrap().values[1] - 170.904).abs() < 1e-6);
    }

    #[test]
    fn ignores_non_alfano_files_and_folders() {
        let dir = TempDir::new("nonalfano");
        fs::write(
            dir.0.join("session.csv"),
            "time,latitude,longitude\n0.0,45.0,5.0\n0.1,45.001,5.001\n",
        )
        .unwrap();
        assert!(!is_folder(&dir.0));

        let racestudio = "\"Format\",\"AiM CSV File\"\n\"Time\",\"GPS Speed\"\n\"s\",\"km/h\"\n\"0\",\"100\"\n\"0.1\",\"101\"\n";
        assert!(read_csv(racestudio).is_none());
    }
}
