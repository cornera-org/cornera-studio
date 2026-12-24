//! Laps from positions. The rules are those of the lap timer in Cornera's loggers
//! (`internal/laptimer` in core-app-logger), so that both find the same laps.

use crate::channel::MAX_GAP;
use crate::geo::{Path, Point, distance};
use serde::{Deserialize, Serialize};

const MIN_LAP_TIME: f64 = 15.0;
const MIN_LAP_DISTANCE: f64 = 300.0;
/// A lap with a stop is a visit to the pits.
const STOP_TIME: f64 = 10.0;
const STOP_SPEED: f64 = 5.0 / 3.6;
/// GPS drifts while standing still.
const MIN_SPEED: f64 = 3.0 / 3.6;
/// How far beside the finish line still counts as crossing it.
const HALF_WIDTH: f64 = 25.0;
const LEARN_HALF_WIDTH: f64 = 15.0;
const CRUMB_SPACING: f64 = 10.0;
const MAX_CRUMBS: usize = 3000;

/// From one time to another, in seconds since the session began.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Lap {
    /// From 1. The whole session is 0.
    pub number: u32,
    pub start: f64,
    pub end: f64,
}

impl Lap {
    pub fn duration(&self) -> f64 {
        self.end - self.start
    }
}

/// A line across the track that counts in one direction.
#[derive(Clone, Copy, Debug)]
pub struct Gate {
    pub at: Point,
    /// Length 1.
    pub direction: Point,
}

impl Gate {
    /// Nothing if both places are the same.
    pub fn new(at: Point, from: Point, to: Point) -> Option<Self> {
        let length = distance(from, to);
        let direction = [(to[0] - from[0]) / length, (to[1] - from[1]) / length];
        (length > 0.0).then_some(Self { at, direction })
    }

    /// After which part of the way it is crossed, if it is.
    fn crossed(&self, from: Point, to: Point, half_width: f64) -> Option<f64> {
        let [dx, dy] = self.direction;
        let ahead = |p: Point| (p[0] - self.at[0]) * dx + (p[1] - self.at[1]) * dy;
        let (a, b) = (ahead(from), ahead(to));
        // Crossing at more than 45 degrees is a different road.
        if a >= 0.0 || b < 0.0 || b - a < distance(from, to) * std::f64::consts::FRAC_1_SQRT_2 {
            return None;
        }
        let part = a / (a - b);
        let x = from[0] + part * (to[0] - from[0]) - self.at[0];
        let y = from[1] + part * (to[1] - from[1]) - self.at[1];
        ((x * dy - y * dx).abs() <= half_width).then_some(part)
    }
}

/// Goes along a path, step by step, and tells when the way got lost: without
/// positions, or standing still for long.
struct Walk<'a> {
    path: &'a Path,
    row: usize,
    distance: f64,
    stopped_since: Option<f64>,
}

enum Step {
    Lost,
    Moved { row: usize, distance: f64 },
}

impl<'a> Walk<'a> {
    fn new(path: &'a Path) -> Self {
        Self {
            path,
            row: 0,
            distance: 0.0,
            stopped_since: None,
        }
    }
}

impl Iterator for Walk<'_> {
    type Item = Step;

    fn next(&mut self) -> Option<Step> {
        loop {
            self.row += 1;
            let (row, path) = (self.row, self.path);
            let now = *path.time.get(row)?;
            if now - path.time[row - 1] > MAX_GAP {
                self.stopped_since = None;
                return Some(Step::Lost);
            }
            if path.speed[row] >= STOP_SPEED {
                self.stopped_since = None;
            } else if now - *self.stopped_since.get_or_insert(now) >= STOP_TIME {
                return Some(Step::Lost);
            }
            let moved = distance(path.points[row - 1], path.points[row]);
            if path.speed[row] >= MIN_SPEED && moved > 0.0 {
                self.distance += moved;
                return Some(Step::Moved {
                    row,
                    distance: moved,
                });
            }
        }
    }
}

/// Between two rows of a path.
fn moment(path: &Path, row: usize, part: f64) -> f64 {
    path.time[row - 1] + part * (path.time[row] - path.time[row - 1])
}

/// The complete laps over a finish line.
pub fn cut(path: &Path, gate: &Gate) -> Vec<Lap> {
    let mut laps: Vec<Lap> = Vec::new();
    let mut begun: Option<(f64, f64)> = None;
    let mut walk = Walk::new(path);
    while let Some(step) = walk.next() {
        let Step::Moved { row, distance } = step else {
            begun = None;
            continue;
        };
        let Some(part) = gate.crossed(path.points[row - 1], path.points[row], HALF_WIDTH) else {
            continue;
        };
        let now = moment(path, row, part);
        let here = walk.distance - distance * (1.0 - part);
        match begun {
            Some((start, from)) if now - start < MIN_LAP_TIME || here - from < MIN_LAP_DISTANCE => {
                continue;
            }
            Some((start, _)) => laps.push(Lap {
                number: laps.len() as u32 + 1,
                start,
                end: now,
            }),
            None => {}
        }
        begun = Some((now, here));
    }
    laps
}

/// Finds a finish line without knowing the track: the first place that is
/// passed twice in the same direction.
pub fn learn(path: &Path) -> Option<Gate> {
    struct Crumb {
        gate: Gate,
        time: f64,
        distance: f64,
    }
    let mut crumbs: Vec<Crumb> = Vec::new();
    let mut walk = Walk::new(path);
    while let Some(step) = walk.next() {
        let Step::Moved { row, distance } = step else {
            crumbs.clear();
            continue;
        };
        let (from, to) = (path.points[row - 1], path.points[row]);
        for crumb in &crumbs {
            if walk.distance - crumb.distance < MIN_LAP_DISTANCE {
                break; // The rest is even closer behind.
            }
            if let Some(part) = crumb.gate.crossed(from, to, LEARN_HALF_WIDTH)
                && moment(path, row, part) - crumb.time >= MIN_LAP_TIME
            {
                return Some(crumb.gate);
            }
        }
        let near = |it: &Crumb| walk.distance - it.distance < CRUMB_SPACING;
        if distance > 0.0 && !crumbs.last().is_some_and(near) {
            if crumbs.len() >= MAX_CRUMBS {
                crumbs.drain(..MAX_CRUMBS / 10);
            }
            crumbs.push(Crumb {
                gate: Gate::new(to, from, to)?,
                time: path.time[row],
                distance: walk.distance,
            });
        }
    }
    None
}
