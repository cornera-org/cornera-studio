//! A service with a data folder that is gone afterwards.

use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use studio_service::{Error, Event, Reply, Service};

pub struct Studio {
    pub path: PathBuf,
    pub service: Arc<Service>,
    pub events: Arc<Mutex<Vec<Event>>>,
}

impl Studio {
    /// It listens for recordings at a port that is free, if it is asked to.
    pub fn new() -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("studio-service-{}-{number}", std::process::id());
        let path = std::env::temp_dir().join(name);
        let port = {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            listener.local_addr().unwrap().port()
        };
        let receiver =
            json!({ "service": "_studio-test._tcp", "port": port, "protocol": "cornera-upload-1" });
        std::fs::create_dir_all(path.join("data/catalog")).unwrap();
        let file = path.join("data/catalog/test.json");
        std::fs::write(file, json!({ "receiver": receiver }).to_string()).unwrap();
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

    pub fn ask(&self, request: &Value) -> Result<Reply, Error> {
        self.service.call(&request.to_string())
    }

    pub fn json(&self, request: &Value) -> Value {
        match self.ask(request) {
            Ok(Reply::Json(text)) => serde_json::from_str(&text).unwrap(),
            other => panic!("{request}: {other:?}"),
        }
    }

    /// Something out of the events so far.
    pub fn heard<T>(&self, find: impl Fn(&Event) -> Option<T>) -> Option<T> {
        self.events.lock().unwrap().iter().find_map(find)
    }
}

impl Drop for Studio {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// A part of the link for the device's phone app.
pub fn part(receiver: &Value, name: &str) -> String {
    let link = reqwest::Url::parse(receiver["link"].as_str().unwrap()).unwrap();
    let mut parts = link.query_pairs();
    parts.find(|it| it.0 == name).unwrap().1.into_owned()
}
