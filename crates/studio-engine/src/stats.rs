//! Numbers that sum up a channel over a part of the session.

use crate::channel::{Channel, MAX_GAP};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Stats {
    pub min: f64,
    pub max: f64,
    /// Over the time, so that it does not depend on the sample rate.
    pub mean: f64,
    pub deviation: f64,
}

/// Over the samples from one time to another for which the condition is not 0.
/// Nothing if there are none.
pub fn stats(channel: &Channel, from: f64, to: f64, condition: Option<&Channel>) -> Option<Stats> {
    let range = channel.range(from, to);
    let (time, values) = (&channel.time[range.clone()], &channel.values[range]);
    let kept = condition.map(|it| it.sample(time));
    let mut found = Stats {
        min: f64::INFINITY,
        max: f64::NEG_INFINITY,
        mean: 0.0,
        deviation: 0.0,
    };
    let (mut weight, mut squares) = (0.0, 0.0);
    for (row, &value) in values.iter().enumerate() {
        let holds = kept
            .as_ref()
            .is_none_or(|it| it[row] != 0.0 && !it[row].is_nan());
        if value.is_nan() || !holds {
            continue;
        }
        found.min = found.min.min(value);
        found.max = found.max.max(value);
        let before = time[row.saturating_sub(1)];
        let after = time[(row + 1).min(time.len() - 1)];
        // One sample alone still counts.
        let share = ((after - before) / 2.0).clamp(1e-6, MAX_GAP);
        weight += share;
        let off = value - found.mean;
        found.mean += off * share / weight;
        squares += share * off * (value - found.mean);
    }
    if weight == 0.0 {
        return None;
    }
    found.deviation = (squares / weight).sqrt();
    Some(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn channel(time: &[f64], values: &[f64]) -> Channel {
        Channel {
            id: "x".into(),
            name: None,
            unit: String::new(),
            step: false,
            time: Arc::new(time.to_vec()),
            values: Arc::new(values.to_vec()),
        }
    }

    #[test]
    fn sums_up() {
        let it = channel(&[0.0, 1.0, 2.0, 3.0, 4.0], &[1.0, 3.0, 3.0, 3.0, f64::NAN]);
        let found = stats(&it, 1.0, 3.0, None).unwrap();
        assert_eq!((found.min, found.max, found.mean), (3.0, 3.0, 3.0));
        assert!(found.deviation.abs() < 1e-12);
        assert_eq!(stats(&it, 5.0, 6.0, None), None);
        let when = channel(&[0.0, 0.5, 0.6, 4.0], &[1.0, 1.0, 0.0, 0.0]);
        assert_eq!(stats(&it, 0.0, 4.0, Some(&when)).unwrap().max, 1.0);
    }
}
