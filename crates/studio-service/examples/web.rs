//! The service for the interface in an ordinary browser, to work on it and to
//! test it: `just web`. Only this computer can reach it.
//!
//! cargo run -p studio-service --example web -- <data folder> [<folder of the interface>]

use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use studio_service::{Reply, Service};
use tiny_http::{Header, Method, Request, Response, Server};

const ADDRESS: &str = "127.0.0.1:1421";

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name, value).expect("plain text")
}

/// Events as they come, for as long as somebody listens.
struct Events {
    from: Receiver<String>,
    rest: Vec<u8>,
}

impl Read for Events {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.rest.is_empty() {
            let Ok(event) = self.from.recv() else {
                return Ok(0);
            };
            // The server only sends full chunks of 8 KB, so a comment follows.
            self.rest = format!("data: {event}\n\n:{}\n", " ".repeat(8192)).into_bytes();
        }
        let count = self.rest.len().min(out.len());
        out[..count].copy_from_slice(&self.rest[..count]);
        self.rest.drain(..count);
        Ok(count)
    }
}

fn call(service: &Arc<Service>, mut request: Request) -> io::Result<()> {
    let mut text = String::new();
    request.as_reader().read_to_string(&mut text)?;
    let (status, kind, body) = match service.call(&text) {
        Ok(Reply::Json(text)) => (200, "application/json", text.into_bytes()),
        Ok(Reply::Bytes(bytes)) => (200, "application/octet-stream", bytes),
        Err(error) => (400, "application/json", serde_json::to_vec(&error)?),
    };
    let response = Response::from_data(body)
        .with_status_code(status)
        .with_header(header("Content-Type", kind));
    request.respond(response)
}

fn file(folder: &Path, request: Request) -> io::Result<()> {
    let path = request.url().split('?').next().unwrap_or_default();
    let path = path.trim_start_matches('/');
    let path = if path.is_empty() || path.contains("..") {
        "index.html"
    } else {
        path
    };
    let kind = match Path::new(path).extension().and_then(|it| it.to_str()) {
        Some("html") => "text/html",
        Some("js") => "text/javascript",
        Some("css") => "text/css",
        Some("svg") => "image/svg+xml",
        _ => "application/octet-stream",
    };
    match std::fs::read(folder.join(path)) {
        Ok(bytes) => {
            request.respond(Response::from_data(bytes).with_header(header("Content-Type", kind)))
        }
        Err(_) => request.respond(Response::empty(404)),
    }
}

fn main() {
    let mut arguments = std::env::args().skip(1).map(PathBuf::from);
    let data = arguments.next().expect("the data folder");
    let interface = arguments.next().unwrap_or_else(|| "ui/dist".into());
    let listeners: Arc<Mutex<Vec<Sender<String>>>> = Arc::default();
    let heard = Arc::clone(&listeners);
    let service = Service::open(data, move |event| {
        let text = serde_json::to_string(&event).expect("events are JSON");
        let mut listeners = heard.lock().expect("no panics in here");
        listeners.retain(|it| it.send(text.clone()).is_ok());
    })
    .expect("a data folder");
    let server = Server::http(ADDRESS).expect("a free port");
    println!("http://{ADDRESS}");
    for request in server.incoming_requests() {
        let (service, interface) = (Arc::clone(&service), interface.clone());
        let listeners = Arc::clone(&listeners);
        std::thread::spawn(move || match (request.method(), request.url()) {
            (Method::Post, "/call") => call(&service, request),
            (_, "/events") => {
                let (to, from) = channel();
                listeners.lock().expect("no panics in here").push(to);
                let headers = vec![header("Content-Type", "text/event-stream")];
                let events = Events {
                    from,
                    rest: Vec::new(),
                };
                request.respond(Response::new(200.into(), headers, events, None, None))
            }
            _ => file(&interface, request),
        });
    }
}
