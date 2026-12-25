//! A race track: its line, from finish to finish, and what lies along it. Every
//! distance is measured along this line, whichever way a lap took. This brings
//! the same corner of all laps to the same place.

use crate::geo::{Frame, Path, Point, between, distance};
use crate::laps::{self, Gate, Lap};
use serde::{Deserialize, Serialize};

const SPACING: f64 = 5.0;
/// A bend is a corner if it is tighter than this radius...
const MAX_RADIUS: f64 = 250.0;
/// ...and turns this much, in degrees.
const MIN_TURN: f64 = 15.0;
/// Shorter than this between two bends the same way, and they are one corner.
const MIN_BETWEEN: f64 = 40.0;
/// How much longer or shorter than the track a lap may be.
const TOLERANCE: f64 = 0.08;
/// Over this much of its end, a learned lap is led to where it began. GPS drifts
/// by metres during a lap, and a kink there would turn the finish line.
const CLOSING: f64 = 150.0;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Track {
    pub id: String,
    pub name: String,
    /// Latitude and longitude. It begins at the finish line and ends just
    /// before it.
    pub line: Vec<[f64; 2]>,
    pub corners: Vec<Corner>,
    /// Where one sector ends and the next begins, in metres.
    pub sectors: Vec<f64>,
    /// Learned from a game. The first real session there replaces it.
    #[serde(default)]
    pub simulated: bool,
}

/// It lasts from the end of the corner before to the beginning of the next one,
/// so that the corners together are the whole lap.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Corner {
    pub name: String,
    pub from: f64,
    /// The slowest place.
    pub at: f64,
}

impl Track {
    /// Learns a track from a lap.
    pub fn from_lap(id: String, name: String, path: &Path, lap: &Lap) -> Option<Self> {
        let (time, points) = path.part(lap.start, lap.end);
        let along = measure(&points);
        let length = *along.last()?;
        let count = (length / SPACING).round() as usize;
        if count < 20 {
            return None;
        }
        let (first, last) = (points[0], points[points.len() - 1]);
        let closing = CLOSING.min(length / 2.0);
        let even: Vec<(f64, Point)> = (0..count)
            .map(|index| {
                let place = length * index as f64 / count as f64;
                let next = along
                    .partition_point(|it| *it <= place)
                    .min(along.len() - 1);
                let part = (place - along[next - 1]) / (along[next] - along[next - 1]);
                let moment = time[next - 1] + part * (time[next] - time[next - 1]);
                let point = between(points[next - 1], points[next], part);
                let share = ((place - length) / closing + 1.0).max(0.0);
                let closed = [0, 1].map(|it| point[it] + share * (first[it] - last[it]));
                (moment, closed)
            })
            .collect();
        let smooth = |index: usize| {
            if index == 0 {
                return even[0].1; // Exactly where the lap began.
            }
            let around = [index - 1, index, (index + 1) % count].map(|it| even[it].1);
            [0, 1].map(|axis| around.iter().map(|it| it[axis]).sum::<f64>() / 3.0)
        };
        let line: Vec<[f64; 2]> = (0..count).map(|it| path.frame.place(smooth(it))).collect();
        let mut track = Self {
            id,
            name,
            line,
            corners: Vec::new(),
            sectors: Vec::new(),
            simulated: false,
        };
        let line = track.measured()?;
        let speeds: Vec<f64> = even
            .iter()
            .map(|(moment, _)| {
                let next = path.time.partition_point(|it| it <= moment);
                path.speed[next.min(path.speed.len() - 1)]
            })
            .collect();
        track.corners = find_corners(&line, &speeds);
        track.sectors = vec![line.length / 3.0, line.length * 2.0 / 3.0];
        Some(track)
    }

    pub fn measured(&self) -> Option<Line> {
        let [lat, lon] = *self.line.first()?;
        let frame = Frame::new(lat, lon);
        let mut points: Vec<Point> = self
            .line
            .iter()
            .map(|[lat, lon]| frame.point(*lat, *lon))
            .collect();
        points.push(points[0]);
        let along = measure(&points);
        let length = *along.last()?;
        (length > 0.0).then_some(Line {
            frame,
            points,
            along,
            length,
        })
    }

    /// Moves the finish line forward, and everything else stays where it is.
    pub fn move_finish(&mut self, metres: f64) {
        let Some(line) = self.measured() else { return };
        let count = self.line.len();
        self.line = (0..count)
            .map(|index| {
                let place = metres + line.length * index as f64 / count as f64;
                line.frame.place(line.at(place.rem_euclid(line.length)))
            })
            .collect();
        let shift = |place: &mut f64| *place = (*place - metres).rem_euclid(line.length);
        self.sectors.iter_mut().for_each(shift);
        self.sectors.retain(|it| *it > 1.0);
        self.sectors.sort_by(f64::total_cmp);
        for corner in &mut self.corners {
            shift(&mut corner.from);
            shift(&mut corner.at);
        }
        self.corners.sort_by(|a, b| a.at.total_cmp(&b.at));
        if let Some(first) = self.corners.first_mut() {
            first.from = 0.0;
        }
    }
}

/// The distance from the first point to each one.
fn measure(points: &[Point]) -> Vec<f64> {
    let mut total = 0.0;
    let steps = points.windows(2).map(|it| distance(it[0], it[1]));
    std::iter::once(0.0)
        .chain(steps.map(|step| {
            total += step;
            total
        }))
        .collect()
}

/// A track with its distances worked out. The first point is the last one too.
#[derive(Clone, Debug)]
pub struct Line {
    pub frame: Frame,
    pub points: Vec<Point>,
    along: Vec<f64>,
    pub length: f64,
}

impl Line {
    pub fn gate(&self) -> Option<Gate> {
        let before = self.points[self.points.len() - 2];
        Gate::new(self.points[0], before, self.points[1])
    }

    pub fn at(&self, place: f64) -> Point {
        let next = self
            .along
            .partition_point(|it| *it <= place)
            .clamp(1, self.points.len() - 1);
        let (from, to) = (self.along[next - 1], self.along[next]);
        between(
            self.points[next - 1],
            self.points[next],
            ((place - from) / (to - from)).clamp(0.0, 1.0),
        )
    }

    /// A path in the metres of this track.
    pub fn localize(&self, path: &Path) -> Path {
        let points = path
            .points
            .iter()
            .map(|point| {
                let [lat, lon] = path.frame.place(*point);
                self.frame.point(lat, lon)
            })
            .collect();
        Path {
            frame: self.frame,
            points,
            ..path.clone()
        }
    }

    /// The laps of a path in the metres of this track. Nothing if it went
    /// another way, on a longer or shorter variant of the track.
    pub fn laps(&self, path: &Path) -> Vec<Lap> {
        let laps = self.gate().map_or_else(Vec::new, |it| laps::cut(path, &it));
        let fits = |lap: &&Lap| {
            let driven = measure(&path.part(lap.start, lap.end).1);
            let driven = driven.last().copied().unwrap_or(0.0);
            (driven / self.length - 1.0).abs() < TOLERANCE
        };
        if laps.iter().filter(fits).count() * 2 >= laps.len() {
            laps
        } else {
            Vec::new()
        }
    }

    /// How far along the track each place of a lap is: from 0 to the length, and
    /// never back.
    pub fn distances(&self, points: &[Point]) -> Vec<f64> {
        /// How far a lap can get ahead of what it drove, on a shorter line.
        const AHEAD: f64 = 60.0;
        let mut found = Vec::with_capacity(points.len());
        let (mut place, mut segment) = (0.0, 0);
        for (index, &point) in points.iter().enumerate() {
            let moved = index
                .checked_sub(1)
                .map_or(0.0, |before| distance(points[before], point));
            let limit = place + moved * 1.5 + AHEAD;
            let mut best = (f64::INFINITY, place, segment);
            for next in segment..self.points.len() - 1 {
                if self.along[next] > limit {
                    break;
                }
                let (from, to) = (self.points[next], self.points[next + 1]);
                let size = self.along[next + 1] - self.along[next];
                let ahead = ((point[0] - from[0]) * (to[0] - from[0])
                    + (point[1] - from[1]) * (to[1] - from[1]))
                    / size;
                let ahead = ahead.clamp(0.0, size);
                let here = self.along[next] + ahead;
                let off = distance(point, between(from, to, ahead / size));
                // Where two parts of the track are close, the expected one wins.
                let cost = off * off + 0.05 * (here - place - moved).powi(2);
                if cost < best.0 {
                    best = (cost, here, next);
                }
            }
            place = f64::max(place, best.1);
            segment = best.2;
            found.push(place);
        }
        if let [first, .., last] = found.as_mut_slice() {
            *first = 0.0;
            *last = self.length;
        }
        found
    }
}

fn find_corners(line: &Line, speeds: &[f64]) -> Vec<Corner> {
    let count = line.points.len() - 1;
    let step = line.length / count as f64;
    let heading = |index: usize| {
        let (from, to) = (line.points[index % count], line.points[(index + 1) % count]);
        (to[0] - from[0]).atan2(to[1] - from[1])
    };
    let turns: Vec<f64> = (0..count)
        .map(|index| {
            let turn = heading(index) - heading(index + count - 1);
            (turn + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI
        })
        .collect();
    let smooth = |index: usize| {
        const REACH: usize = 3;
        let around = (0..=2 * REACH).map(|it| turns[(index + count + it - REACH) % count]);
        around.sum::<f64>() / (2 * REACH + 1) as f64
    };

    // Bends one way, from one point to another.
    let mut bends: Vec<(usize, usize, f64)> = Vec::new();
    for index in 0..count {
        let turn = smooth(index);
        if turn.abs() < step / MAX_RADIUS {
            continue;
        }
        match bends.last_mut() {
            Some((_, end, sum))
                if sum.signum() == turn.signum() && (index - *end) as f64 * step < MIN_BETWEEN =>
            {
                *end = index;
                *sum += turn;
            }
            _ => bends.push((index, index, turn)),
        }
    }
    bends.retain(|(_, _, turn)| turn.abs().to_degrees() >= MIN_TURN);

    let slowest = |(from, to, _): &(usize, usize, f64)| {
        (*from..=*to)
            .min_by(|a, b| speeds[*a].total_cmp(&speeds[*b]))
            .unwrap_or(*from)
    };
    let apexes: Vec<usize> = bends.iter().map(slowest).collect();
    let mut from = 0;
    apexes
        .iter()
        .enumerate()
        .map(|(index, &apex)| {
            if index > 0 {
                from = (apexes[index - 1]..=apex)
                    .max_by(|a, b| speeds[*a].total_cmp(&speeds[*b]))
                    .unwrap_or(apex);
            }
            Corner {
                name: format!("T{}", index + 1),
                from: from as f64 * step,
                at: apex as f64 * step,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drift_during_a_lap_does_not_turn_the_finish_line() {
        // A circle that ends 8 metres beside its beginning.
        let count = 600;
        let turn = |index: usize| std::f64::consts::TAU * index as f64 / f64::from(count);
        let place = |index: usize| {
            let radius = 160.0 + 8.0 * index as f64 / f64::from(count);
            [radius * turn(index).cos(), radius * turn(index).sin()]
        };
        let points: Vec<Point> = (0..=count as usize).map(place).collect();
        let path = Path {
            frame: Frame::new(48.0, 0.2),
            time: (0..=count).map(|it| f64::from(it) / 10.0).collect(),
            speed: vec![17.0; points.len()],
            points,
        };
        let lap = Lap {
            number: 1,
            start: 0.0,
            end: 60.0,
        };
        let track = Track::from_lap("id".into(), "Name".into(), &path, &lap).unwrap();
        let gate = track.measured().unwrap().gate().unwrap();
        let off = gate.direction[0].atan2(gate.direction[1]).to_degrees();
        assert!(off.abs() < 6.0, "{off} degrees");
    }
}
