//! The service inside of a web page, for `wasm32-wasip1`. The page runs it in a
//! worker and plays the system for it (`ui/web`): what it asks for, what it
//! gets and what happens in between are files, as everything else is.

use std::fs;
use std::sync::{Arc, OnceLock};
use studio_service::{Reply, Service};

const DATA: &str = "/data";
const REQUEST: &str = "/page/request";
const REPLY: &str = "/page/reply";
const EVENT: &str = "/page/event";

fn service() -> &'static Arc<Service> {
    static SERVICE: OnceLock<Arc<Service>> = OnceLock::new();
    SERVICE.get_or_init(|| {
        let tell = |event| {
            let text = serde_json::to_vec(&event).expect("events are JSON");
            fs::write(EVENT, text).expect("the page listens");
        };
        Service::open(DATA.into(), tell).expect("a data folder")
    })
}

/// Does what the file of the request asks for. Tells what the reply is: JSON
/// (0), bytes (1), or why not, as JSON (2).
#[allow(unsafe_code, reason = "no other function has this name")]
#[unsafe(no_mangle)]
pub extern "C" fn call() -> u32 {
    let request = fs::read_to_string(REQUEST).expect("the page wrote it");
    let (kind, bytes) = match service().call(&request) {
        Ok(Reply::Json(text)) => (0, text.into_bytes()),
        Ok(Reply::Bytes(bytes)) => (1, bytes),
        Err(error) => (2, serde_json::to_vec(&error).expect("errors are JSON")),
    };
    fs::write(REPLY, bytes).expect("the page reads it");
    kind
}

/// What can wait until people see something.
#[allow(unsafe_code, reason = "no other function has this name")]
#[unsafe(no_mangle)]
pub extern "C" fn catch_up() {
    service().catch_up();
}
