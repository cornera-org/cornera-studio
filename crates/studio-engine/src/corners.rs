//! Where a lap lost time against another one, corner by corner, and why.

use crate::channel::Channel;
use crate::grid::Grid;
use crate::track::Track;
use serde::Serialize;

/// Slowing down more than this is braking, in m/s².
const BRAKING: f64 = 3.0;
/// Less than this is noise.
const SMALL_TIME: f64 = 0.02;
const SMALL_DISTANCE: f64 = 5.0;
const SMALL_SPEED: f64 = 1.0;
/// Further apart, and they did not brake for the same thing.
const MAX_APART: f64 = 120.0;

/// A lap and the speed in it.
#[derive(Clone, Copy)]
pub struct Driven<'a> {
    /// Over the distance.
    pub grid: &'a Grid,
    /// In m/s, at each point of the grid.
    pub speed: &'a [f64],
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CornerReport {
    pub name: String,
    /// In metres along the track, like the next two.
    pub from: f64,
    pub at: f64,
    pub to: f64,
    /// In seconds. Positive is slower than the reference.
    pub lost: f64,
    /// The slowest speed in m/s, and the one of the reference.
    pub speed: f64,
    pub reference_speed: f64,
    /// How many metres before the reference it braked.
    pub brakes_early: Option<f64>,
    pub cause: Cause,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Cause {
    Level,
    Faster,
    EarlyBraking,
    SlowCorner,
    SlowExit,
}

impl Driven<'_> {
    fn index(&self, place: f64) -> usize {
        ((place / self.grid.step).round() as usize).min(self.grid.time.len() - 1)
    }

    fn took(&self, from: f64, to: f64) -> f64 {
        self.grid.time_at(to) - self.grid.time_at(from)
    }

    fn slowest(&self, from: f64, to: f64) -> (f64, f64) {
        let (first, last) = (self.index(from), self.index(to));
        let part = first..=last;
        let index = part
            .min_by(|a, b| self.speed[*a].total_cmp(&self.speed[*b]))
            .unwrap_or(first);
        (index as f64 * self.grid.step, self.speed[index])
    }

    /// Where the braking for the slowest place began.
    fn braked(&self, from: f64, slowest: f64) -> Option<f64> {
        // Over 10 m, since a GPS speed is not smooth.
        let reach = (5.0 / self.grid.step).round() as usize;
        let slows = |index: usize| {
            let before = index.saturating_sub(reach);
            let after = (index + reach).min(self.speed.len() - 1);
            let elapsed = self.grid.time[after] - self.grid.time[before];
            elapsed > 0.0 && (self.speed[before] - self.speed[after]) / elapsed > BRAKING
        };
        let mut begun = None;
        for index in (self.index(from)..=self.index(slowest)).rev() {
            if slows(index) {
                begun = Some(index as f64 * self.grid.step);
            } else if begun.is_some_and(|it| it - index as f64 * self.grid.step > 20.0) {
                break;
            }
        }
        begun
    }
}

pub fn report(track: &Track, length: f64, lap: Driven, reference: Driven) -> Vec<CornerReport> {
    let ends = track.corners.iter().skip(1).map(|it| it.from);
    track
        .corners
        .iter()
        .zip(ends.chain([length]))
        .map(|(corner, to)| {
            let from = corner.from;
            let (slowest, speed) = lap.slowest(from, to);
            let (reference_slowest, reference_speed) = reference.slowest(from, to);
            let brakes_early = reference
                .braked(from, reference_slowest)
                .zip(lap.braked(from, slowest))
                .map(|(reference, own)| reference - own)
                .filter(|it| it.abs() < MAX_APART);
            let lost = lap.took(from, to) - reference.took(from, to);
            let on_the_way_out =
                lap.took(corner.at, to) - reference.took(corner.at, to) > lost / 2.0;
            let cause = if lost < -SMALL_TIME {
                Cause::Faster
            } else if lost < SMALL_TIME {
                Cause::Level
            } else if !on_the_way_out && brakes_early.is_some_and(|it| it > SMALL_DISTANCE) {
                Cause::EarlyBraking
            } else if reference_speed - speed > SMALL_SPEED / 3.6 {
                Cause::SlowCorner
            } else {
                Cause::SlowExit
            };
            CornerReport {
                name: corner.name.clone(),
                from,
                at: corner.at,
                to,
                lost,
                speed,
                reference_speed,
                brakes_early,
                cause,
            }
        })
        .collect()
}

/// The time of a lap in each sector.
pub fn sectors(track: &Track, length: f64, grid: &Grid) -> Vec<f64> {
    let mut from = 0.0;
    let ends = track.sectors.iter().copied().chain([length]);
    ends.map(|to| {
        let took = grid.time_at(to) - grid.time_at(from);
        from = to;
        took
    })
    .collect()
}

/// The speed in m/s on a grid.
pub fn speed_on(grid: &Grid, kmh: &Channel) -> Vec<f64> {
    kmh.sample(&grid.time).iter().map(|it| it / 3.6).collect()
}
