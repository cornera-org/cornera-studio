//! The service as the window uses it: requests in, replies and events out.

mod common;
#[path = "../../studio-engine/tests/files/mod.rs"]
mod files;

use common::{Studio, part};
use files::{Car, circuit, replay};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use studio_service::{Error, Event, Reply, Service};

impl Studio {
    fn example(&self) -> String {
        let id = self.json(&json!({ "do": "add_example" }));
        id.as_str().unwrap().to_owned()
    }

    /// Imports one file, and returns its session.
    fn import(&self, name: &str, file: &[u8]) -> String {
        let path = self.path.join(name);
        std::fs::write(&path, file).unwrap();
        let imported = self.json(&json!({ "do": "import", "paths": [path] }));
        let id = imported["added"][0].as_str();
        id.unwrap_or_else(|| panic!("{imported}")).to_owned()
    }

    fn session(&self, id: &str) -> Value {
        let start = self.json(&json!({ "do": "start" }));
        let sessions = start["sessions"].as_array().unwrap();
        sessions.iter().find(|it| it["id"] == id).unwrap().clone()
    }

    fn tracks(&self) -> Vec<Value> {
        let start = self.json(&json!({ "do": "start" }));
        start["tracks"].as_array().unwrap().clone()
    }

    /// The step of the grid, and the lines.
    fn series(
        &self,
        id: &str,
        lap: u32,
        axis: &str,
        channels: &[&str],
    ) -> (f64, Vec<Option<Vec<f32>>>) {
        let part = json!({ "lap": lap, "axis": axis, "range": null });
        let request = json!({ "do": "series", "id": id, "part": part, "channels": channels });
        let Ok(Reply::Bytes(bytes)) = self.ask(&request) else {
            panic!("no bytes")
        };
        let whole = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        let step = f64::from_le_bytes(bytes[..8].try_into().unwrap());
        let (points, count) = (whole(8) as usize, whole(12) as usize);
        assert_eq!(count, channels.len());
        let mut at = 16 + 4 * count;
        let lines = (0..count).map(|index| {
            (whole(16 + 4 * index) == 1).then(|| {
                let line = bytes[at..at + 4 * points].chunks(4);
                at += 4 * points;
                line.map(|it| f32::from_le_bytes(it.try_into().unwrap()))
                    .collect()
            })
        });
        let lines: Vec<_> = lines.collect();
        assert_eq!(at, bytes.len());
        (step, lines)
    }
}

fn top(line: &Option<Vec<f32>>) -> f32 {
    line.as_ref()
        .unwrap()
        .iter()
        .copied()
        .fold(f32::MIN, f32::max)
}

#[test]
fn from_a_recording_to_a_comparison() {
    let studio = Studio::new();
    let id = studio.example();
    let start = studio.json(&json!({ "do": "start" }));
    let session = &start["sessions"][0];
    assert_eq!(
        (session["id"].as_str(), session["name"].as_str()),
        (Some(id.as_str()), Some("Example"))
    );
    assert_eq!(session["laps"].as_array().unwrap().len(), 8);
    // It lies where a real circuit is.
    let track = &start["tracks"][0];
    assert_eq!(session["track"], track["id"]);
    assert!(
        track["name"].as_str().unwrap().contains("Magny-Cours"),
        "{}",
        track["name"]
    );

    let detail = studio.json(&json!({ "do": "open", "id": id }));
    assert_eq!(detail["mistakes"], json!([]));
    let channels: Vec<&str> = detail["channels"]
        .as_array()
        .unwrap()
        .iter()
        .map(|it| it["id"].as_str().unwrap())
        .collect();
    for wanted in ["speed", "rpm", "lean", "math.long_g", "math.corner_radius"] {
        assert!(channels.contains(&wanted), "{wanted} in {channels:?}");
    }
    let lap = &detail["laps"][3];
    let took = lap["end"].as_f64().unwrap() - lap["start"].as_f64().unwrap();
    let sectors: f64 = lap["sectors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|it| it.as_f64().unwrap())
        .sum();
    assert!((took - sectors).abs() < 1e-6);

    let channels = [
        "speed",
        "lap.time",
        "nothing",
        "lap.x",
        "math.lat_g",
        "=speed > 200 km/h",
    ];
    let (step, lines) = studio.series(&id, 4, "distance", &channels);
    assert!((0.2..=0.25).contains(&step));
    assert!(
        (200.0..300.0).contains(&top(&lines[0])),
        "{}",
        top(&lines[0])
    );
    assert!((f64::from(top(&lines[1])) - took).abs() < 1e-3);
    assert!(lines[2].is_none());
    assert!((0.9..1.8).contains(&top(&lines[4])), "{}", top(&lines[4]));
    assert!((top(&lines[5]) - 1.0).abs() < f32::EPSILON);
    // The whole session only goes over time.
    let (_, lines) = studio.series(&id, 0, "time", &["speed"]);
    assert!(lines[0].as_ref().unwrap().len() > 50_000);

    let stats = studio.json(&json!({
        "do": "stats", "id": id, "channels": ["speed", "nothing"], "condition": "speed > 100 km/h",
        "parts": [{ "lap": 4, "axis": "distance", "range": null },
                  { "lap": 4, "axis": "distance", "range": [100, 500] }],
    }));
    assert!(stats[0][0]["min"].as_f64().unwrap() > 100.0 && stats[0][1].is_null());
    assert!(stats[1][0]["max"].as_f64().unwrap() < stats[0][0]["max"].as_f64().unwrap());

    let report = studio.json(&json!({
        "do": "corners", "id": id, "lap": 2, "other": id, "reference": 5,
    }));
    assert_eq!(
        report.as_array().unwrap().len(),
        detail["track"]["corners"].as_array().unwrap().len()
    );
}

#[test]
fn formulas_units_and_vehicles() {
    let studio = Studio::new();
    let id = studio.example();
    let check = |text: &str| {
        studio.ask(&json!({ "do": "check_formula", "id": id, "name": "x", "text": text }))
    };
    assert!(check("speed * 2").is_ok());
    assert!(matches!(check("speed * mass"), Err(Error::Formula(_))));
    studio.json(&json!({ "do": "save_vehicle", "vehicle": {
        "id": "bike", "name": "Bike", "constants": [{ "name": "mass", "value": 180, "unit": "kg" }],
    } }));
    studio.json(&json!({
        "do": "save_session", "id": id, "name": "Morning", "notes": "", "vehicle": "bike",
    }));
    assert!(check("speed * mass").is_ok());

    // Two that need each other do not go around forever.
    let formula = |name: &str, text: &str| json!({ "name": name, "text": text });
    studio.json(&json!({ "do": "save_maths", "formulas": [
        formula("a", "b + 1"), formula("b", "a + 1"), formula("force", "mass * long in kN"),
        formula("long", "derivative(speed)"),
    ] }));
    let detail = studio.json(&json!({ "do": "open", "id": id }));
    assert_eq!(
        detail["mistakes"].as_array().unwrap().len(),
        2,
        "{}",
        detail["mistakes"]
    );
    let unit = |detail: &Value, id: &str| {
        let channels = detail["channels"].as_array().unwrap();
        channels.iter().find(|it| it["id"] == id).unwrap()["unit"].clone()
    };
    assert_eq!(unit(&detail, "math.force"), "kN");

    let before = top(&studio.series(&id, 1, "time", &["speed"]).1[0]);
    studio.json(&json!({ "do": "save_style", "id": "speed", "style": { "unit": "mph" } }));
    let detail = studio.json(&json!({ "do": "open", "id": id }));
    assert_eq!(unit(&detail, "speed"), "mph");
    let after = top(&studio.series(&id, 1, "time", &["speed"]).1[0]);
    assert!((before / after - 1.609_344).abs() < 1e-3);
}

#[test]
fn archives_go_around() {
    let studio = Studio::new();
    let id = studio.example();
    studio.json(&json!({
        "do": "save_session", "id": id, "name": "Morning", "notes": "Wet", "vehicle": null,
    }));
    let archive = studio.path.join("sessions.zip");
    studio.json(&json!({ "do": "export_sessions", "ids": [id], "path": archive }));
    let again = studio.json(&json!({ "do": "import", "paths": [archive] }));
    assert_eq!(again["known"], json!([id]));

    let other = Studio::new();
    let imported = other.json(&json!({ "do": "import", "paths": [archive, "/nothing.csv"] }));
    assert_eq!(imported["added"], json!([id]));
    assert_eq!(imported["failed"][0][0], "nothing.csv");
    assert_eq!(imported["failed"][0][1]["kind"], "file");
    let session = &other.json(&json!({ "do": "start" }))["sessions"][0];
    assert_eq!(
        (&session["name"], &session["notes"]),
        (&json!("Morning"), &json!("Wet"))
    );
    assert_eq!(session["laps"].as_array().unwrap().len(), 8);

    // And as a table for other programs, which this one reads, too.
    let table = studio.path.join("lap.csv");
    let columns = [
        ["speed", "Speed"],
        ["latitude", "Latitude"],
        ["longitude", "Longitude"],
        ["rpm", "RPM"],
    ];
    studio.json(
        &json!({ "do": "export_csv", "id": id, "lap": 0, "channels": columns, "path": table }),
    );
    let imported = other.json(&json!({ "do": "import", "paths": [table] }));
    let id = &imported["added"][0];
    let start = other.json(&json!({ "do": "start" }));
    let sessions = start["sessions"].as_array().unwrap();
    let session = sessions.iter().find(|it| it["id"] == *id).unwrap();
    assert_eq!(
        (
            session["name"].as_str(),
            session["laps"].as_array().unwrap().len()
        ),
        (Some("lap"), 8)
    );
    assert_eq!(start["tracks"].as_array().unwrap().len(), 1);

    other.json(&json!({ "do": "delete_sessions", "ids": [id] }));
    assert!(matches!(
        other.ask(&json!({ "do": "open", "id": id })),
        Err(Error::NotFound)
    ));
}

#[test]
fn a_moved_finish_line_makes_other_laps() {
    let studio = Studio::new();
    let id = studio.example();
    let open = || studio.json(&json!({ "do": "open", "id": id }));
    let before = open();
    let track = &before["track"];
    studio.json(&json!({ "do": "move_finish", "id": track["id"], "metres": 500 }));
    let after = open();
    let start = |detail: &Value| detail["laps"][1]["start"].as_f64().unwrap();
    assert!(start(&after) > start(&before) + 5.0);
    let events = studio.events.lock().unwrap();
    assert!(events.iter().any(|it| matches!(it, Event::Sessions { .. })));
}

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

/// Around the line at some place on earth, as a logger writes it.
fn logged(line: &[[f64; 2]], [lat, lon]: [f64; 2], turned: bool) -> Vec<u8> {
    let mut text = String::from("time (s),latitude (°),longitude (°)\n");
    for index in 0..line.len() * 3 + 50 {
        let [x, y] = line[index % line.len()];
        let [x, y] = if turned { [-y, x] } else { [x, y] };
        let lat = lat + y / 111_320.0;
        let lon = lon + x / (111_320.0 * lat.to_radians().cos());
        text += &format!("{},{lat:.7},{lon:.7}\n", index as f64 * 0.1);
    }
    text.into_bytes()
}

#[test]
fn a_replay_lies_on_the_real_track() {
    let studio = Studio::new();
    let id = studio.import(
        "Race.acreplay",
        &replay("mugello", &circuit(), &CARS, 4, false),
    );
    let session = studio.session(&id);
    assert_eq!(session["simulated"], true);
    assert_eq!(session["name"], "Race");
    assert_eq!(
        session["cars"],
        json!(["Me · test_car", "Ghost · test_car"])
    );
    assert_eq!(session["laps"].as_array().unwrap().len(), 4);
    let track = &studio.tracks()[0];
    assert!(
        track["name"].as_str().unwrap().contains("Mugello"),
        "{track}"
    );
    assert_eq!(track["simulated"], true);
    assert_eq!(session["track"], track["id"]);

    // Another car of the same file is a session of its own.
    let add = |id: &str, car: usize| studio.ask(&json!({ "do": "add_car", "id": id, "car": car }));
    let other = studio.json(&json!({ "do": "add_car", "id": id, "car": 1 }));
    let other = other.as_str().unwrap();
    let ghost = studio.session(other);
    assert_eq!(
        (&ghost["name"], &ghost["car"]),
        (&json!("Ghost · test_car"), &json!(1))
    );
    assert_eq!(ghost["track"], session["track"]);
    let took = |it: &Value| it["laps"][1].as_f64().unwrap();
    assert!((took(&session) / took(&ghost) - 44.0 / 41.0).abs() < 1e-3);
    // From there back to the first one, and never twice.
    for (from, car, to) in [(other, 0, id.as_str()), (&id, 1, other), (other, 1, other)] {
        assert!(matches!(add(from, car), Ok(Reply::Json(it)) if it == format!("\"{to}\"")));
    }
    assert!(matches!(add(&id, 2), Err(Error::NotFound)));

    // It stays when the first one goes, also to another computer.
    studio.json(&json!({ "do": "delete_sessions", "ids": [id] }));
    let archive = studio.path.join("ghost.zip");
    studio.json(&json!({ "do": "export_sessions", "ids": [other], "path": archive }));
    let there = Studio::new();
    there.json(&json!({ "do": "import", "paths": [archive] }));
    assert_eq!(there.session(other)["laps"], ghost["laps"]);
}

#[test]
fn a_track_that_only_a_game_knows_is_found_later() {
    let studio = Studio::new();
    let game = studio.import(
        "mod.acreplay",
        &replay("some_mod", &circuit(), &CARS, 3, false),
    );
    let before = studio.session(&game);
    assert_eq!(studio.tracks()[0]["name"], "some_mod");
    // Nowhere near.
    let place = || {
        let detail = studio.json(&json!({ "do": "open", "id": game }));
        detail["origin"].clone()
    };
    assert!(place()[0].as_f64().unwrap() < -49.0);

    // Somebody drives there, and the real track takes its place.
    let real = studio.import("real.csv", &logged(&circuit(), [30.0, 60.0], true));
    let tracks = studio.tracks();
    assert_eq!(tracks.len(), 1, "{tracks:?}");
    assert_eq!(tracks[0]["simulated"], false);
    let (after, real) = (studio.session(&game), studio.session(&real));
    assert_eq!(
        (&after["simulated"], &real["simulated"]),
        (&json!(true), &json!(false))
    );
    assert_eq!(after["track"], real["track"]);
    assert_ne!(after["track"], before["track"]);
    assert_eq!(after["laps"].as_array().unwrap().len(), 3);
    assert!((place()[0].as_f64().unwrap() - 30.0).abs() < 0.1);

    // The next replay finds it at once.
    let next = studio.import(
        "next.acreplay",
        &replay("some_mod", &circuit(), &CARS, 4, false),
    );
    assert_eq!(studio.session(&next)["track"], real["track"]);
    assert_eq!(studio.tracks().len(), 1);
}

#[test]
fn refuses_nonsense() {
    let studio = Studio::new();
    assert!(matches!(
        studio.ask(&json!({ "do": "dance" })),
        Err(Error::Request(_))
    ));
    let workbook = json!({ "do": "save_workbook", "id": "../x", "workbook": {} });
    assert!(studio.ask(&workbook).is_err());
}

/// Images from a server of the test. Returns its address and how often it was
/// asked.
fn image_server() -> (String, Arc<AtomicUsize>) {
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let address = server.server_addr().to_string();
    let asked = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&asked);
    std::thread::spawn(move || {
        for request in server.incoming_requests() {
            count.fetch_add(1, Ordering::Relaxed);
            // An empty image has few bytes.
            let size = if request.url().starts_with("/empty") {
                900
            } else {
                9000
            };
            let kind = tiny_http::Header::from_bytes("Content-Type", "image/jpeg").unwrap();
            let status = if request.url().contains("wrong") {
                404
            } else {
                200
            };
            let answer = tiny_http::Response::from_data(vec![7; size])
                .with_status_code(status)
                .with_header(kind);
            let _ = request.respond(answer);
        }
    });
    (address, asked)
}

#[test]
fn gets_images_for_maps_once() {
    let (address, asked) = image_server();
    let studio = Studio::new();
    let source = |id: &str, rest: &str| {
        json!({
            "id": id, "name": id, "credit": id, "finest": 19, "keep": id == "good",
            "url": format!("http://{address}/{id}/{{z}}/{{x}}/{{y}}{rest}"),
            "area": [10.0, 10.0, 20.0, 20.0],
        })
    };
    // The last one is asked first.
    let sources = [
        source("good", ""),
        source("keyed", "?key={key}"),
        source("empty", ""),
        source("wrong", ""),
    ];
    let catalog = json!({ "imagery": sources });
    let file = studio.path.join("data/catalog/images.json");
    std::fs::write(file, catalog.to_string()).unwrap();
    let service = Service::open(studio.path.join("data"), |_| {}).unwrap();
    let ask = |request: Value| service.call(&request.to_string());

    let find = json!({ "do": "find_imagery", "lat": 15.0, "lon": 15.0 });
    let found = |reply| match reply {
        Ok(Reply::Json(text)) => serde_json::from_str::<Value>(&text).unwrap()["id"].clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(found(ask(find.clone())), "good");
    let before = asked.load(Ordering::Relaxed);
    let square = json!({ "z": 18, "x": 1, "y": 2 });
    let image = json!({ "do": "image", "source": "good", "square": square });
    for _ in 0..3 {
        assert!(matches!(ask(image.clone()), Ok(Reply::Bytes(it)) if it.len() == 9000));
    }
    assert_eq!(asked.load(Ordering::Relaxed), before + 1);
    let wrong = json!({ "do": "image", "source": "wrong", "square": square });
    assert!(matches!(ask(wrong), Err(Error::NotFound)));

    let key = json!({ "do": "save_key", "source": "keyed", "key": " secret " });
    assert!(matches!(ask(key), Ok(Reply::Json(it)) if it == r#"["keyed"]"#));
    assert_eq!(found(ask(find)), "keyed");
}

/// A file as loggers send it, except that it is not made smaller.
fn packed(file: &[u8]) -> Vec<u8> {
    let mut content = b"MAKO\x01".to_vec();
    for piece in file.chunks(100) {
        content.extend([0, u8::try_from(piece.len()).unwrap()]);
        content.extend(piece);
    }
    let sum = file.iter().fold(!0_u64, |sum, byte| {
        (0..8).fold(sum ^ u64::from(*byte), |it, _| {
            (it >> 1)
                ^ if it & 1 == 1 {
                    0xc96c_5795_d787_0f42
                } else {
                    0
                }
        })
    });
    content.push(2);
    content.extend((!sum).to_be_bytes());
    // Zstandard with a window of a megabyte.
    let mut frame = vec![0x28, 0xb5, 0x2f, 0xfd, 0, 0x50];
    for block in content.chunks(100_000) {
        frame.extend(&u32::try_from(block.len() << 3).unwrap().to_le_bytes()[..3]);
        frame.extend(block);
    }
    frame.extend([1, 0, 0]);
    frame
}

#[test]
fn devices_send_their_recordings() {
    let studio = Studio::new();
    let start = studio.json(&json!({ "do": "start" }));
    assert_eq!(start["receiver"]["on"], false);
    let receiver = studio.json(&json!({ "do": "receive", "on": true }));
    assert_eq!(
        (&receiver["on"], &receiver["problem"]),
        (&json!(true), &Value::Null)
    );
    let key = part(&receiver, "k");

    let http = reqwest::blocking::Client::builder().danger_accept_invalid_certs(true);
    let http = http.no_proxy().build().unwrap();
    let files: Vec<_> = studio_engine::example::session(1_700_000_000.0)
        .iter()
        .map(|it| (format!("{}/0.ocf", it.name), studio_engine::avro::write(it)))
        .collect();
    let about: Vec<Value> = files
        .iter()
        .map(|(path, file)| json!({ "path": path, "size": file.len() }))
        .collect();
    let question = json!({
        "unit": { "id": "Logger-1" },
        "session": { "id": 7, "created": 1_700_000_000, "name": "Morning", "active": false },
        "files": about,
    });
    let root = format!("https://127.0.0.1:{}", receiver["port"]);
    let missing = || {
        let request = http
            .post(format!("{root}/upload/v1/session"))
            .json(&question);
        let answer: Value = request.bearer_auth(&key).send().unwrap().json().unwrap();
        answer["files"].as_array().unwrap().clone()
    };
    let wanted = missing();
    assert_eq!(wanted.len(), files.len());
    for wanted in &wanted {
        let (_, file) = files.iter().find(|it| wanted["path"] == it.0).unwrap();
        let request = http.put(format!("{root}{}", wanted["url"].as_str().unwrap()));
        let answer = request.bearer_auth(&key).body(packed(file)).send().unwrap();
        assert_eq!(answer.status(), 200);
    }
    assert!(missing().is_empty());

    let start = studio.json(&json!({ "do": "start" }));
    let session = &start["sessions"][0];
    assert_eq!(
        (&session["name"], &session["device"]),
        (&json!("Morning"), &json!("Logger-1"))
    );
    assert_eq!(session["laps"].as_array().unwrap().len(), 8);
    assert_eq!(start["receiver"]["device"], "Logger-1");
    let sessions = |it: &Event| matches!(it, Event::Sessions { .. }).then_some(());
    let receiver = |it: &Event| matches!(it, Event::Receiver { .. }).then_some(());
    assert!(studio.heard(sessions).is_some());
    assert!(studio.heard(receiver).is_some());

    // One that was deleted here does not come back.
    studio.json(&json!({ "do": "delete_sessions", "ids": [session["id"]] }));
    assert!(missing().is_empty());
    let start = studio.json(&json!({ "do": "start" }));
    assert_eq!(start["sessions"], json!([]));

    let receiver = studio.json(&json!({ "do": "receive", "on": false }));
    assert_eq!(
        (&receiver["on"], &receiver["link"]),
        (&json!(false), &Value::Null)
    );
    assert!(http.get(&root).send().is_err(), "it still answers");
}

#[test]
fn finds_sessions_that_are_probably_twice() {
    let studio = Studio::new();
    let import = |name: &str, file: &[u8]| {
        let path = studio.path.join(name);
        std::fs::write(&path, file).unwrap();
        studio.json(&json!({ "do": "import", "paths": [path] }))
    };
    let whole = logged(&circuit(), [30.0, 60.0], true);
    let first = import("first.csv", &whole);
    assert_eq!(first["alike"], json!([]), "{first}");
    let laps = studio.session(first["added"][0].as_str().unwrap())["laps"].clone();
    assert!(laps.as_array().unwrap().len() >= 3, "{laps}");

    // The same file is known, and under another name it is alike.
    assert_eq!(import("first.csv", &whole)["alike"], json!([]));
    let renamed = import("renamed.csv", &whole);
    assert_eq!(renamed["alike"], renamed["added"], "{renamed}");
    assert_eq!(renamed["added"].as_array().unwrap().len(), 1);
    // One that goes on for less long after the last lap.
    let end = whole.len() - whole.len() / 100;
    let end = end + whole[end..].iter().position(|it| *it == b'\n').unwrap() + 1;
    let shorter = import("shorter.csv", &whole[..end]);
    assert_eq!(shorter["alike"], shorter["added"], "{shorter}");

    // The same times at another place are another drive.
    let elsewhere = import("elsewhere.csv", &logged(&circuit(), [40.0, 60.0], true));
    assert_eq!(elsewhere["alike"], json!([]), "{elsewhere}");
}

#[test]
fn imports_the_archives_in_a_folder() {
    use std::io::Write;

    fn pack(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, content) in files {
            let options = zip::write::SimpleFileOptions::default();
            zip.start_file(*name, options).unwrap();
            zip.write_all(content).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    let [first, second, third] =
        [10.0, 20.0, 30.0].map(|lat| logged(&circuit(), [lat, 60.0], true));
    let folder = [
        ("a.zip", pack(&[("a.csv", &first)])),
        ("broken.zip", b"not one".to_vec()),
        ("more/b.zip", pack(&[("in/b.csv", &second)])),
        ("other.zip", pack(&[("photo.jpg", b"")])),
        ("photo.jpg", Vec::new()),
        (
            "shared.zip",
            pack(&[("c.zip", &pack(&[("c.csv", &third)]))]),
        ),
    ];
    let studio = Studio::new();
    let sessions = studio.path.join("sessions");
    std::fs::create_dir_all(sessions.join("more")).unwrap();
    for (name, content) in &folder {
        std::fs::write(sessions.join(name), content).unwrap();
    }

    let import = |path| studio.json(&json!({ "do": "import", "paths": [path] }));
    let imported = import(&sessions);
    assert_eq!(imported["added"].as_array().unwrap().len(), 3, "{imported}");
    let failed = imported["failed"].as_array().unwrap();
    assert_eq!(failed.len(), 1, "{imported}");
    assert_eq!(failed[0][0], "broken.zip");
    assert_eq!(import(&sessions)["known"].as_array().unwrap().len(), 3);

    std::fs::remove_file(sessions.join("more/b.zip")).unwrap();
    let nothing = import(&sessions.join("more"));
    assert_eq!(nothing["failed"][0][0], "more", "{nothing}");
}

#[test]
fn imports_an_alfano_archive() {
    use std::io::Write;

    let line = circuit();
    let [lat0, lon0] = [31.5, 58.5];
    let step_s = 0.1;
    let laps = 3usize;
    let n = line.len();
    let lap_ms = (n as f64 * step_s * 1000.0).round() as u32;

    let studio = Studio::new();
    let archive = {
        let path = studio.path.join("alfano_test.zip");
        let file = std::fs::File::create(&path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default();

        let mut sn = String::from(
            "14-10-2026,10:53,04,1234,*P* TEST  CIRCUIT,DRIVER,00,',30,'',00,ALFANO 6,END,1,0, ,\
             no delete partiel,,10,NOT USED,FREE,14-10-2026,10:53,*P* TEST  CIRCUIT,DRIVER,NOT USED,NOT USED\n\
             lap,time lap,time partiel 1\n",
        );
        let out_n = 20usize;
        let out_ms = (out_n as f64 * step_s * 1000.0).round() as u32;
        sn += &format!("1,{out_ms},{out_ms}\n");
        for lap in 2..=laps + 1 {
            sn += &format!("{lap},{lap_ms},{lap_ms}\n");
        }
        zip.start_file("SN1234_TEST.csv", opts).unwrap();
        zip.write_all(sn.as_bytes()).unwrap();

        let header = "Partiel,RPM,Speed GPS,T1,T2,Gf. X,Gf. Y,Orientation,Gear,Speed rear,\
                      RPM 1 20Hz,RPM 2 50Hz,RPM 3 50Hz,RPM 4 50Hz,RPM 5 50Hz,Lat.,Lon.,Altitude\n";
        // Where laps meet, the logger puts a point to the side of the track.
        let write_row = |csv: &mut String, idx: usize| {
            let [x, y] = line[idx % n];
            let side = if idx.is_multiple_of(n) { 12.0 } else { 0.0 };
            let [nx, ny] = line[(idx + 1) % n];
            let (aside_x, aside_y) = (side * (ny - y), side * (x - nx));
            let step = (nx - x).hypot(ny - y);
            let lat = lat0 + (y + aside_y / step) / 111_320.0;
            let lon = lon0 + (x + aside_x / step) / (111_320.0 * lat.to_radians().cos());
            let speed_kmh = ((nx - x).hypot(ny - y) / step_s * 3.6).max(50.0);
            let way = (nx - x).atan2(ny - y);
            let hdg = way.to_degrees().rem_euclid(360.0);
            let rpm = 9000 + (idx * 25) % 4000;
            *csv += &format!(
                "1,{rpm},{:.0},420,0,1020,980,{:.0},0,0,{},{},{},{},{},{:.0},{:.0},510\n",
                speed_kmh * 10.0,
                hdg * 100.0,
                rpm + 5,
                rpm + 10,
                rpm + 15,
                rpm + 20,
                rpm + 25,
                lat * 1e6,
                lon * 1e6
            );
        };

        // LAP_1: short out-lap ending at the finish line.
        let mut out_csv = String::from(header);
        for idx in (n - out_n)..=n {
            write_row(&mut out_csv, idx);
        }
        zip.start_file("LAP_1_TEST.csv", opts).unwrap();
        zip.write_all(out_csv.as_bytes()).unwrap();

        // LAP_2..=4: three full flying laps.
        for lap in 2..=laps + 1 {
            let mut csv = String::from(header);
            for idx in 0..=n {
                write_row(&mut csv, idx);
            }
            zip.start_file(format!("LAP_{lap}_TEST.csv"), opts).unwrap();
            zip.write_all(csv.as_bytes()).unwrap();
        }

        // LAP_5: untimed in-lap after the last crossing.
        let mut in_csv = String::from(header);
        for idx in 0..=15 {
            write_row(&mut in_csv, idx);
        }
        zip.start_file(format!("LAP_{}_TEST.csv", laps + 2), opts)
            .unwrap();
        zip.write_all(in_csv.as_bytes()).unwrap();
        zip.finish().unwrap();
        std::fs::read(&path).unwrap()
    };

    let id = studio.import("alfano_test.zip", &archive);
    let start = studio.json(&json!({ "do": "start" }));
    assert_eq!(start["sessions"].as_array().unwrap().len(), 1);
    let session = studio.session(&id);
    assert_eq!(session["name"], "DRIVER · FREE");
    assert_eq!(session["simulated"], false);
    assert_eq!(session["laps"].as_array().unwrap().len(), laps);
    assert_eq!(session["created"], 1_791_975_180.0); // 10:53, wherever that was.
    assert_eq!(session["local_time"], true);

    let track = &studio.tracks()[0];
    assert_eq!(track["name"], "TEST CIRCUIT");
    assert_eq!(track["simulated"], false);
    assert_eq!(session["track"], track["id"]);

    let detail = studio.json(&json!({ "do": "open", "id": id }));
    let channels: Vec<&Value> = detail["channels"].as_array().unwrap().iter().collect();
    let ids: Vec<&str> = channels
        .iter()
        .map(|it| it["id"].as_str().unwrap())
        .collect();
    for wanted in [
        "speed",
        "rpm",
        "temp_1",
        "accel_x",
        "accel_y",
        "heading",
        "altitude",
        "math.long_g",
        "math.lat_g",
    ] {
        assert!(ids.contains(&wanted), "{wanted} in {ids:?}");
    }
    for dropped in ["temp_2", "gear", "wheel_speed"] {
        assert!(!ids.contains(&dropped), "unexpected {dropped} in {ids:?}");
    }
    let rpm = channels.iter().find(|it| it["id"] == "rpm").unwrap();
    assert!((rpm["rate"].as_f64().unwrap() - 50.0).abs() < 2.0, "{rpm}");

    let (_, lines) = studio.series(&id, 1, "distance", &["speed", "temp_1", "accel_x"]);
    assert!(top(&lines[0]) > 50.0);
    assert!((top(&lines[1]) - 42.0).abs() < 0.1);
    assert!((top(&lines[2]) - 0.20).abs() < 0.01);

    // Export and re-import round-trip.
    let exported = studio.path.join("roundtrip.zip");
    studio.json(&json!({ "do": "export_sessions", "ids": [id], "path": exported }));
    let other = Studio::new();
    let imported = other.json(&json!({ "do": "import", "paths": [exported] }));
    assert_eq!(imported["added"], json!([id]));
    assert_eq!(other.session(&id)["laps"], session["laps"]);
}

#[test]
fn imports_an_ada_excel_csv() {
    let csv = "\
Lap;Time Lap;Strip;Time Strip;Absolute Time;Time;Distance;RPM;Speed GPS;T1;T2;Gf. X;Gf. Y;Orientation;Speed rear;Lat.;Lon.;Altitude;UTC time : 144141.00
1;0.04;1;0.02;0;0;0;4,120;52.6;42.5;0;0.02;-0.19;17,082;0;52.3017693;-106.6489868;515;
;;;;0.01;0.01;0.15;4,173;52.7;42.6;0;0.02;-0.18;17,090.4;0;52.3017693;-106.6489868;515;
;;;;0.02;0.02;0.29;4,231;52.7;42.7;0;0.02;-0.18;17,098.8;0;52.3017693;-106.6489868;515;
;;;;0.03;0.03;0.44;4,228;52.8;42.8;0;0.01;-0.17;17,099;0;52.3017693;-106.6489868;515;
2;0.03;1;0.01;0.04;0;0;4,586;56.7;43.0;0;0.02;-0.20;17,069;0;52.3017693;-106.6489944;514;
;;;;0.05;0.01;0.20;4,600;56.8;43.1;0;0.02;-0.20;17,070;0;52.3017693;-106.6489944;514;
;;;;0.06;0.02;0.35;4,610;56.9;43.2;0;0.02;-0.20;17,071;0;52.3017693;-106.6489944;514;
";
    let studio = Studio::new();
    let id = studio.import("ada_export.csv", csv.as_bytes());
    let detail = studio.json(&json!({ "do": "open", "id": id }));
    let ids: Vec<&str> = detail["channels"]
        .as_array()
        .unwrap()
        .iter()
        .map(|it| it["id"].as_str().unwrap())
        .collect();
    for wanted in ["speed", "rpm", "temp_1", "accel_x", "accel_y", "heading"] {
        assert!(ids.contains(&wanted), "{wanted} in {ids:?}");
    }
    let (_, lines) = studio.series(&id, 0, "time", &["speed", "accel_x", "heading"]);
    assert!((top(&lines[0]) - 56.9).abs() < 0.1);
    assert!((top(&lines[1]) - 0.20).abs() < 0.01);
    assert!((top(&lines[2]) - 170.99).abs() < 0.05);
}
