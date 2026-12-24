//! A lap on an even grid, over the distance or over the time. Everything that is
//! drawn is sampled on it, so that laps can be compared point by point.

use crate::channel::Channel;
use crate::geo::{Path, Point};
use crate::laps::Lap;
use crate::track::Line;
use serde::{Deserialize, Serialize};

const METRES: f64 = 0.25;
const SECONDS: f64 = 0.01;
/// Enough for the whole of a long session.
const MAX_POINTS: f64 = 400_000.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Axis {
    Distance,
    Time,
}

#[derive(Clone, Debug)]
pub struct Grid {
    /// In metres or seconds, from one point to the next. The first one is 0.
    pub step: f64,
    /// The time of each point, in seconds since the session began.
    pub time: Vec<f64>,
}

fn steps(length: f64, wanted: f64) -> (usize, f64) {
    let count = (length / wanted).ceil().clamp(1.0, MAX_POINTS);
    (count as usize, length / count)
}

impl Grid {
    pub fn over_time(lap: &Lap) -> Self {
        let (count, step) = steps(lap.duration(), SECONDS);
        let time = (0..=count).map(|it| lap.start + it as f64 * step).collect();
        Self { step, time }
    }

    /// The path has to be in the metres of the track.
    pub fn over_distance(line: &Line, path: &Path, lap: &Lap) -> Self {
        let (time, points) = path.part(lap.start, lap.end);
        let places = line.distances(&points);
        let (count, step) = steps(line.length, METRES);
        let mut next = 1;
        let time = (0..=count)
            .map(|it| {
                let place = it as f64 * step;
                while next + 1 < places.len() && places[next] < place {
                    next += 1;
                }
                let span = places[next] - places[next - 1];
                let part = if span > 0.0 {
                    ((place - places[next - 1]) / span).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                time[next - 1] + part * (time[next] - time[next - 1])
            })
            .collect();
        Self { step, time }
    }

    /// The time at a place, or the other way round for a grid over time.
    pub fn time_at(&self, place: f64) -> f64 {
        let last = self.time.len() - 1;
        let position = (place / self.step).clamp(0.0, last as f64);
        let index = (position as usize).min(last.saturating_sub(1));
        let (from, to) = (self.time[index], self.time[(index + 1).min(last)]);
        from + (to - from) * (position - index as f64)
    }

    /// Where a time is on the grid.
    pub fn place_at(&self, time: f64) -> f64 {
        let next = self
            .time
            .partition_point(|it| *it <= time)
            .clamp(1, self.time.len().max(2) - 1);
        let (from, to) = (self.time[next - 1], self.time[next]);
        let part = if to > from {
            (time - from) / (to - from)
        } else {
            0.0
        };
        ((next - 1) as f64 + part.clamp(0.0, 1.0)) * self.step
    }

    pub fn sample(&self, channel: &Channel) -> Vec<f32> {
        narrow(channel.sample(&self.time))
    }

    /// The time since the lap began.
    pub fn elapsed(&self) -> Vec<f32> {
        narrow(self.time.iter().map(|it| it - self.time[0]))
    }

    /// The way that was driven, as metres east and north.
    pub fn places(&self, path: &Path) -> (Vec<f32>, Vec<f32>) {
        let points: Vec<Point> = self.time.iter().map(|it| path.at(*it)).collect();
        (
            narrow(points.iter().map(|it| it[0])),
            narrow(points.iter().map(|it| it[1])),
        )
    }
}

/// What the screen gets. It has far fewer pixels than this has digits.
#[allow(clippy::cast_possible_truncation)]
fn narrow(values: impl IntoIterator<Item = f64>) -> Vec<f32> {
    values.into_iter().map(|it| it as f32).collect()
}
