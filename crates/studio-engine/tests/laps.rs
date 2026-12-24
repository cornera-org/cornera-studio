//! A recording of a simulated ride, against what the logger itself found in it.

use std::path::Path;
use studio_engine::grid::Grid;
use studio_engine::laps::{Gate, Lap, cut, learn};
use studio_engine::{Catalog, Choice, Session, Track, corners};

fn session() -> Session {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/session");
    Session::open(&folder, &Catalog::load([]).0, &Choice::default()).unwrap()
}

/// When each lap began and how long it took, by the logger's own lap timer on
/// these positions.
const LOGGER: [(f64, f64); 3] = [(33.200, 34.216), (67.415, 32.977), (100.393, 33.846)];

fn assert_as_logged(laps: &[Lap]) {
    assert_laps(laps, LOGGER);
}

fn assert_laps(laps: &[Lap], expected: [(f64, f64); 3]) {
    assert_eq!(laps.len(), expected.len());
    for (lap, (start, duration)) in laps.iter().zip(expected) {
        assert!((lap.start - start).abs() < 0.002, "{lap:?}");
        assert!((lap.duration() - duration).abs() < 0.002, "{lap:?}");
    }
}

#[test]
fn finds_the_same_laps() {
    let session = session();
    assert_eq!(session.created, Some(1_798_061_404.0));
    let ids: Vec<&str> = session.channels.iter().map(|it| it.id.as_str()).collect();
    for id in [
        "speed",
        "latitude",
        "heading",
        "rpm",
        "gear",
        "wheel_speed",
        "water_temp",
    ] {
        assert!(ids.contains(&id), "{id} is not in {ids:?}");
    }
    assert!(session.channel("gear").unwrap().step);
    let path = session.path().unwrap();
    assert_as_logged(&cut(&path, &learn(&path).unwrap()));
}

/// The logger was on before this recording begins, and had another finish line.
#[test]
fn times_laps_over_a_given_line() {
    let path = session().path().unwrap();
    let start = 50.407;
    let gate = Gate::new(path.at(start), path.at(start - 0.1), path.at(start + 0.1)).unwrap();
    let laps = cut(&path, &gate);
    assert_laps(
        &laps,
        [(50.407, 32.483), (82.890, 33.538), (116.428, 34.112)],
    );
}

#[test]
fn a_track_brings_the_laps_together() {
    let session = session();
    let path = session.path().unwrap();
    let first = cut(&path, &learn(&path).unwrap())[0];
    let track = Track::from_lap("x".into(), "X".into(), &path, &first).unwrap();
    let line = track.measured().unwrap();
    let path = line.localize(&path);
    let laps = line.laps(&path);
    assert_as_logged(&laps);

    let grids: Vec<Grid> = laps
        .iter()
        .map(|it| Grid::over_distance(&line, &path, it))
        .collect();
    for (grid, lap) in grids.iter().zip(&laps) {
        assert!((grid.time_at(0.0) - lap.start).abs() < 1e-9);
        assert!((grid.time_at(line.length) - lap.end).abs() < 1e-9);
        assert!(grid.time.windows(2).all(|it| it[0] <= it[1]));
        // At the same distance, every lap is at about the same place.
        for place in [0.25, 0.5, 0.75].map(|it| it * line.length) {
            let (a, b) = (path.at(grid.time_at(place)), line.at(place));
            assert!((a[0] - b[0]).hypot(a[1] - b[1]) < 5.0, "{a:?} {b:?}");
        }
        assert!((grid.place_at(grid.time_at(100.0)) - 100.0).abs() < 0.01);
    }

    let speed = session.channel("speed").unwrap();
    let speeds: Vec<Vec<f64>> = grids
        .iter()
        .map(|it| corners::speed_on(it, speed))
        .collect();
    let driven = |index: usize| corners::Driven {
        grid: &grids[index],
        speed: &speeds[index],
    };
    let report = corners::report(&track, line.length, driven(2), driven(0));
    let lost: f64 = report.iter().map(|it| it.lost).sum();
    if !report.is_empty() {
        assert!(
            (lost - (LOGGER[2].1 - LOGGER[0].1)).abs() < 0.005,
            "{report:?}"
        );
    }
    let sectors = corners::sectors(&track, line.length, &grids[1]);
    assert!((sectors.iter().sum::<f64>() - laps[1].duration()).abs() < 1e-9);
}

#[test]
fn a_track_can_begin_elsewhere() {
    let session = session();
    let path = session.path().unwrap();
    let first = cut(&path, &learn(&path).unwrap())[0];
    let mut track = Track::from_lap("x".into(), "X".into(), &path, &first).unwrap();
    let before = track.measured().unwrap();
    track.move_finish(200.0);
    let after = track.measured().unwrap();
    assert!((before.length - after.length).abs() < before.length * 0.01);
    let ([a, b], [c, d]) = (
        before.frame.place(before.at(200.0)),
        after.frame.place(after.at(0.0)),
    );
    assert!((a - c).abs() < 1e-6 && (b - d).abs() < 1e-6);
    assert!(!after.laps(&after.localize(&path)).is_empty());
}
