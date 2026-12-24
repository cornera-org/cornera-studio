use super::eval::{Data, Quantity, Signal, each};
use super::{Mistake, Problem};
use crate::channel::{MAX_GAP, sample};
use crate::laps::Lap;
use crate::units::Dimension;
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

/// Every function with its arguments, in the order of the manual.
pub const NAMES: &[(&str, &str)] = &[
    ("abs", "x"),
    ("sign", "x"),
    ("sqrt", "x"),
    ("min", "a, b, ..."),
    ("max", "a, b, ..."),
    ("clamp", "x, low, high"),
    ("sin", "angle"),
    ("cos", "angle"),
    ("tan", "angle"),
    ("asin", "x"),
    ("acos", "x"),
    ("atan", "x"),
    ("atan2", "y, x"),
    ("exp", "x"),
    ("ln", "x"),
    ("if", "condition, then, else"),
    ("gate", "x, condition"),
    ("interp", "x, x1, y1, x2, y2, ..."),
    ("lowpass", "x, frequency"),
    ("highpass", "x, frequency"),
    ("smooth", "x, time"),
    ("median", "x, time"),
    ("delay", "x, time"),
    ("derivative", "x"),
    ("integrate", "x"),
    ("unwrap", "angle"),
    ("lap_min", "x"),
    ("lap_max", "x"),
    ("lap_mean", "x"),
];

/// The arguments, each with its place in the formula.
struct Arguments<'a> {
    function: &'a str,
    at: usize,
    values: &'a [(usize, Quantity)],
}

impl<'a> Arguments<'a> {
    fn unit(&self, index: usize) -> Dimension {
        self.values[index].1.dimension
    }

    fn want(&self, index: usize, dimension: Dimension) -> Result<(), Mistake> {
        let (at, value) = &self.values[index];
        if value.dimension == dimension {
            return Ok(());
        }
        Err(Problem::WantsUnit {
            function: self.function.to_owned(),
            wanted: dimension.symbol(),
            found: value.dimension.symbol(),
        }
        .at(*at))
    }

    fn signal(&self, index: usize) -> Result<&'a Signal, Mistake> {
        match &self.values[index] {
            (
                _,
                Quantity {
                    data: Data::Signal(it),
                    ..
                },
            ) => Ok(it),
            (at, _) => Err(Problem::NotAChannel.at(*at)),
        }
    }

    fn number(&self, index: usize, dimension: Dimension) -> Result<f64, Mistake> {
        self.want(index, dimension)?;
        match &self.values[index] {
            (
                _,
                Quantity {
                    data: Data::Number(it),
                    ..
                },
            ) => Ok(*it),
            (at, _) => Err(Problem::NotANumber {
                function: self.function.to_owned(),
            }
            .at(*at)),
        }
    }

    /// Calculates each sample by itself.
    fn each(&self, dimension: Dimension, change: impl Fn(&[f64]) -> f64) -> Quantity {
        let parts: Vec<&Data> = self.values.iter().map(|it| &it.1.data).collect();
        Quantity {
            data: each(&parts, change),
            dimension,
        }
    }

    /// Changes the first argument as a whole.
    fn whole(
        &self,
        dimension: Dimension,
        change: impl FnOnce(&Signal) -> Vec<f64>,
    ) -> Result<Quantity, Mistake> {
        let signal = self.signal(0)?;
        Ok(Quantity {
            data: Data::Signal(Signal {
                time: Arc::clone(&signal.time),
                values: change(signal).into(),
                step: signal.step,
            }),
            dimension,
        })
    }
}

/// How many arguments a function takes, by its description above.
fn accepts(wanted: &str, count: usize) -> bool {
    let listed = wanted.split(", ").filter(|it| *it != "...").count();
    if wanted.ends_with("...") {
        // Pairs for interp.
        count >= listed.min(3) && (listed < 3 || count % 2 == 1)
    } else {
        count == listed
    }
}

pub(super) fn call(
    name: &str,
    at: usize,
    values: &[(usize, Quantity)],
    laps: &[Lap],
) -> Result<Quantity, Mistake> {
    const NONE: Dimension = Dimension::NONE;
    let Some((function, wanted)) = NAMES.iter().find(|it| it.0 == name) else {
        return Err(Problem::UnknownFunction { name: name.into() }.at(at));
    };
    let it = Arguments {
        function,
        at,
        values,
    };
    if !accepts(wanted, values.len()) {
        return Err(Problem::Arguments {
            function: name.into(),
            wanted: (*wanted).into(),
        }
        .at(it.at));
    }
    let own = it.unit(0);
    let plain = |change: fn(f64) -> f64| {
        it.want(0, NONE)?;
        Ok(it.each(NONE, |row| change(row[0])))
    };
    let same =
        |from: usize| (from..values.len()).try_for_each(|index| it.want(index, it.unit(from)));
    match *function {
        "abs" => Ok(it.each(own, |row| row[0].abs())),
        "sign" => Ok(it.each(
            NONE,
            |row| if row[0] == 0.0 { 0.0 } else { row[0].signum() },
        )),
        "sqrt" => {
            let wants = Problem::WantsUnit {
                function: name.into(),
                wanted: String::new(),
                found: own.symbol(),
            };
            let root = own.root().ok_or_else(|| wants.at(values[0].0))?;
            Ok(it.each(root, |row| row[0].sqrt()))
        }
        "min" | "max" | "clamp" => {
            same(0)?;
            Ok(match *function {
                "min" => it.each(own, |row| row.iter().copied().fold(f64::INFINITY, f64::min)),
                "max" => it.each(own, |row| {
                    row.iter().copied().fold(f64::NEG_INFINITY, f64::max)
                }),
                _ => it.each(own, |row| row[0].max(row[1]).min(row[2])),
            })
        }
        "sin" => plain(f64::sin),
        "cos" => plain(f64::cos),
        "tan" => plain(f64::tan),
        "asin" => plain(f64::asin),
        "acos" => plain(f64::acos),
        "atan" => plain(f64::atan),
        "exp" => plain(f64::exp),
        "ln" => plain(f64::ln),
        "atan2" => {
            same(0)?;
            Ok(it.each(NONE, |row| row[0].atan2(row[1])))
        }
        "if" => {
            same(1)?;
            Ok(it.each(
                it.unit(1),
                |row| if row[0] == 0.0 { row[2] } else { row[1] },
            ))
        }
        "gate" => Ok(it.each(own, |row| if row[1] == 0.0 { f64::NAN } else { row[0] })),
        "interp" => {
            let mut table = Vec::new();
            for index in (1..values.len()).step_by(2) {
                table.push((it.number(index, own)?, it.number(index + 1, it.unit(2))?));
            }
            table.sort_by(|a, b| a.0.total_cmp(&b.0));
            let (from, to): (Vec<f64>, Vec<f64>) = table.into_iter().unzip();
            let data = each(&[&values[0].1.data], |row| look_up(&from, &to, row[0]));
            Ok(Quantity {
                data,
                dimension: it.unit(2),
            })
        }
        "lowpass" | "highpass" => {
            let frequency = it.number(1, Dimension::FREQUENCY)?;
            let high = *function == "highpass";
            it.whole(own, |signal| {
                let mut low = low_pass(signal, frequency);
                if high {
                    for (low, value) in low.iter_mut().zip(signal.values.iter()) {
                        *low = value - *low;
                    }
                }
                low
            })
        }
        "smooth" => {
            let span = it.number(1, Dimension::TIME)?;
            it.whole(own, |signal| smooth(signal, span))
        }
        "median" => {
            let span = it.number(1, Dimension::TIME)?;
            let mut sorted = Vec::new();
            it.whole(own, |signal| {
                windows(signal, span, |values| {
                    sorted.clear();
                    sorted.extend(values.iter().filter(|it| !it.is_nan()));
                    let middle = sorted.len() / 2;
                    if sorted.is_empty() {
                        return f64::NAN;
                    }
                    *sorted.select_nth_unstable_by(middle, f64::total_cmp).1
                })
            })
        }
        "delay" => {
            let by = it.number(1, Dimension::TIME)?;
            it.whole(own, |signal| {
                let earlier: Vec<f64> = signal.time.iter().map(|it| it - by).collect();
                sample(&signal.time, &signal.values, signal.step, &earlier)
            })
        }
        "derivative" => it.whole(own.per(Dimension::TIME), derivative),
        "integrate" => it.whole(own.times(Dimension::TIME), integral),
        "unwrap" => {
            it.want(0, NONE)?;
            it.whole(NONE, unwrap)
        }
        "lap_min" => it.whole(own, |it| {
            by_lap(it, laps, |all| all.iter().copied().fold(f64::NAN, f64::min))
        }),
        "lap_max" => it.whole(own, |it| {
            by_lap(it, laps, |all| all.iter().copied().fold(f64::NAN, f64::max))
        }),
        "lap_mean" => it.whole(own, |it| by_lap(it, laps, mean)),
        _ => unreachable!("every name is here"),
    }
}

/// Of the numbers in it.
fn mean(values: &[f64]) -> f64 {
    let (sum, count) = values
        .iter()
        .filter(|it| !it.is_nan())
        .fold((0.0, 0.0), |(sum, count), it| (sum + it, count + 1.0));
    sum / count
}

/// Along straight lines between the points, and flat beyond them.
fn look_up(from: &[f64], to: &[f64], x: f64) -> f64 {
    let next = from.partition_point(|it| *it <= x);
    if x.is_nan() {
        f64::NAN
    } else if next == 0 {
        to[0]
    } else if next == from.len() {
        to[next - 1]
    } else {
        let part = (x - from[next - 1]) / (from[next] - from[next - 1]);
        to[next - 1] + part * (to[next] - to[next - 1])
    }
}

/// Forth and back, so that nothing comes later than it was.
fn low_pass(signal: &Signal, frequency: f64) -> Vec<f64> {
    let delay = 1.0 / (TAU * frequency);
    let mut values = signal.values.to_vec();
    let mut pass = |order: &mut dyn Iterator<Item = usize>| {
        let mut last: Option<(f64, f64)> = None;
        for row in order {
            let (now, value) = (signal.time[row], values[row]);
            if value.is_nan() {
                last = None;
                continue;
            }
            let smooth = match last {
                Some((before, smooth)) if (now - before).abs() <= MAX_GAP => {
                    smooth + (value - smooth) * (1.0 - (-(now - before).abs() / delay).exp())
                }
                _ => value,
            };
            values[row] = smooth;
            last = Some((now, smooth));
        }
    };
    pass(&mut (0..signal.time.len()));
    pass(&mut (0..signal.time.len()).rev());
    values
}

/// The mean of the line around each sample. Not of the samples: their number
/// changes by one from here to there, and the result would shake.
fn smooth(signal: &Signal, span: f64) -> Vec<f64> {
    let (time, values) = (&signal.time, &signal.values);
    let last = time.len() - 1;
    let good = |row: usize| {
        time[row + 1] - time[row] <= MAX_GAP && !(values[row] + values[row + 1]).is_nan()
    };
    // Area under the line and how long there is one, up to each sample.
    let mut sums = vec![(0.0, 0.0); time.len()];
    for row in 0..last {
        let (area, length) = sums[row];
        let elapsed = time[row + 1] - time[row];
        sums[row + 1] = if good(row) {
            let more = (values[row] + values[row + 1]) / 2.0 * elapsed;
            (area + more, length + elapsed)
        } else {
            (area, length)
        };
    }
    let up_to = |row: usize, now: f64| {
        let (area, length) = sums[row];
        if row == last || !good(row) {
            return (area, length);
        }
        let part = (now - time[row]).max(0.0);
        let slope = (values[row + 1] - values[row]) / (time[row + 1] - time[row]);
        (
            area + (values[row] + slope * part / 2.0) * part,
            length + part,
        )
    };
    let (mut from, mut to) = (0, 0);
    (0..time.len())
        .map(|row| {
            let (begin, end) = (time[row] - span / 2.0, time[row] + span / 2.0);
            while from < last && time[from + 1] <= begin {
                from += 1;
            }
            while to < last && time[to + 1] <= end {
                to += 1;
            }
            let (before, after) = (up_to(from, begin), up_to(to, end));
            let length = after.1 - before.1;
            if values[row].is_nan() || length <= 0.0 {
                values[row]
            } else {
                (after.0 - before.0) / length
            }
        })
        .collect()
}

/// Something about the samples around each one.
fn windows(signal: &Signal, span: f64, mut change: impl FnMut(&[f64]) -> f64) -> Vec<f64> {
    let (time, values) = (&signal.time, &signal.values);
    // Those at the ends are always in, however their times are rounded.
    let span = span + 1e-6;
    let (mut from, mut to) = (0, 0);
    time.iter()
        .map(|now| {
            while time[from] < now - span / 2.0 {
                from += 1;
            }
            while to < time.len() && time[to] <= now + span / 2.0 {
                to += 1;
            }
            change(&values[from..to])
        })
        .collect()
}

fn derivative(signal: &Signal) -> Vec<f64> {
    let (time, values) = (&signal.time, &signal.values);
    let last = time.len() - 1;
    (0..=last)
        .map(|row| {
            let (from, to) = (row.saturating_sub(1), (row + 1).min(last));
            let elapsed = time[to] - time[from];
            if elapsed > 0.0 && elapsed <= 2.0 * MAX_GAP {
                (values[to] - values[from]) / elapsed
            } else {
                f64::NAN
            }
        })
        .collect()
}

fn integral(signal: &Signal) -> Vec<f64> {
    let (time, values) = (&signal.time, &signal.values);
    let mut sum = 0.0;
    (0..time.len())
        .map(|row| {
            if row > 0 {
                let elapsed = time[row] - time[row - 1];
                let area = (values[row] + values[row - 1]) / 2.0 * elapsed;
                if elapsed <= MAX_GAP && !area.is_nan() {
                    sum += area;
                }
            }
            sum
        })
        .collect()
}

/// Takes the jumps from 360 to 0 degrees out.
fn unwrap(signal: &Signal) -> Vec<f64> {
    let mut turns = 0.0;
    let mut last = f64::NAN;
    signal
        .values
        .iter()
        .map(|&value| {
            if value - last > PI {
                turns -= 1.0;
            } else if value - last < -PI {
                turns += 1.0;
            }
            if !value.is_nan() {
                last = value;
            }
            value + turns * TAU
        })
        .collect()
}

/// One value for each lap, and nothing outside of them.
fn by_lap(signal: &Signal, laps: &[Lap], change: impl Fn(&[f64]) -> f64) -> Vec<f64> {
    let mut found = vec![f64::NAN; signal.time.len()];
    for lap in laps {
        let from = signal.time.partition_point(|it| *it < lap.start);
        let to = signal.time.partition_point(|it| *it < lap.end);
        let value = change(&signal.values[from..to]);
        found[from..to].fill(value);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_arguments() {
        assert!(accepts("x", 1) && !accepts("x", 2));
        assert!(accepts("a, b, ...", 4) && !accepts("a, b, ...", 1));
        let interp = "x, x1, y1, x2, y2, ...";
        assert!(accepts(interp, 5) && accepts(interp, 3) && !accepts(interp, 4));
    }

    #[test]
    fn a_filter_does_not_delay() {
        let time: Arc<Vec<f64>> = Arc::new((0..1000).map(|it| f64::from(it) / 100.0).collect());
        let wave = |frequency: f64| -> Arc<Vec<f64>> {
            Arc::new(time.iter().map(|it| (it * TAU * frequency).sin()).collect())
        };
        let filtered = |values: Arc<Vec<f64>>| {
            let signal = Signal {
                time: Arc::clone(&time),
                values,
                step: false,
            };
            low_pass(&signal, 2.0)
        };
        let (slow, fast) = (wave(0.1), filtered(wave(30.0)));
        for (value, smooth) in slow
            .iter()
            .zip(filtered(Arc::clone(&slow)))
            .skip(100)
            .take(800)
        {
            assert!((value - smooth).abs() < 0.02);
        }
        assert!(fast[100..900].iter().all(|it| it.abs() < 0.05));
    }
    #[test]
    fn smoothing_does_not_shake() {
        // Late in a session, where times have fewer digits left.
        let time: Vec<f64> = (0..200).map(|it| 800.0 + f64::from(it) / 20.0).collect();
        let mut values: Vec<f64> = (0..200).map(|it| f64::from(it) * 3.0).collect();
        values[150] = f64::NAN;
        let signal = Signal {
            time: Arc::new(time),
            values: Arc::new(values.clone()),
            step: false,
        };
        let smoothed = smooth(&signal, 0.4);
        for row in 4..140 {
            assert!((smoothed[row] - values[row]).abs() < 1e-6, "{row}");
        }
        assert!(smoothed[150].is_nan() && smoothed[149] < values[149]);
    }
}
