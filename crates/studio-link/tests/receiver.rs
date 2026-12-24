//! Receiving recordings, with a stand-in for the logger that sends them.

use reqwest::blocking::{Client, Response};
use serde_json::{Value, json};
use std::io;
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use studio_link::{Arrival, Error, Identity, Receiver, Shelf};

/// Made by mako-hub out of "a recording".
const PACKED: &str = "28b52ffd0000d900004d414b4f01000b61207265636f7264696e6702e585102aa12083a6";
const SIZE: usize = 11;

struct Folder {
    path: PathBuf,
    arrived: Arc<Mutex<Vec<Arrival>>>,
}

impl Shelf for Folder {
    fn folder(&self, device: &str, id: &str, _created: f64) -> Option<PathBuf> {
        (id != "13").then(|| self.path.join(device).join(id))
    }

    fn arrived(&self, arrival: Arrival) -> io::Result<()> {
        self.arrived.lock().unwrap().push(arrival);
        Ok(())
    }

    fn heard(&self, _device: &str) {}
}

struct Logger {
    http: Client,
    root: String,
    key: String,
}

impl Logger {
    fn new(link: &str) -> Self {
        let link = reqwest::Url::parse(link).unwrap();
        let key = link.query_pairs().find(|it| it.0 == "k").unwrap().1;
        let port = link.query_pairs().find(|it| it.0 == "u").unwrap().1;
        let port = port.rsplit(':').next().unwrap().to_owned();
        let http = Client::builder().danger_accept_invalid_certs(true);
        Self {
            http: http.no_proxy().build().unwrap(),
            root: format!("https://127.0.0.1:{port}"),
            key: key.into_owned(),
        }
    }

    fn ask(&self, id: u32, files: &Value) -> Response {
        let question = json!({
            "unit": { "id": "Logger-1" },
            "session": { "id": id, "created": 1000, "name": "Morning", "active": true },
            "files": files,
        });
        let request = self.http.post(format!("{}/upload/v1/session", self.root));
        request
            .bearer_auth(&self.key)
            .json(&question)
            .send()
            .unwrap()
    }

    fn missing(&self, id: u32, files: &Value) -> Vec<Value> {
        let answer: Value = self.ask(id, files).json().unwrap();
        answer["files"].as_array().unwrap().clone()
    }

    fn send(&self, file: &Value, packed: Vec<u8>) -> u16 {
        assert_eq!(file["plain"], true);
        let url = format!("{}{}", self.root, file["url"].as_str().unwrap());
        let request = self.http.put(url).bearer_auth(&self.key).body(packed);
        request.send().unwrap().status().as_u16()
    }
}

fn start(port: u16, name: &str) -> (Receiver, Logger, PathBuf, Arc<Mutex<Vec<Arrival>>>) {
    let folder = format!("studio-receiver-{}-{name}", std::process::id());
    let path = std::env::temp_dir().join(folder);
    let arrived: Arc<Mutex<Vec<Arrival>>> = Arc::default();
    let shelf = Folder {
        path: path.clone(),
        arrived: Arc::clone(&arrived),
    };
    let identity = Identity::new().unwrap();
    let kind = ("_studio-test._tcp", port, "cornera-upload-1");
    let receiver = Receiver::start(kind, &identity, name, shelf).unwrap();
    (
        receiver,
        Logger::new(&identity.link(name, port)),
        path,
        arrived,
    )
}

fn free_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

fn packed() -> Vec<u8> {
    let byte = |it: usize| u8::from_str_radix(&PACKED[it..it + 2], 16).unwrap();
    (0..PACKED.len()).step_by(2).map(byte).collect()
}

#[test]
fn receives_what_is_missing() {
    let (receiver, logger, path, arrived) = start(free_port(), "Receives");
    let file = |size: usize| json!([{ "path": "1/0.ocf", "size": size }]);

    let missing = logger.missing(7, &file(SIZE));
    assert_eq!(missing.len(), 1);
    assert!(arrived.lock().unwrap().is_empty());
    // Something damaged on the way does not stay.
    assert_eq!(logger.send(&missing[0], packed()[..30].to_vec()), 422);
    assert_eq!(logger.missing(7, &file(SIZE)).len(), 1);
    assert_eq!(logger.send(&missing[0], packed()), 200);
    let content = std::fs::read(path.join("Logger-1/7/1/0.ocf")).unwrap();
    assert_eq!(content, b"a recording");

    assert!(logger.missing(7, &file(SIZE)).is_empty());
    assert!(logger.missing(7, &file(SIZE)).is_empty());
    let wanted = |new| Arrival {
        device: "Logger-1".into(),
        id: "7".into(),
        created: 1000.0,
        name: "Morning".into(),
        laps: Vec::new(),
        new,
    };
    assert_eq!(*arrived.lock().unwrap(), [wanted(true), wanted(false)]);
    // It got longer.
    assert_eq!(logger.missing(7, &file(SIZE + 1)).len(), 1);
    // Another content of the same size.
    let other = json!([{ "path": "1/0.ocf", "size": SIZE, "sha256": "00" }]);
    assert_eq!(logger.missing(7, &other).len(), 1);
    // Nothing recorded, and one that nobody wants.
    let empty = json!([{ "path": "properties.json", "size": 10 }]);
    assert!(logger.missing(8, &empty).is_empty());
    assert!(logger.missing(13, &file(SIZE)).is_empty());

    drop(receiver);
    let nobody = logger
        .http
        .get(&logger.root)
        .timeout(Duration::from_secs(2));
    assert!(nobody.send().is_err(), "it still answers");
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn refuses_others() {
    let port = free_port();
    let (_receiver, mut logger, path, _) = start(port, "Refuses");
    let file = |path: &str| json!([{ "path": path, "size": SIZE }]);
    assert_eq!(logger.ask(1, &file("../../1.ocf")).status(), 400);
    for path in ["Logger-1/1/1/..%2fx", "Logger-1/x", "../1/1/x"] {
        let url = format!("/upload/v1/files/{path}?size=11");
        let status = logger.send(&json!({ "url": url, "plain": true }), packed());
        assert!(status == 400 || status == 404, "{path}: {status}");
    }
    logger.key = "wrong".into();
    assert_eq!(logger.ask(1, &file("1/0.ocf")).status(), 401);
    assert!(!path.exists());

    let identity = Identity::new().unwrap();
    let shelf = Folder {
        path,
        arrived: Arc::default(),
    };
    let kind = ("_studio-test._tcp", port, "cornera-upload-1");
    let second = Receiver::start(kind, &identity, "Second", shelf);
    assert!(matches!(second, Err(Error::PortTaken)));
}
