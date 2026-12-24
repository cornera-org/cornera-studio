//! Where the worlds of games are on earth, so that their laps lie on the real
//! track, next to laps of real vehicles.

use crate::geo::{Point, between, distance};
use crate::track::Line;
use serde::{Deserialize, Serialize};

/// Places in both lines when one is laid over the other.
const COUNT: usize = 256;
/// How much longer or shorter one of them may be.
const TOLERANCE: f64 = 0.06;
/// Two people drive the same track this close to each other nearly everywhere,
/// in metres.
const CLOSE: f64 = 15.0;
/// If it also fits the other way around, such as an oval, nobody knows which
/// way is right.
const CLEAR: f64 = 4.0;

/// The place of a game's origin, and how far its east is turned to the left of
/// the real one, in degrees.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct World {
    pub lat: f64,
    pub lon: f64,
    pub rotation: f64,
}

/// Metres of one degree to the east and to the north. Over some kilometres the
/// shape of the earth matters (WGS 84).
fn metres_per_degree(lat: f64) -> Point {
    const RADIUS: f64 = 6_378_137.0;
    const FLAT: f64 = 0.006_694_379_990_14;
    let lat = lat.to_radians();
    let part = 1.0 - FLAT * lat.sin().powi(2);
    let east = RADIUS / part.sqrt() * lat.cos();
    let north = RADIUS * (1.0 - FLAT) / part.powf(1.5);
    [east.to_radians(), north.to_radians()]
}

fn turn([x, y]: Point, degrees: f64) -> Point {
    let (sin, cos) = degrees.to_radians().sin_cos();
    [cos * x - sin * y, sin * x + cos * y]
}

impl World {
    /// For a track that nobody has placed: somewhere in the South Pacific, far
    /// from every other one. The same name always gets the same place.
    pub fn somewhere(name: &str) -> Self {
        let hash = name.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
        // More than 25 km from one to the next.
        let (row, column) = (hash % 40, hash / 40 % 160);
        Self {
            lat: -60.0 + row as f64 * 0.25,
            lon: -170.0 + column as f64 * 0.5,
            rotation: 0.0,
        }
    }

    /// Latitude and longitude of a place, in metres to the east and north.
    pub fn place(&self, point: Point) -> [f64; 2] {
        let [east, north] = metres_per_degree(self.lat);
        let [x, y] = turn(point, self.rotation);
        [self.lat + y / north, self.lon + x / east]
    }

    /// The other way: metres in the game.
    pub fn point(&self, [lat, lon]: [f64; 2]) -> Point {
        let [east, north] = metres_per_degree(self.lat);
        let point = [(lon - self.lon) * east, (lat - self.lat) * north];
        turn(point, -self.rotation)
    }

    /// In degrees from north, of a movement in the game.
    pub fn heading(&self, movement: Point) -> f64 {
        let [x, y] = turn(movement, self.rotation);
        x.atan2(y).to_degrees().rem_euclid(360.0)
    }

    /// Finds the world in which a lap lies on a track, if it was driven there.
    pub fn matching(lap: &[Point], track: &Line) -> Option<Self> {
        let [lat, lon] = track.frame.place([0.0, 0.0]);
        let earth = Self {
            lat,
            lon,
            rotation: 0.0,
        };
        let line: Vec<Point> = track
            .points
            .iter()
            .map(|it| earth.point(track.frame.place(*it)))
            .collect();
        let (from, driven) = spread(lap)?;
        let (to, length) = spread(&line)?;
        if (driven / length - 1.0).abs() > TOLERANCE {
            return None;
        }
        // Both go around once. Where one begins on the other is not known.
        let fits: Vec<Fit> = (0..COUNT)
            .map(|shift| Fit::of(&from, |index| to[(index + shift) % COUNT]))
            .collect();
        let best = (0..COUNT).min_by(|a, b| fits[*a].off.total_cmp(&fits[*b].off))?;
        let elsewhere = (0..COUNT).filter(|it| {
            let apart = it.abs_diff(best);
            apart.min(COUNT - apart) > COUNT / 10
        });
        let second = elsewhere.map(|it| fits[it].off).fold(f64::MAX, f64::min);
        // Laps do not have the same line, and rarely the same middle.
        let mut fit = fits[best];
        for _ in 0..20 {
            let near: Vec<Point> = from
                .iter()
                .map(|it| nearest(&line, fit.apply(*it)))
                .collect();
            fit = Fit::of(&from, |index| near[index]);
        }
        let mut off: Vec<f64> = from
            .iter()
            .map(|it| fit.apply(*it))
            .map(|it| distance(it, nearest(&line, it)))
            .collect();
        off.sort_by(f64::total_cmp);
        let clear = second > CLEAR * fits[best].off.max(1.0);
        (clear && off[COUNT * 95 / 100] < CLOSE).then(|| {
            let [lat, lon] = earth.place(fit.shift);
            Self {
                lat,
                lon,
                rotation: fit.degrees,
            }
        })
    }
}

/// How to turn and move points onto others.
#[derive(Clone, Copy)]
struct Fit {
    degrees: f64,
    shift: Point,
    /// The usual distance that is left, in metres.
    off: f64,
}

impl Fit {
    fn of(from: &[Point], to: impl Fn(usize) -> Point) -> Self {
        let count = from.len() as f64;
        let middle = |points: &mut dyn Iterator<Item = Point>| {
            let sum = points.fold([0.0, 0.0], |sum, it| [sum[0] + it[0], sum[1] + it[1]]);
            sum.map(|it| it / count)
        };
        let a = middle(&mut from.iter().copied());
        let b = middle(&mut (0..from.len()).map(&to));
        let (mut along, mut across, mut size) = (0.0, 0.0, 0.0);
        for (index, point) in from.iter().enumerate() {
            let p = [point[0] - a[0], point[1] - a[1]];
            let other = to(index);
            let q = [other[0] - b[0], other[1] - b[1]];
            along += p[0] * q[0] + p[1] * q[1];
            across += p[0] * q[1] - p[1] * q[0];
            size += p[0] * p[0] + p[1] * p[1] + q[0] * q[0] + q[1] * q[1];
        }
        let degrees = across.atan2(along).to_degrees();
        let turned = turn(a, degrees);
        Self {
            degrees,
            shift: [b[0] - turned[0], b[1] - turned[1]],
            off: ((size - 2.0 * along.hypot(across)).max(0.0) / count).sqrt(),
        }
    }

    fn apply(&self, point: Point) -> Point {
        let [x, y] = turn(point, self.degrees);
        [x + self.shift[0], y + self.shift[1]]
    }
}

/// Evenly along a closed way, and its length.
fn spread(points: &[Point]) -> Option<(Vec<Point>, f64)> {
    let first = *points.first()?;
    let closed: Vec<Point> = points.iter().copied().chain([first]).collect();
    let mut along = vec![0.0];
    for step in closed.windows(2) {
        along.push(along[along.len() - 1] + distance(step[0], step[1]));
    }
    let length = along[along.len() - 1];
    let even = (0..COUNT).map(|index| {
        let place = length * index as f64 / COUNT as f64;
        let next = along
            .partition_point(|it| *it <= place)
            .min(closed.len() - 1);
        let part = (place - along[next - 1]) / (along[next] - along[next - 1]);
        between(closed[next - 1], closed[next], part)
    });
    (length > 100.0).then(|| (even.collect(), length))
}

fn nearest(line: &[Point], point: Point) -> Point {
    let on = line.windows(2).map(|it| {
        let (dx, dy) = (it[1][0] - it[0][0], it[1][1] - it[0][1]);
        let size = dx * dx + dy * dy;
        let part = ((point[0] - it[0][0]) * dx + (point[1] - it[0][1]) * dy) / size.max(1e-9);
        between(it[0], it[1], part.clamp(0.0, 1.0))
    });
    on.min_by(|a, b| distance(*a, point).total_cmp(&distance(*b, point)))
        .unwrap_or(point)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Track;
    use std::f64::consts::TAU;

    /// A circuit with a wobbly shape, driven some metres beside its middle.
    fn shape(beside: f64, wobble: f64) -> Vec<Point> {
        let around = (0..500).map(|it| TAU * f64::from(it) / 500.0);
        around
            .map(|it| {
                let far = 500.0 + wobble * ((2.0 * it).sin() + (3.0 * it + 1.0).cos()) + beside;
                [1.4 * far * it.cos(), far * it.sin()]
            })
            .collect()
    }

    fn track(points: &[Point]) -> Line {
        let world = World {
            lat: 44.0,
            lon: 11.0,
            rotation: 0.0,
        };
        let track = Track {
            id: "x".into(),
            line: points.iter().map(|it| world.place(*it)).collect(),
            ..Track::default()
        };
        track.measured().unwrap()
    }

    #[test]
    fn goes_both_ways() {
        let world = World {
            lat: 44.0,
            lon: 11.0,
            rotation: -114.0,
        };
        let point = world.point(world.place([1200.0, -300.0]));
        assert!(distance(point, [1200.0, -300.0]) < 1e-6);
        let north = World {
            rotation: 90.0,
            ..world
        };
        // Its east is the real north.
        assert!(north.place([1000.0, 0.0])[0] > 44.008);
        assert!(north.heading([1.0, 0.0]).abs() < 1e-9);
    }

    #[test]
    fn finds_the_track_of_a_lap() {
        let real = track(&shape(0.0, 90.0));
        let wanted = World {
            lat: 44.003,
            lon: 10.996,
            rotation: 73.0,
        };
        // Another beginning, and another line.
        let mut lap: Vec<Point> = shape(3.0, 90.0);
        lap.rotate_left(170);
        let home = World {
            lat: 44.0,
            lon: 11.0,
            rotation: 0.0,
        };
        let lap: Vec<Point> = lap.iter().map(|it| wanted.point(home.place(*it))).collect();
        let found = World::matching(&lap, &real).unwrap();
        assert!((found.rotation - 73.0).abs() < 0.5, "{found:?}");
        for point in &lap {
            let [a, b] = [found, wanted].map(|it| home.point(it.place(*point)));
            assert!(distance(a, b) < 4.0);
        }
        // Another circuit of the same length, and one that fits twice.
        assert_eq!(World::matching(&lap, &track(&shape(20.0, -60.0))), None);
        assert_eq!(
            World::matching(&shape(0.0, 0.0), &track(&shape(0.0, 0.0))),
            None
        );
    }

    #[test]
    fn unknown_ones_are_far_apart() {
        let [a, b] = ["ring", "ring_2"].map(World::somewhere);
        assert_eq!(a, World::somewhere("ring"));
        assert!(distance([0.0, 0.0], a.point([b.lat, b.lon])) > 20_000.0);
    }
}
