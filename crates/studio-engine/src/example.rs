//! A simulated session on a real circuit: something to look at without a
//! logger, and to measure and test with.

use crate::avro::{Column, Table};
use crate::geo::{Frame, Point, between, distance};
use crate::units::GRAVITY;
use std::f64::consts::TAU;

/// Where the line of the circuit is measured from.
const CENTRE: (f64, f64) = (46.861, 3.162);
/// Magny-Cours in metres east and north of it, from the finish line on. From one
/// way of OpenStreetMap (© OpenStreetMap contributors, ODbL).
#[rustfmt::skip]
const LINE: [Point; 134] = [
    [101., 319.], [278., 462.], [287., 472.], [296., 487.], [301., 503.], [303., 524.],
    [304., 619.], [304., 628.], [301., 641.], [288., 667.], [283., 682.], [279., 700.],
    [278., 722.], [278., 731.], [281., 747.], [286., 760.], [294., 774.], [299., 782.],
    [309., 792.], [325., 804.], [343., 813.], [364., 820.], [383., 822.], [405., 820.],
    [419., 816.], [434., 809.], [446., 799.], [456., 789.], [470., 770.], [478., 753.],
    [511., 683.], [519., 659.], [529., 624.], [534., 596.], [537., 571.], [549., 360.],
    [550., 316.], [548., 275.], [545., 254.], [540., 223.], [449., -115.], [446., -120.],
    [440., -124.], [434., -125.], [426., -120.], [423., -115.], [409., -19.], [410., -4.],
    [424., 99.], [430., 132.], [430., 140.], [424., 400.], [426., 409.], [430., 416.],
    [447., 432.], [453., 438.], [461., 450.], [466., 461.], [469., 474.], [471., 486.],
    [471., 516.], [469., 542.], [466., 563.], [460., 596.], [452., 626.], [445., 644.],
    [437., 658.], [432., 665.], [420., 676.], [411., 681.], [399., 684.], [388., 683.],
    [377., 679.], [368., 671.], [362., 661.], [359., 650.], [360., 643.], [362., 635.],
    [382., 603.], [388., 591.], [394., 570.], [396., 547.], [396., 538.], [394., 521.],
    [367., 431.], [362., 407.], [361., 397.], [361., 387.], [361., 306.], [365., 92.],
    [364., 75.], [360., 65.], [357., 59.], [328., 30.], [320., 20.], [317., 12.], [314., -5.],
    [314., -42.], [319., -80.], [322., -97.], [331., -130.], [350., -190.], [350., -196.],
    [348., -201.], [343., -204.], [330., -207.], [321., -207.], [311., -205.], [301., -202.],
    [289., -197.], [264., -180.], [244., -162.], [235., -152.], [115., -13.], [85., 17.],
    [75., 25.], [49., 43.], [35., 51.], [15., 61.], [-137., 110.], [-142., 112.], [-146., 117.],
    [-146., 124.], [-144., 131.], [-132., 154.], [-116., 175.], [-101., 192.], [-92., 201.],
    [-87., 204.], [-81., 204.], [-76., 201.], [-67., 192.], [-62., 191.], [-58., 193.],
];
/// Metres from one step to the next.
const STEP: f64 = 2.0;
/// Over how many steps on each side corners are rounded.
const ROUND: usize = 6;
/// How far before the finish line it begins.
const PITS: f64 = 60.0;
const STANDING: f64 = 8.0;
const TOP_SPEEDS: [f64; 6] = [112.0, 146.0, 180.0, 212.0, 246.0, 302.0];
/// Used grip in g, and where in the lap it varies.
const RIDERS: [(f64, f64); 9] = [
    (0.85, 0.0),
    (1.20, 1.0),
    (1.27, 2.2),
    (1.25, 1.3),
    (1.29, 4.0),
    (1.33, 0.4),
    (1.31, 3.1),
    (1.28, 5.2),
    (0.8, 0.0),
];

/// The same numbers every time.
struct Noise(u32);

impl Noise {
    /// From -1 to 1.
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        f64::from(self.0) / f64::from(u32::MAX) * 2.0 - 1.0
    }
}

fn smooth(values: &[f64], reach: usize) -> Vec<f64> {
    (0..values.len())
        .map(|index| {
            let part = &values[index.saturating_sub(reach)..(index + reach + 1).min(values.len())];
            part.iter().sum::<f64>() / part.len() as f64
        })
        .collect()
}

/// The line with a point for each step, as round as people drive it.
fn circuit() -> Vec<Point> {
    let mut even: Vec<Point> = Vec::new();
    let mut left = 0.0;
    for (index, &corner) in LINE.iter().enumerate() {
        let (mut from, to) = (corner, LINE[(index + 1) % LINE.len()]);
        while distance(from, to) >= left {
            if left > 0.0 {
                from = between(from, to, left / distance(from, to));
            }
            even.push(from);
            left = STEP;
        }
        left -= distance(from, to);
    }
    let count = even.len();
    let around = |index: usize| (0..=2 * ROUND).map(move |it| (index + count + it - ROUND) % count);
    let mean = |index: usize, axis: usize| {
        around(index).map(|it| even[it][axis]).sum::<f64>() / (2 * ROUND + 1) as f64
    };
    (0..count).map(|it| [mean(it, 0), mean(it, 1)]).collect()
}

/// Everything about the ride, at each step of the way.
struct Ride {
    time: Vec<f64>,
    channels: Vec<(&'static str, &'static str, Vec<f64>)>,
}

fn ride() -> Ride {
    let line = circuit();
    let around = line.len();
    let start = around - (PITS / STEP) as usize;
    let count = around - start + (RIDERS.len() - 1) * around + around / 2;
    let at = |index: usize| line[(start + index) % around];
    let lap = |index: usize| ((start + index) / around).min(RIDERS.len() - 1);
    let place = |index: usize| ((start + index) % around) as f64 / around as f64;

    let bend: Vec<f64> = (0..count)
        .map(|index| {
            let [a, b, c] = [index + around - 4, index, index + 4].map(at);
            let turn = (c[1] - b[1]).atan2(c[0] - b[0]) - (b[1] - a[1]).atan2(b[0] - a[0]);
            // Clockwise is to the right, which is positive.
            -((turn + TAU / 2.0).rem_euclid(TAU) - TAU / 2.0) / (4.0 * STEP)
        })
        .collect();
    let bend = smooth(&bend, 8);
    let grip = |index: usize| {
        let (grip, phase) = RIDERS[lap(index)];
        grip * GRAVITY * (1.0 + 0.05 * (place(index) * 5.0 * TAU + phase).sin())
    };
    let drag = |speed: f64| 0.0007 * speed * speed;
    let pull = |speed: f64| f64::min(0.78 * GRAVITY, 0.78 * GRAVITY * 46.0 / speed.max(1.0));

    let mut speed: Vec<f64> = (0..count)
        .map(|index| (grip(index) / bend[index].abs().max(1e-4)).sqrt().min(83.0))
        .collect();
    (speed[0], speed[count - 1]) = (0.0, 0.0);
    let left = |index: usize, speed: f64| {
        let used = (speed * speed * bend[index].abs() / grip(index)).min(1.0);
        (1.0 - used * used).sqrt()
    };
    for index in 1..count {
        let before = speed[index - 1];
        let gain = pull(before) * left(index - 1, before) - drag(before);
        let limit = (before * before + 2.0 * gain * STEP).max(4.0).sqrt();
        speed[index] = speed[index].min(limit);
    }
    for index in (0..count - 1).rev() {
        let after = speed[index + 1];
        let loss = 1.05 * GRAVITY * left(index + 1, after) + drag(after);
        speed[index] = speed[index].min((after * after + 2.0 * loss * STEP).sqrt());
    }
    let mut speed = smooth(&speed, 5);
    (speed[0], speed[count - 1]) = (0.0, 0.0);

    let mut time = vec![STANDING];
    for index in 1..count {
        time.push(time[index - 1] + 2.0 * STEP / (speed[index] + speed[index - 1]));
    }
    let mut along: Vec<f64> = (0..count)
        .map(|index| {
            let (from, to) = (index.saturating_sub(3), (index + 3).min(count - 1));
            (speed[to] - speed[from]) / (time[to] - time[from])
        })
        .collect();
    (along[0], along[count - 1]) = (0.0, 0.0);

    let frame = Frame::new(CENTRE.0, CENTRE.1);
    let mut noise = Noise(27);
    let mut shake = |size: f64, reach: usize| {
        let raw: Vec<f64> = (0..count).map(|_| noise.next() * size).collect();
        smooth(&raw, reach)
    };
    let (east, north) = (shake(6.0, 60), shake(6.0, 60));
    let bumps = shake(14.0, 1);
    let places: Vec<[f64; 2]> = (0..count)
        .map(|index| frame.place([at(index)[0] + east[index], at(index)[1] + north[index]]))
        .collect();
    let heading = |index: usize| {
        let (from, to) = (at(index + around - 8), at(index + 8));
        let heading = (to[0] - from[0]).atan2(to[1] - from[1]).to_degrees();
        heading.rem_euclid(360.0)
    };

    let each = |value: &dyn Fn(usize) -> f64| (0..count).map(value).collect::<Vec<f64>>();
    let kmh = each(&|it| speed[it] * 3.6);
    let mut gear = 0;
    let gears: Vec<f64> = kmh
        .iter()
        .map(|kmh| {
            while gear < 5 && *kmh > TOP_SPEEDS[gear] * 0.93 {
                gear += 1;
            }
            while gear > 0 && *kmh < TOP_SPEEDS[gear] * 0.6 {
                gear -= 1;
            }
            gear as f64 + 1.0
        })
        .collect();
    let lean = each(&|it| (speed[it] * speed[it] * bend[it] / GRAVITY).atan());
    let throttle = each(&|it| {
        let wanted = (along[it] + drag(speed[it])) / pull(speed[it]);
        if along[it] > -0.4 {
            (wanted * 100.0).clamp(0.0, 100.0)
        } else {
            0.0
        }
    });
    let brake = each(&|it| {
        if along[it] < -0.4 {
            (-(along[it] + drag(speed[it])) / GRAVITY * 11.5).max(0.0)
        } else {
            0.0
        }
    });
    let fork = each(&|it| {
        let load = -along[it] / GRAVITY;
        let squat = load.max(0.0) * 80.0 + load.min(0.0) * 24.0;
        (40.0 + squat + 8.0 * lean[it].tan().abs() + bumps[it]).clamp(4.0, 128.0)
    });
    Ride {
        channels: vec![
            ("latitude", "°", each(&|it| places[it][0])),
            ("longitude", "°", each(&|it| places[it][1])),
            ("heading", "°", each(&heading)),
            (
                "altitude",
                "m",
                each(&|it| 230.0 + 9.0 * (place(it) * TAU).sin()),
            ),
            ("accel_x", "g", each(&|it| along[it] / GRAVITY)),
            ("accel_y", "g", each(&|_| 0.0)),
            ("accel_z", "g", each(&|it| 1.0 / lean[it].cos())),
            ("turn_x", "°/s", each(&|_| 0.0)),
            ("turn_y", "°/s", each(&|_| 0.0)),
            ("turn_z", "°/s", {
                each(&|it| -(speed[it] * bend[it] * lean[it].cos()).to_degrees())
            }),
            ("rpm", "rpm", {
                let rpm = |it: usize| kmh[it] / TOP_SPEEDS[gears[it] as usize - 1] * 14_500.0;
                each(&|it| rpm(it).max(1400.0).round())
            }),
            ("gear", "", gears.clone()),
            ("throttle", "%", smooth(&throttle, 2)),
            ("brake", "bar", smooth(&brake, 2)),
            (
                "water_temp",
                "°C",
                each(&|it| 78.0 + 8.0 * (1.0 - (-time[it] / 200.0).exp())),
            ),
            ("fork_travel", "mm", fork),
            ("speed", "km/h", kmh),
        ],
        time,
    }
}

/// The streams of the session, as a logger would record them.
pub fn session(created: f64) -> Vec<Table> {
    #[rustfmt::skip]
    const STREAMS: [(&str, f64, &[&str]); 3] = [
        ("gps", 20.0, &["latitude", "longitude", "speed", "heading", "altitude"]),
        ("motion", 104.0, &["accel_x", "accel_y", "accel_z", "turn_x", "turn_y", "turn_z"]),
        ("vehicle", 50.0, &["rpm", "gear", "throttle", "brake", "water_temp", "fork_travel"]),
    ];
    let ride = ride();
    let end = ride.time.last().copied().unwrap_or(0.0) + STANDING;
    let table = |(name, rate, fields): (&str, f64, &[&str])| {
        let time: Vec<f64> = (0..(end * rate) as usize)
            .map(|it| (it as f64 / rate * 1000.0).round())
            .collect();
        let seconds: Vec<f64> = time.iter().map(|it| it / 1000.0).collect();
        let mut columns = vec![Column {
            name: "time".into(),
            unit: Some("ms".into()),
            values: time,
        }];
        for (field, unit, values) in ride.channels.iter().filter(|it| fields.contains(&it.0)) {
            let hold = matches!(*field, "gear" | "heading");
            columns.push(Column {
                name: (*field).into(),
                unit: Some((*unit).into()),
                values: seconds
                    .iter()
                    .map(|now| value_at(&ride.time, values, hold, *now))
                    .collect(),
            });
        }
        Table {
            name: name.into(),
            created: Some(created),
            columns,
        }
    };
    STREAMS.map(table).into()
}

/// Before and after the ride it stands still.
fn value_at(time: &[f64], values: &[f64], hold: bool, now: f64) -> f64 {
    let next = time.partition_point(|it| *it <= now);
    if next == 0 || next == time.len() {
        return values[next.min(time.len() - 1)];
    }
    let part = (now - time[next - 1]) / (time[next] - time[next - 1]);
    let (from, to) = (values[next - 1], values[next]);
    if hold {
        from
    } else {
        from + (to - from) * part
    }
}
