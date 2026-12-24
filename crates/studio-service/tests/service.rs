//! The service as the window uses it: requests in, replies and events out.

use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use studio_service::{Error, Event, Reply, Service};

/// A data folder that is gone afterwards.
struct Studio {
    path: PathBuf,
    service: Arc<Service>,
    events: Arc<Mutex<Vec<Event>>>,
}

impl Studio {
    fn new() -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("studio-service-{}-{number}", std::process::id());
        let path = std::env::temp_dir().join(name);
        let events: Arc<Mutex<Vec<Event>>> = Arc::default();
        let heard = Arc::clone(&events);
        let service = Service::open(path.join("data"), move |event| {
            heard.lock().unwrap().push(event);
        });
        Self {
            path,
            service: service.unwrap(),
            events,
        }
    }

    fn ask(&self, request: &Value) -> Result<Reply, Error> {
        self.service.call(&request.to_string())
    }

    fn json(&self, request: &Value) -> Value {
        match self.ask(request) {
            Ok(Reply::Json(text)) => serde_json::from_str(&text).unwrap(),
            other => panic!("{request}: {other:?}"),
        }
    }

    fn example(&self) -> String {
        let id = self.json(&json!({ "do": "add_example" }));
        id.as_str().unwrap().to_owned()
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

impl Drop for Studio {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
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
