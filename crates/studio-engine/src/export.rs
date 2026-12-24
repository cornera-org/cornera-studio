//! Recordings as CSV, for a spreadsheet or another program.

use crate::channel::Channel;
use crate::laps::Lap;
use std::io::{self, Write};

fn digits(unit: &str, id: &str) -> usize {
    match (id, unit) {
        ("latitude" | "longitude", _) => 7,
        (_, "g" | "s" | "V") => 3,
        (_, "rpm" | "") => 0,
        _ => 2,
    }
}

/// A name or a title may have a comma or a quote in it.
fn cell(text: &str) -> String {
    if text.contains([',', '"', '\n']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_owned()
    }
}

/// One line for each moment of an even rate, from one time to another.
pub fn csv(
    out: &mut impl Write,
    channels: &[(String, &Channel)],
    laps: &[Lap],
    (from, to): (f64, f64),
    rate: f64,
) -> io::Result<()> {
    let count = ((to - from) * rate).floor() as usize;
    let time: Vec<f64> = (0..=count).map(|it| from + it as f64 / rate).collect();
    let columns: Vec<(Vec<f64>, usize)> = channels
        .iter()
        .map(|(_, it)| {
            let whole = it.step || it.values.iter().all(|it| it.fract() == 0.0);
            let digits = if whole {
                0
            } else {
                digits(&it.unit, &it.id).max(1)
            };
            (it.sample(&time), digits)
        })
        .collect();
    write!(out, "Time (s),Lap")?;
    for (name, channel) in channels {
        if channel.unit.is_empty() {
            write!(out, ",{}", cell(name))?;
        } else {
            write!(out, ",{}", cell(&format!("{name} ({})", channel.unit)))?;
        }
    }
    write!(out, "\r\n")?;
    let mut lap = 0;
    for (row, now) in time.iter().enumerate() {
        while laps.get(lap).is_some_and(|it| it.end <= *now) {
            lap += 1;
        }
        write!(out, "{now:.3},")?;
        if let Some(lap) = laps.get(lap).filter(|it| it.start <= *now) {
            write!(out, "{}", lap.number)?;
        }
        for (values, digits) in &columns {
            let value = values[row];
            if value.is_nan() {
                write!(out, ",")?;
            } else {
                write!(out, ",{value:.digits$}")?;
            }
        }
        write!(out, "\r\n")?;
    }
    Ok(())
}
