//! Pairing and copying against a stand-in for a device: a small HTTPS server.

use rcgen::{CertifiedKey, generate_simple_self_signed};
use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::{ServerConfig, ServerConnection, StreamOwned};
use serde_json::{Value, json};
use std::fmt::Write as _;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::ops::ControlFlow;
use std::sync::Arc;
use studio_link::{Access, Error, Place, open, pair};

const DATA: &[u8] = b"0123456789";

struct Request {
    path: String,
    token: String,
    from: Option<usize>,
    body: Value,
}

/// The same shapes as those of a Mako with 0.1.0-rc.66.
fn answer(request: &Request) -> (u16, Vec<u8>) {
    let json = |value: Value| (200, value.to_string().into_bytes());
    let public = request.path.starts_with("/lan/v1/pair");
    if !public && request.token != "Bearer secret" {
        return (401, b"{}".to_vec());
    }
    match request.path.as_str() {
        "/lan/v1/pair" if request.body["name"] == "closed" => (403, b"{}".to_vec()),
        "/lan/v1/pair" => json(json!({ "request": "r", "nonce": "00".repeat(32) })),
        "/lan/v1/pair/confirm" if request.body["request"] == "r" => {
            json(json!({ "token": "secret", "name": "Device" }))
        }
        "/rpc" => json(json!({ "jsonrpc": "2.0", "id": 1, "result": { "sessions": [
            {
                "id": 3, "name": "Morning", "created": 1000, "recording": false, "bytes": 10,
                "moving_ms": 30_000, "distance_m": 100, "max_speed_kmh": 98,
                "laps_ms": [30_000], "lap_starts_ms": [5_000], "lat": 1, "lon": 2.5,
            },
            {
                "id": 2, "name": "Empty", "created": 900, "recording": false, "bytes": 133,
                "moving_ms": 0, "distance_m": 0, "max_speed_kmh": 0,
                "laps_ms": [], "lap_starts_ms": [], "lat": 0, "lon": 0,
            },
        ], "total": 2 } })),
        "/sessions/v1/files" => json(json!({ "sessions": [
            { "id": 3, "created": 1000, "files": [
                { "path": "3/1/0.ocf", "size": DATA.len() },
                { "path": "3/properties.json", "size": 2 },
                { "path": "3/../../evil", "size": 1 },
            ] },
            { "id": 2, "created": 900, "files": [{ "path": "2/properties.json", "size": 133 }] },
        ] })),
        "/sessions/v1/files/3/1/0.ocf" => match request.from {
            Some(from) if from >= DATA.len() => (416, Vec::new()),
            Some(from) => (206, DATA[from..].to_vec()),
            None => (200, DATA.to_vec()),
        },
        "/sessions/v1/files/3/properties.json" => match request.from {
            Some(_) => (416, Vec::new()),
            None => (200, b"{}".to_vec()),
        },
        _ => (404, Vec::new()),
    }
}

fn serve(stream: TcpStream, config: Arc<ServerConfig>) -> Option<()> {
    let tls = ServerConnection::new(config).ok()?;
    let mut stream = BufReader::new(StreamOwned::new(tls, stream));
    loop {
        let mut request = Request {
            path: String::new(),
            token: String::new(),
            from: None,
            body: Value::Null,
        };
        let mut length = 0;
        loop {
            let mut line = String::new();
            if stream.read_line(&mut line).ok()? == 0 {
                return None;
            }
            let line = line.trim_end();
            if request.path.is_empty() {
                line.split(' ').nth(1)?.clone_into(&mut request.path);
                continue;
            }
            let Some((name, value)) = line.split_once(": ") else {
                break;
            };
            match name.to_ascii_lowercase().as_str() {
                "authorization" => value.clone_into(&mut request.token),
                "content-length" => length = value.parse().ok()?,
                "range" => {
                    let from = value.trim_start_matches("bytes=").trim_end_matches('-');
                    request.from = from.parse().ok();
                }
                _ => {}
            }
        }
        let mut body = vec![0; length];
        stream.read_exact(&mut body).ok()?;
        request.body = serde_json::from_slice(&body).unwrap_or_default();
        let (status, body) = answer(&request);
        let mut head = format!("HTTP/1.1 {status} Status\r\n");
        write!(head, "Content-Length: {}\r\n\r\n", body.len()).ok()?;
        stream.get_mut().write_all(head.as_bytes()).ok()?;
        stream.get_mut().write_all(&body).ok()?;
        stream.get_mut().flush().ok()?;
    }
}

fn device() -> Place {
    let CertifiedKey { cert, signing_key } =
        generate_simple_self_signed(["device".to_owned()]).unwrap();
    let key = PrivateKeyDer::from(PrivatePkcs8KeyDer::from(signing_key.serialize_der()));
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![cert.der().clone()], key)
        .unwrap();
    let config = Arc::new(config);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let config = Arc::clone(&config);
            std::thread::spawn(move || serve(stream, config));
        }
    });
    Place {
        name: "Device".into(),
        address,
        protocol: "cornera-lan-1".into(),
    }
}

#[test]
fn pairs_and_copies() {
    let place = device();
    let mut code = String::new();
    let (name, access) = pair(&place, "id", "Laptop", &mut |it| it.clone_into(&mut code)).unwrap();
    assert_eq!((access.token.as_str(), code.len()), ("secret", 6));
    assert_eq!(name, "Device");

    let link = open(&place, &access).unwrap();
    let recordings = link.recordings().unwrap();
    assert_eq!(recordings.len(), 1, "the one without data is left out");
    let recording = &recordings[0];
    assert_eq!(
        (recording.id.as_str(), recording.name.as_str()),
        ("3", "Morning")
    );
    assert_eq!(recording.created, 1000.0);
    assert_eq!(recording.laps, [(5.0, 35.0)]);
    assert_eq!(
        recording.files.len(),
        2,
        "the path to elsewhere is left out"
    );
    assert_eq!(recording.files[0].path, "1/0.ocf");

    // Stopped in the middle, it goes on from there.
    let folder = std::env::temp_dir().join(format!("studio-link-{}", std::process::id()));
    let file = folder.join("1/0.ocf");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, &DATA[..4]).unwrap();
    let mut came = 0;
    let mut count = |bytes| {
        came += bytes;
        ControlFlow::Continue(())
    };
    let remote = &recording.files[0];
    assert_eq!(remote.missing(&file), 6);
    link.fetch(remote, &file, &mut count).unwrap();
    assert_eq!(remote.missing(&file), 0);
    link.fetch(remote, &file, &mut count).unwrap();
    assert_eq!(came, 6);
    assert_eq!(std::fs::read(&file).unwrap(), DATA);
    // Something else has its place, so it comes again as a whole.
    std::fs::write(&file, b"longer than the recording").unwrap();
    assert_eq!(remote.missing(&file), remote.size);
    link.fetch(remote, &file, &mut |_| ControlFlow::Continue(()))
        .unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), DATA);
    // It may have changed without another size, so it always comes again.
    let (remote, file) = (&recording.files[1], folder.join("properties.json"));
    for before in ["", "[]"] {
        std::fs::write(&file, before).unwrap();
        link.fetch(remote, &file, &mut |_| ControlFlow::Continue(()))
            .unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"{}");
    }
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn tells_what_is_wrong() {
    let place = device();
    let error = pair(&place, "id", "closed", &mut |_| ()).err().unwrap();
    assert!(matches!(error, Error::PairingOff));

    let (_, access) = pair(&place, "id", "Laptop", &mut |_| ()).unwrap();
    let forgotten = Access {
        token: "old".into(),
        ..access.clone()
    };
    let error = open(&place, &forgotten).unwrap().recordings();
    assert!(matches!(error, Err(Error::NotAllowed)), "{error:?}");

    // Another device at the same address does not get to see the token.
    let error = open(&device(), &access).unwrap().recordings();
    assert!(matches!(error, Err(Error::OtherDevice)), "{error:?}");

    let nowhere = Place {
        address: "127.0.0.1:1".into(),
        ..place
    };
    let error = open(&nowhere, &access).unwrap().recordings();
    assert!(matches!(error, Err(Error::Unreachable)), "{error:?}");
}
