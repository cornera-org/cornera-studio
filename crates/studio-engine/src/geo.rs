//! Places on a flat map, which is exact enough for a race track.

use crate::channel::Channel;

const EARTH: f64 = 6_371_000.0;

pub type Point = [f64; 2];

pub fn distance(a: Point, b: Point) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

pub fn between(a: Point, b: Point, part: f64) -> Point {
    [a[0] + (b[0] - a[0]) * part, a[1] + (b[1] - a[1]) * part]
}

/// Metres east and north of a place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    lat: f64,
    lon: f64,
}

impl Frame {
    pub fn new(lat: f64, lon: f64) -> Self {
        Self { lat, lon }
    }

    fn metres_per_degree(self) -> Point {
        let north = EARTH.to_radians();
        [north * self.lat.to_radians().cos(), north]
    }

    pub fn point(self, lat: f64, lon: f64) -> Point {
        let [east, north] = self.metres_per_degree();
        [(lon - self.lon) * east, (lat - self.lat) * north]
    }

    /// Latitude and longitude.
    pub fn place(self, [x, y]: Point) -> [f64; 2] {
        let [east, north] = self.metres_per_degree();
        [self.lat + y / north, self.lon + x / east]
    }
}

/// The way that was driven.
#[derive(Clone, Debug)]
pub struct Path {
    pub frame: Frame,
    pub time: Vec<f64>,
    pub points: Vec<Point>,
    /// In m/s.
    pub speed: Vec<f64>,
}

impl Path {
    pub fn new(lat: &Channel, lon: &Channel, speed_kmh: Option<&Channel>) -> Option<Self> {
        let frame = Frame::new(*lat.values.first()?, *lon.values.first()?);
        let points: Vec<Point> = lat
            .values
            .iter()
            .zip(lon.values.iter())
            .map(|(lat, lon)| frame.point(*lat, *lon))
            .collect();
        let time = lat.time.to_vec();
        let speed = match speed_kmh {
            Some(speed) => speed.sample(&time).iter().map(|it| it / 3.6).collect(),
            None => speeds(&time, &points),
        };
        Some(Self {
            frame,
            time,
            points,
            speed,
        })
    }

    /// How far it went, in metres. GPS drifts while standing still.
    pub fn length(&self) -> f64 {
        let steps = self.points.windows(2).zip(self.speed.iter().skip(1));
        let moving = steps.filter(|(_, speed)| **speed > 1.0);
        // The sum of nothing would be -0.
        moving
            .map(|(it, _)| distance(it[0], it[1]))
            .fold(0.0, |sum, it| sum + it)
    }

    /// Where it was at a time inside of the recording.
    pub fn at(&self, time: f64) -> Point {
        let next = self.time.partition_point(|it| *it <= time);
        if next == 0 {
            return self.points[0];
        }
        if next == self.time.len() {
            return self.points[next - 1];
        }
        let (from, to) = (self.time[next - 1], self.time[next]);
        between(
            self.points[next - 1],
            self.points[next],
            (time - from) / (to - from),
        )
    }

    /// The times and places from one time to another, with both ends.
    pub fn part(&self, from: f64, to: f64) -> (Vec<f64>, Vec<Point>) {
        let first = self.time.partition_point(|it| *it <= from);
        let last = self.time.partition_point(|it| *it < to).max(first);
        let mut time = Vec::with_capacity(last - first + 2);
        let mut points = Vec::with_capacity(last - first + 2);
        time.push(from);
        points.push(self.at(from));
        time.extend_from_slice(&self.time[first..last]);
        points.extend_from_slice(&self.points[first..last]);
        time.push(to);
        points.push(self.at(to));
        (time, points)
    }
}

/// For recordings that only have positions.
fn speeds(time: &[f64], points: &[Point]) -> Vec<f64> {
    (0..time.len())
        .map(|index| {
            let from = index.saturating_sub(1);
            let to = (index + 1).min(time.len() - 1);
            let elapsed = time[to] - time[from];
            if elapsed > 0.0 {
                distance(points[from], points[to]) / elapsed
            } else {
                0.0
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_goes_both_ways() {
        let frame = Frame::new(46.864, 3.164);
        let point = frame.point(46.873, 3.164);
        assert!(point[0].abs() < 1e-6 && (point[1] - 1000.7).abs() < 1.0);
        let [lat, lon] = frame.place(frame.point(46.87, 3.17));
        assert!((lat - 46.87).abs() < 1e-9 && (lon - 3.17).abs() < 1e-9);
    }
}
