//! How far a motorcycle leans, from its speed and a motion sensor.
//!
//! Gravity does not help: a rider who corners feels straight down, and so does
//! the sensor. A motorcycle at speed v that turns with it is in balance when
//! tan(lean) = v*w/g, where w is how fast it turns seen from above. The sensor
//! leans too and sees w*cos(lean) around the motorcycle's upright axis, so
//! sin(lean) = v*(what the sensor sees)/g.
//!
//! Cornera's loggers show the same while riding (`internal/lean` in
//! core-app-logger).

use crate::channel::Channel;
use std::sync::Arc;

const GRAVITY: f64 = 9.81;
/// Below this speed, in km/h, a rider balances by steering.
const MIN_SPEED: f64 = 15.0;
/// Standing still, the sensor learns which way is up and its own error.
const STANDING: f64 = 1.0;
/// Turning faster than this while standing still is someone moving the bike.
const MAX_ERROR: f64 = 8.0;
const LEARN_TIME: f64 = 2.0;
const SMOOTH_TIME: f64 = 0.2;
const MAX_ELAPSED: f64 = 1.0;

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

fn approach(a: &mut [f64; 3], b: [f64; 3], part: f64) {
    for (a, b) in a.iter_mut().zip(b) {
        *a += (b - *a) * part;
    }
}

/// Positive to the right. Accelerations in g, turn rates in °/s, speed in km/h.
/// Nothing if the sensor never stood still, which is how it learns what is up.
pub fn estimate(accel: [&Channel; 3], turn: [&Channel; 3], speed: &Channel) -> Option<Channel> {
    let time = &accel[0].time;
    let speeds = speed.sample(time);
    let (mut up, mut drift) = ([0.0; 3], [0.0; 3]);
    let (mut learned, mut rate, mut last) = (0.0, 0.0, f64::NEG_INFINITY);
    let mut values = Vec::with_capacity(time.len());
    for (row, (&now, &speed)) in time.iter().zip(&speeds).enumerate() {
        let elapsed = now - last;
        last = now;
        let read = |from: [&Channel; 3]| from.map(|it| it.values[row]);
        if elapsed <= MAX_ELAPSED {
            let (a, mut w) = (read(accel), read(turn));
            let size = dot(up, up).sqrt();
            if speed < STANDING {
                if dot(w, w).sqrt() <= MAX_ERROR {
                    let part = elapsed / (f64::min(learned, LEARN_TIME) + elapsed);
                    approach(&mut up, a, part);
                    approach(&mut drift, w, part);
                    learned += elapsed;
                    rate = 0.0;
                }
            } else if learned >= LEARN_TIME && size > 0.0 {
                for (w, drift) in w.iter_mut().zip(drift) {
                    *w -= drift;
                }
                let part = 1.0 - (-elapsed / SMOOTH_TIME).exp();
                rate += (dot(w, up) / size - rate) * part;
            }
        }
        values.push(if learned < LEARN_TIME || speed.is_nan() {
            f64::NAN
        } else if speed < MIN_SPEED {
            0.0
        } else {
            let sine = speed / 3.6 * rate.to_radians() / GRAVITY;
            -sine.clamp(-1.0, 1.0).asin().to_degrees()
        });
    }
    (learned >= LEARN_TIME).then(|| Channel {
        id: "lean".into(),
        name: None,
        unit: "°".into(),
        step: false,
        time: Arc::clone(time),
        values: values.into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_steady_corner() {
        // Standing for 5 s, then 72 km/h through a corner to the left at 30°,
        // with a sensor that is off by 1 °/s.
        let time: Arc<Vec<f64>> = Arc::new((0..2000).map(|it| f64::from(it) / 100.0).collect());
        let channel = |value: &dyn Fn(f64) -> f64| Channel {
            id: String::new(),
            name: None,
            unit: String::new(),
            step: false,
            time: Arc::clone(&time),
            values: Arc::new(time.iter().map(|it| value(*it)).collect()),
        };
        let zero = channel(&|_| 0.0);
        let up = channel(&|_| 1.0);
        let sensed = (0.5 * GRAVITY / 20.0).to_degrees();
        let turn = channel(&|at| if at < 5.0 { 1.0 } else { 1.0 + sensed });
        let speed = channel(&|at| if at < 5.0 { 0.0 } else { 72.0 });
        let lean = estimate([&zero, &zero, &up], [&zero, &zero, &turn], &speed).unwrap();
        assert!(
            (lean.values[1999] + 30.0).abs() < 0.1,
            "{}",
            lean.values[1999]
        );
        assert!(lean.values[0].is_nan());
        assert!(lean.values[450].abs() < 1e-9);
    }
}
