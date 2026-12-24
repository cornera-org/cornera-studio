//! Replays as the game writes them, for tests here and in the service.

use std::f64::consts::TAU;

/// In milliseconds.
const INTERVAL: f64 = 30.0;

pub struct Car {
    pub driver: &'static str,
    /// In m/s.
    pub speed: f64,
}

fn half(value: f64) -> u16 {
    if value == 0.0 {
        return 0;
    }
    let exponent = value.abs().log2().floor();
    let part = ((value.abs() / exponent.exp2() - 1.0) * 1024.0) as u16;
    u16::from(value < 0.0) << 15 | ((exponent as i32 + 15) as u16) << 10 | part
}

/// A closed line of a few corners, in metres to the east and north.
pub fn circuit() -> Vec<[f64; 2]> {
    let around = (0..600).map(|it| TAU * f64::from(it) / 600.0);
    around
        .map(|it| {
            let far = 330.0 + 55.0 * ((2.0 * it).sin() + (3.0 * it + 1.0).cos());
            [1.4 * far * it.cos(), far * it.sin()]
        })
        .collect()
}

/// Every car goes around the line, and passes its first point at each lap. The
/// first lap begins somewhat before it. After the last one it is back in the
/// pits at once, if it `jumps`, and stands there.
pub fn replay(track: &str, line: &[[f64; 2]], cars: &[Car], laps: usize, jumps: bool) -> Vec<u8> {
    let mut along = vec![0.0];
    for (index, from) in line.iter().enumerate() {
        let to = line[(index + 1) % line.len()];
        along.push(along[index] + (to[0] - from[0]).hypot(to[1] - from[1]));
    }
    let length = along[line.len()];
    let at = |place: f64| {
        let place = place.rem_euclid(length);
        let index = along.partition_point(|it| *it <= place) - 1;
        let (from, to) = (line[index], line[(index + 1) % line.len()]);
        let size = along[index + 1] - along[index];
        let (dx, dy) = ((to[0] - from[0]) / size, (to[1] - from[1]) / size);
        let part = place - along[index];
        ([from[0] + part * dx, from[1] + part * dy], [dx, dy])
    };

    let mut file = 16u32.to_le_bytes().to_vec();
    let text = |file: &mut Vec<u8>, text: &str| {
        file.extend((text.len() as u32).to_le_bytes());
        file.extend(text.as_bytes());
    };
    let whole = |file: &mut Vec<u8>, value: usize| file.extend((value as u32).to_le_bytes());
    let slowest = cars.iter().map(|it| it.speed).fold(f64::MAX, f64::min);
    let frames = ((laps as f64 * length + 150.0) / slowest * 1000.0 / INTERVAL) as usize;
    let (objects, wings) = (3, 2);
    file.extend(INTERVAL.to_le_bytes());
    for it in ["3_clear", track, ""] {
        text(&mut file, it);
    }
    for it in [cars.len(), frames, frames, objects] {
        whole(&mut file, it);
    }
    file.extend(vec![7; frames * (4 + 12 * objects)]);
    for car in cars {
        for it in ["test_car", car.driver, "", "", "skin"] {
            text(&mut file, it);
        }
        whole(&mut file, frames);
        whole(&mut file, wings);
        for frame in 0..frames {
            let now = frame as f64 * INTERVAL / 1000.0;
            let place = now * car.speed - 100.0;
            let lap = (place / length).floor() + 1.0;
            let (mut point, mut direction) = at(place);
            if jumps && frame + 200 > frames {
                (point, direction) = ([3000.0, 0.0], [0.0, 0.0]);
            }
            let since = if lap < 1.0 {
                now
            } else {
                (place - (lap - 1.0) * length) / car.speed
            };
            let last = match lap as usize {
                0 => 0.0,
                1 => 100.0 / car.speed,
                _ => length / car.speed,
            };
            let mut record = vec![0u8; 276 + 4 * wings];
            let mut put = |at: usize, bytes: &[u8]| {
                record[at..at + bytes.len()].copy_from_slice(bytes);
            };
            for (at, value) in [(20, point[0]), (24, 12.0), (28, -point[1])] {
                put(at, &(value as f32).to_le_bytes());
            }
            let [dx, dy] = direction.map(|it| it * car.speed);
            for (at, value) in [(184, dx), (188, -dy), (190, 6000.0), (232, -30.0)] {
                put(at, &half(value).to_le_bytes());
            }
            for (at, value) in [(240, since), (244, last)] {
                put(at, &((value * 1000.0).round() as u32).to_le_bytes());
            }
            put(254, &[4]);
            put(264, &[255, 51, lap as u8]);
            file.extend(record);
        }
        whole(&mut file, 1);
        file.extend([9; 8]);
    }
    file.extend(b"something of a mod");
    file
}
