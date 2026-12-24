//! A replay of a game, from the file to laps on the real track.

mod files;

use files::{Car, circuit, replay};
use std::sync::atomic::{AtomicUsize, Ordering};
use studio_engine::geo::distance;
use studio_engine::laps::{Gate, cut};
use studio_engine::{Catalog, Choice, Session, World};

const CARS: [Car; 2] = [
    Car {
        driver: "Me",
        speed: 41.0,
    },
    Car {
        driver: "Ghost",
        speed: 44.0,
    },
];

fn open(track: &str, choice: &Choice, jumps: bool) -> Session {
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let number = COUNT.fetch_add(1, Ordering::Relaxed);
    let name = format!("studio-replay-{}-{number}", std::process::id());
    let folder = std::env::temp_dir().join(name);
    std::fs::create_dir_all(&folder).unwrap();
    let file = replay(track, &circuit(), &CARS, 3, jumps);
    std::fs::write(folder.join("Race.ACREPLAY"), file).unwrap();
    let session = Session::open(&folder, &Catalog::load([]).0, choice);
    std::fs::remove_dir_all(&folder).unwrap();
    session.unwrap()
}

#[test]
fn has_the_laps_of_the_game() {
    let session = open("mugello", &Choice::default(), false);
    let game = session.simulation.as_ref().unwrap();
    assert_eq!(game.cars, ["Me · test_car", "Ghost · test_car"]);
    assert!(game.placed && game.track == "mugello");
    assert_eq!(session.laps.len(), 3);
    let path = session.path().unwrap();
    // Cut at the same place, the laps are as long as the game says.
    let (start, _) = session.laps[0];
    let gate = Gate::new(path.at(start), path.at(start - 0.3), path.at(start + 0.3)).unwrap();
    let found = cut(&path, &gate);
    assert_eq!(found.len(), 3);
    for (lap, (start, end)) in found.iter().zip(&session.laps) {
        assert!((lap.start - start).abs() < 0.005, "{lap:?} {start}");
        assert!((lap.duration() - (end - start)).abs() < 0.005, "{lap:?}");
    }

    let value = |id: &str| session.channel(id).unwrap().values[500];
    for (id, wanted, off) in [
        ("speed", 41.0 * 3.6, 0.2),
        ("rpm", 6000.0, 4.0),
        ("gear", 3.0, 0.0),
        ("throttle", 100.0, 1e-9),
        ("brake_pedal", 20.0, 1e-9),
        ("steering", -30.0, 0.0),
        ("altitude", 12.0, 0.0),
    ] {
        assert!((value(id) - wanted).abs() <= off, "{id}: {}", value(id));
    }
    // It points to where the car goes on the real earth.
    let (from, to) = (path.points[499], path.points[501]);
    let heading = (to[0] - from[0]).atan2(to[1] - from[1]).to_degrees();
    let off = (value("heading") - heading + 540.0).rem_euclid(360.0) - 180.0;
    assert!(off.abs() < 1.5, "{off}");
    let [lat, lon] = [value("latitude"), value("longitude")];
    assert!((lat - 43.997).abs() < 0.02 && (lon - 11.371).abs() < 0.02);
}

#[test]
fn shows_the_car_that_was_chosen() {
    let ghost = Choice {
        car: 1,
        place: None,
    };
    let session = open("mugello", &ghost, false);
    let speed = session.speed().unwrap();
    assert!((speed.values[500] - 44.0 * 3.6).abs() < 0.2);
    let missing = Choice {
        car: 2,
        place: None,
    };
    let name = std::env::temp_dir().join(format!("studio-replay-{}.acreplay", std::process::id()));
    std::fs::write(&name, replay("x", &circuit(), &CARS, 1, false)).unwrap();
    let read = |it: &Choice| studio_engine::foreign::read(&name, &Catalog::load([]).0, it);
    assert!(read(&ghost).is_ok() && read(&missing).is_err());
    std::fs::remove_file(name).unwrap();
}

#[test]
fn a_jump_to_the_pits_is_no_driving() {
    let session = open("mugello", &Choice::default(), true);
    let time = &session.channel("speed").unwrap().time;
    let gaps = time.windows(2).filter(|it| it[1] - it[0] > 3.0).count();
    assert_eq!(gaps, 1);
    let whole = open("mugello", &Choice::default(), false)
        .path()
        .unwrap()
        .length();
    let length = session.path().unwrap().length();
    assert!(length < whole && length > whole - 700.0, "{length} {whole}");
}

#[test]
fn unknown_tracks_can_be_placed_later() {
    let lost = open("some_mod", &Choice::default(), false);
    let game = lost.simulation.as_ref().unwrap();
    assert!(!game.placed);
    assert_eq!(game.world, World::somewhere("some_mod"));
    let place = World {
        lat: 46.0,
        lon: 3.0,
        rotation: 90.0,
    };
    let there = Choice {
        car: 0,
        place: Some(place),
    };
    let found = open("some_mod", &there, false);
    assert!(found.simulation.as_ref().unwrap().placed);
    let path = found.path().unwrap();
    let [lat, lon] = place.place(circuit()[0]);
    let first = path.frame.point(lat, lon);
    let near = path.points.iter().map(|it| distance(*it, first));
    assert!(near.fold(f64::MAX, f64::min) < 2.0);
}
