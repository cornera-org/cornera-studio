//! The whole way from files to a comparison of laps, on the example.

use std::time::Instant;
use studio_engine::corners::{self, Driven};
use studio_engine::grid::Grid;
use studio_engine::laps::{cut, learn};
use studio_engine::{Catalog, Choice, Session, Track, avro, example, stats};

#[test]
fn compares_two_laps() {
    let folder = std::env::temp_dir().join(format!("studio-example-{}", std::process::id()));
    for table in example::session(1.789e9) {
        let stream = folder.join(&table.name);
        std::fs::create_dir_all(&stream).unwrap();
        std::fs::write(stream.join("0.ocf"), avro::write(&table)).unwrap();
    }
    let began = Instant::now();
    let session = Session::open(&folder, &Catalog::load([]).0, &Choice::default()).unwrap();
    println!("open: {:?}, {:.0} s", began.elapsed(), session.end());
    std::fs::remove_dir_all(&folder).unwrap();

    let began = Instant::now();
    let path = session.path().unwrap();
    let laps = cut(&path, &learn(&path).unwrap());
    println!("laps: {:?}", began.elapsed());
    assert!((7..=8).contains(&laps.len()), "{laps:?}");
    let best = laps
        .iter()
        .min_by(|a, b| a.duration().total_cmp(&b.duration()))
        .unwrap();
    let began = Instant::now();
    let track = Track::from_lap("example".into(), "Example".into(), &path, best).unwrap();
    let line = track.measured().unwrap();
    println!("track: {:?}, {:.0} m", began.elapsed(), line.length);
    for corner in &track.corners {
        println!("  {corner:?}");
    }
    assert!((6..=14).contains(&track.corners.len()));
    let path = line.localize(&path);
    let laps = line.laps(&path);
    assert!(laps.len() >= 7);

    let speed = session.channel("speed").unwrap();
    let began = Instant::now();
    let grids: Vec<Grid> = laps
        .iter()
        .map(|it| Grid::over_distance(&line, &path, it))
        .collect();
    println!("grids: {:?} for {} laps", began.elapsed(), laps.len());
    let began = Instant::now();
    let speeds: Vec<Vec<f64>> = grids
        .iter()
        .map(|it| corners::speed_on(it, speed))
        .collect();
    println!("a channel: {:?}", began.elapsed());
    let driven = |index: usize| Driven {
        grid: &grids[index],
        speed: &speeds[index],
    };
    let report = corners::report(&track, line.length, driven(2), driven(4));
    for corner in &report {
        println!("  {corner:?}");
    }
    let lost: f64 = report.iter().map(|it| it.lost).sum();
    assert!((lost - (laps[2].duration() - laps[4].duration())).abs() < 1e-6);

    // The lean angle is worked out from the motion sensor.
    let lean = session.channel("lean").unwrap();
    let lap = laps[4];
    let found = stats::stats(lean, lap.start, lap.end, None).unwrap();
    assert!(
        found.max > 40.0 && found.min < -40.0 && found.max < 60.0,
        "{found:?}"
    );
}
