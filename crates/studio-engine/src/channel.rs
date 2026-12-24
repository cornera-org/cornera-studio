//! One recorded or calculated quantity over time, at its own sample rate.

use crate::units::Unit;
use std::sync::Arc;

/// Longer without a sample, and nobody knows what happened in between.
pub const MAX_GAP: f64 = 3.0;

#[derive(Clone, Debug)]
pub struct Channel {
    /// One of the catalog, such as "speed", or else its stream and field.
    pub id: String,
    /// What the recording calls it, if that says more than the ID.
    pub name: Option<String>,
    pub unit: String,
    /// Holds its value until the next one, like a gear.
    pub step: bool,
    /// Seconds since the session began, always rising. Channels of one stream
    /// share it.
    pub time: Arc<Vec<f64>>,
    pub values: Arc<Vec<f64>>,
}

impl Channel {
    pub fn is_empty(&self) -> bool {
        self.time.is_empty()
    }

    /// Samples per second, for the usual distance between two samples.
    pub fn rate(&self) -> f64 {
        match (self.time.first(), self.time.last()) {
            (Some(first), Some(last)) if last > first => {
                (self.time.len() - 1) as f64 / (last - first)
            }
            _ => 0.0,
        }
    }

    /// The same in another unit. Nothing if that is not possible.
    pub fn converted(&self, unit: &str) -> Option<Self> {
        if unit == self.unit {
            return Some(self.clone());
        }
        let (scale, offset) = Unit::parse(&self.unit)?.conversion(Unit::parse(unit)?)?;
        Some(Self {
            unit: unit.to_owned(),
            values: Arc::new(self.values.iter().map(|it| it * scale + offset).collect()),
            ..self.clone()
        })
    }

    /// The values at some times, which must not go back. NaN in a hole.
    pub fn sample(&self, at: &[f64]) -> Vec<f64> {
        sample(&self.time, &self.values, self.step, at)
    }

    /// The samples from one time to another.
    pub fn range(&self, from: f64, to: f64) -> std::ops::Range<usize> {
        let start = self.time.partition_point(|it| *it < from);
        let end = self.time.partition_point(|it| *it <= to);
        start..end.max(start)
    }
}

pub fn sample(time: &[f64], values: &[f64], step: bool, at: &[f64]) -> Vec<f64> {
    let (Some(first), Some(last)) = (time.first(), time.last()) else {
        return vec![f64::NAN; at.len()];
    };
    let mut row = at.first().map_or(0, |start| {
        time.partition_point(|it| it <= start).saturating_sub(1)
    });
    at.iter()
        .map(|&moment| {
            if moment <= *first || moment >= *last {
                let (off, index) = if moment <= *first {
                    (first - moment, 0)
                } else {
                    (moment - last, time.len() - 1)
                };
                return if off <= MAX_GAP {
                    values[index]
                } else {
                    f64::NAN
                };
            }
            while time[row + 1] <= moment {
                row += 1;
            }
            let span = time[row + 1] - time[row];
            if span > MAX_GAP {
                return f64::NAN;
            }
            let (from, to) = (values[row], values[row + 1]);
            if step {
                from
            } else {
                from + (to - from) * (moment - time[row]) / span
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_between_and_around() {
        let (time, values) = ([0.0, 1.0, 2.0, 9.0], [0.0, 10.0, 0.0, 5.0]);
        let at = [-5.0, -1.0, 0.5, 1.0, 1.25, 2.0, 5.0, 9.5, 20.0];
        let found = sample(&time, &values, false, &at);
        let expected = [
            f64::NAN,
            0.0,
            5.0,
            10.0,
            7.5,
            f64::NAN,
            f64::NAN,
            5.0,
            f64::NAN,
        ];
        for (index, (a, b)) in found.iter().zip(expected).enumerate() {
            assert!(
                a.to_bits() == b.to_bits() || a.is_nan() && b.is_nan(),
                "{index}: {a} {b}"
            );
        }
    }

    #[test]
    fn changes_its_unit() {
        let speed = Channel {
            id: "speed".into(),
            name: None,
            unit: "km/h".into(),
            step: false,
            time: Arc::new(vec![0.0]),
            values: Arc::new(vec![36.0]),
        };
        assert!((speed.converted("m/s").unwrap().values[0] - 10.0).abs() < 1e-9);
        assert!(Arc::ptr_eq(
            &speed.converted("km/h").unwrap().values,
            &speed.values
        ));
        assert!(speed.converted("bar").is_none());
    }

    #[test]
    fn a_step_holds() {
        let found = sample(&[0.0, 1.0, 2.0], &[1.0, 2.0, 3.0], true, &[0.9, 1.0, 1.9]);
        assert_eq!(found, [1.0, 2.0, 2.0]);
    }
}
