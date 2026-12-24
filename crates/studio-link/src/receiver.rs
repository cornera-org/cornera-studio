//! Takes the recordings that loggers send by themselves. So far, that is how
//! Cornera's do it (`docs/upload.md` in mako-hub): HTTPS with a certificate of
//! this computer's own, and a key. The logger learns both from a code that its
//! phone app scans.

use crate::{Error, Result, cornera_lan, hex, pack, random, unhex};
use http_body_util::{BodyExt, Full, Limited};
use hyper::body::{Bytes, Incoming};
use hyper::header::{AUTHORIZATION, CONTENT_TYPE};
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode, Uri};
use hyper_util::rt::{TokioIo, TokioTimer};
use mdns_sd::{ServiceDaemon, ServiceInfo};
use rustls::ServerConfig;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::convert::Infallible;
use std::fs::{self, File};
use std::io::{self, Write};
use std::net::{Ipv4Addr, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::{Semaphore, oneshot};
use tokio::time::{sleep, timeout};
use tokio_rustls::TlsAcceptor;

pub const NAME: &str = "cornera-upload-1";
const SESSION: &str = "/upload/v1/session";
const FILES: &str = "/upload/v1/files/";
/// A question has about 70 bytes for each file.
const QUESTION_LIMIT: usize = 8 << 20;
/// Nobody needs more, and everybody can try.
const CONNECTIONS: usize = 16;
/// Longer than loggers keep a connection for the next request.
const IDLE: Duration = Duration::from_secs(90);

/// By which loggers know this computer again. All of it is secret.
#[derive(Clone, Serialize, Deserialize)]
pub struct Identity {
    certificate: String,
    private: String,
    key: String,
}

impl Identity {
    pub fn new() -> Result<Self> {
        let names = ["cornera-studio".to_owned()];
        let own = rcgen::generate_simple_self_signed(names).map_err(|_| Error::Protocol)?;
        Ok(Self {
            certificate: hex(own.cert.der()),
            private: hex(&own.signing_key.serialize_der()),
            key: hex(&random::<32>()),
        })
    }

    fn fingerprint(&self) -> String {
        hex(&Sha256::digest(
            unhex(&self.certificate).unwrap_or_default(),
        ))
    }

    /// What the phone app scans to tell the logger where to send recordings.
    pub fn link(&self, name: &str, port: u16) -> String {
        let address = format!("https://{}:{port}", own_address());
        let parts = [
            ("u", address.as_str()),
            ("k", &self.key),
            ("n", name),
            ("f", &self.fingerprint()),
        ];
        reqwest::Url::parse_with_params("cornera://upload", parts)
            .map(String::from)
            .unwrap_or_default()
    }

    fn tls(&self) -> Option<ServerConfig> {
        let certificate = CertificateDer::from(unhex(&self.certificate)?);
        let private = PrivateKeyDer::from(PrivatePkcs8KeyDer::from(unhex(&self.private)?));
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .ok()?
            .with_no_client_auth()
            .with_single_cert(vec![certificate], private)
            .ok()
    }
}

/// The address on the network that leads to others. Nothing is sent. If it
/// changes, loggers find this computer by its announcement.
fn own_address() -> Ipv4Addr {
    let find = || {
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
        socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
        match socket.local_addr().ok()? {
            std::net::SocketAddr::V4(it) => Some(*it.ip()),
            std::net::SocketAddr::V6(_) => None,
        }
    };
    find().unwrap_or(Ipv4Addr::LOCALHOST)
}

/// A recording that is on this computer now, or a new part of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Arrival {
    pub device: String,
    /// Of all that this device ever made.
    pub id: String,
    /// Unix time in seconds.
    pub created: f64,
    pub name: String,
    /// Start and end, in seconds since it began.
    pub laps: Vec<(f64, f64)>,
    /// Something came since the last time, or since this program started.
    pub new: bool,
}

/// Where recordings go.
pub trait Shelf: Send + Sync + 'static {
    /// The folder for the files of a recording. Nothing means that it is not
    /// wanted.
    fn folder(&self, device: &str, id: &str, created: f64) -> Option<PathBuf>;

    /// All of its files are there. The device believes that it is safe here
    /// once this is done.
    fn arrived(&self, arrival: Arrival) -> io::Result<()>;

    /// A device asked, which it does before it sends anything.
    fn heard(&self, device: &str);
}

/// Receives for as long as it exists.
pub struct Receiver {
    stop: Option<oneshot::Sender<()>>,
    thread: Option<JoinHandle<()>>,
    announced: Option<(ServiceDaemon, String)>,
}

impl Receiver {
    /// The service is what loggers look for (mDNS).
    pub fn start(
        (service, port, protocol): (&str, u16, &str),
        identity: &Identity,
        name: &str,
        shelf: impl Shelf,
    ) -> Result<Self> {
        if protocol != NAME {
            return Err(Error::UnknownProtocol(protocol.to_owned()));
        }
        let tls = identity.tls().ok_or(Error::Protocol)?;
        let listener = std::net::TcpListener::bind((Ipv4Addr::UNSPECIFIED, port));
        let listener = listener.map_err(|it| match it.kind() {
            io::ErrorKind::AddrInUse => Error::PortTaken,
            _ => Error::Io(it),
        })?;
        listener.set_nonblocking(true)?;
        let server = Arc::new(Server {
            key: Sha256::digest(&identity.key).into(),
            shelf: Box::new(shelf),
            new: Mutex::default(),
        });
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let (stop, stopped) = oneshot::channel();
        let thread = std::thread::spawn(move || {
            runtime.spawn(accept(listener, TlsAcceptor::from(Arc::new(tls)), server));
            let _ = runtime.block_on(stopped);
            // The file that is arriving can finish.
            runtime.shutdown_timeout(Duration::from_secs(5));
        });
        Ok(Self {
            stop: Some(stop),
            thread: Some(thread),
            // Without it, loggers only know the address from the code.
            announced: announce(service, port, name, &identity.fingerprint()),
        })
    }
}

impl Drop for Receiver {
    fn drop(&mut self) {
        if let Some((daemon, name)) = self.announced.take() {
            if let Ok(done) = daemon.unregister(&name) {
                let _ = done.recv_timeout(Duration::from_millis(500));
            }
            let _ = daemon.shutdown();
        }
        self.stop.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn announce(
    service: &str,
    port: u16,
    name: &str,
    fingerprint: &str,
) -> Option<(ServiceDaemon, String)> {
    let host = format!("studio-{}.local.", &fingerprint[..12]);
    let text = [("fp", fingerprint)];
    let info = ServiceInfo::new(
        &format!("{service}.local."),
        name,
        &host,
        "",
        port,
        &text[..],
    );
    let info = info.ok()?.enable_addr_auto();
    let full = info.get_fullname().to_owned();
    let daemon = ServiceDaemon::new().ok()?;
    daemon.register(info).ok()?;
    Some((daemon, full))
}

async fn accept(listener: std::net::TcpListener, tls: TlsAcceptor, server: Arc<Server>) {
    let Ok(listener) = TcpListener::from_std(listener) else {
        return;
    };
    let places = Arc::new(Semaphore::new(CONNECTIONS));
    while let Ok(place) = Arc::clone(&places).acquire_owned().await {
        let Ok((stream, _)) = listener.accept().await else {
            // Such as too many open files.
            sleep(Duration::from_millis(100)).await;
            continue;
        };
        let (tls, server) = (tls.clone(), Arc::clone(&server));
        tokio::spawn(async move {
            let _place = place;
            let hello = timeout(Duration::from_secs(10), tls.accept(stream)).await;
            let Ok(Ok(stream)) = hello else {
                return;
            };
            let service = service_fn(|request| {
                let server = Arc::clone(&server);
                async move { Ok::<_, Infallible>(server.answer(request).await) }
            });
            let _ = hyper::server::conn::http1::Builder::new()
                .timer(TokioTimer::new())
                .header_read_timeout(IDLE)
                .serve_connection(TokioIo::new(stream), service)
                .await;
        });
    }
}

#[derive(Deserialize)]
struct Question {
    unit: Unit,
    session: About,
    files: Vec<Entry>,
}

#[derive(Deserialize)]
struct Unit {
    id: String,
}

#[derive(Deserialize)]
struct About {
    id: u64,
    created: u64,
    #[serde(default)]
    name: String,
}

#[derive(Deserialize)]
struct Entry {
    path: String,
    size: u64,
    /// Of files that change without getting longer.
    #[serde(default)]
    sha256: String,
}

struct Server {
    /// Its hash, which takes the same time to compare whatever is wrong.
    key: [u8; 32],
    shelf: Box<dyn Shelf>,
    /// The folders where files arrived, and nobody was told yet.
    new: Mutex<HashSet<PathBuf>>,
}

type Answer = std::result::Result<Vec<u8>, StatusCode>;

impl Server {
    async fn answer(self: Arc<Self>, request: Request<Incoming>) -> Response<Full<Bytes>> {
        let answer = self.take(request).await;
        let (status, body) = match answer {
            Ok(body) => (StatusCode::OK, body),
            Err(status) => (status, Vec::new()),
        };
        let mut response = Response::new(Full::from(body));
        *response.status_mut() = status;
        let json = hyper::header::HeaderValue::from_static("application/json");
        response.headers_mut().insert(CONTENT_TYPE, json);
        response
    }

    async fn take(self: Arc<Self>, request: Request<Incoming>) -> Answer {
        let key = request.headers().get(AUTHORIZATION);
        let key = key.and_then(|it| it.to_str().ok()?.strip_prefix("Bearer "));
        if key.is_none_or(|it| <[u8; 32]>::from(Sha256::digest(it)) != self.key) {
            return Err(StatusCode::UNAUTHORIZED);
        }
        let (head, body) = request.into_parts();
        let asks = head.method == Method::POST && head.uri.path() == SESSION;
        let sends = head.method == Method::PUT && head.uri.path().starts_with(FILES);
        let limit = match (asks, sends) {
            (true, _) => QUESTION_LIMIT,
            (_, true) => pack::LIMIT,
            _ => return Err(StatusCode::NOT_FOUND),
        };
        let body = Limited::new(body, limit).collect();
        let body = timeout(Duration::from_secs(30 * 60), body).await;
        let Ok(Ok(body)) = body else {
            return Err(StatusCode::BAD_REQUEST);
        };
        let bytes = body.to_bytes();
        let work = move || {
            if asks {
                self.question(&bytes)
            } else {
                self.file(&head.uri, &bytes).map(|()| Vec::new())
            }
        };
        tokio::task::spawn_blocking(work)
            .await
            .unwrap_or(Err(StatusCode::INTERNAL_SERVER_ERROR))
    }

    /// Tells which files are missing here.
    fn question(&self, bytes: &[u8]) -> Answer {
        let wrong = StatusCode::BAD_REQUEST;
        let asked: Question = serde_json::from_slice(bytes).map_err(|_| wrong)?;
        let (device, id) = (asked.unit.id, asked.session.id.to_string());
        let good = |it: &Entry| good_path(&it.path) && it.size <= pack::LIMIT as u64;
        if !good_name(&device) || !asked.files.iter().all(good) {
            return Err(wrong);
        }
        self.shelf.heard(&device);
        let nothing = || Ok(json!({ "files": [] }).to_string().into_bytes());
        // Every start of the device makes a session, also when nothing gets recorded.
        if !asked.files.iter().any(|it| cornera_lan::is_data(&it.path)) {
            return nothing();
        }
        let created = asked.session.created as f64;
        let Some(folder) = self.shelf.folder(&device, &id, created) else {
            return nothing();
        };
        let missing: Vec<_> = asked
            .files
            .iter()
            .filter(|it| !it.is_in(&folder))
            .map(|it| {
                let place = format!("{device}/{}/{id}/{}", asked.session.created, it.path);
                let url = format!("{FILES}{place}?size={}", it.size);
                json!({ "path": it.path, "url": url, "plain": true })
            })
            .collect();
        if missing.is_empty() {
            let new = self.new.lock().expect("no panics in here").remove(&folder);
            let arrival = Arrival {
                laps: cornera_lan::laps(&folder.join("summary.json")),
                name: asked.session.name,
                device,
                id,
                created,
                new,
            };
            self.shelf.arrived(arrival).map_err(|it| {
                if new {
                    self.new.lock().expect("no panics in here").insert(folder);
                }
                failure(&it)
            })?;
        }
        Ok(json!({ "files": missing }).to_string().into_bytes())
    }

    fn file(&self, uri: &Uri, packed: &[u8]) -> std::result::Result<(), StatusCode> {
        let read = || {
            let place = uri.path().strip_prefix(FILES)?;
            let mut parts = place.splitn(4, '/');
            let (device, created) = (parts.next()?, parts.next()?.parse::<u64>().ok()?);
            let (id, path) = (parts.next()?.parse::<u64>().ok()?, parts.next()?);
            let size: usize = uri.query()?.strip_prefix("size=")?.parse().ok()?;
            let good = good_name(device) && good_path(path);
            good.then_some((device, created, id.to_string(), path, size))
        };
        let (device, created, id, path, size) = read().ok_or(StatusCode::BAD_REQUEST)?;
        let folder = self.shelf.folder(device, &id, created as f64);
        let folder = folder.ok_or(StatusCode::GONE)?;
        let content = pack::unpack(packed).filter(|it| it.len() == size);
        let content = content.ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;
        store(&folder.join(path), &content).map_err(|it| failure(&it))?;
        self.new.lock().expect("no panics in here").insert(folder);
        Ok(())
    }
}

impl Entry {
    /// Recordings only grow, so their size is enough to know them.
    fn is_in(&self, folder: &Path) -> bool {
        let path = folder.join(&self.path);
        let same = || {
            fs::read(&path).is_ok_and(|it| hex(&Sha256::digest(it)) == self.sha256.to_lowercase())
        };
        fs::metadata(&path).is_ok_and(|it| it.len() == self.size)
            && (self.sha256.is_empty() || same())
    }
}

fn failure(error: &io::Error) -> StatusCode {
    match error.kind() {
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => {
            StatusCode::INSUFFICIENT_STORAGE
        }
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

/// Leaves the old file or the new one, never a part.
fn store(path: &Path, content: &[u8]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let part = path.with_added_extension("part");
    let mut file = File::create(&part)?;
    file.write_all(content)?;
    file.sync_all()?;
    drop(file);
    fs::rename(part, path)
}

fn good_name(name: &str) -> bool {
    let letters = |it: u8| it.is_ascii_alphanumeric() || b"._-".contains(&it);
    name.len() <= 40 && !name.starts_with('.') && !name.is_empty() && name.bytes().all(letters)
}

/// Such as "1/0.ocf". A device must not write anywhere else on this computer.
fn good_path(path: &str) -> bool {
    path.split('/').count() <= 3 && path.split('/').all(good_name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_stay_inside() {
        assert!(good_path("1/0.ocf") && good_path("summary.json"));
        for path in [
            "", "/", "a//b", "../a", "a/..", "a\\b", "C:", "1/2/3/4", ".a",
        ] {
            assert!(!good_path(path), "{path}");
        }
    }

    #[test]
    fn the_code_has_all_that_a_logger_needs() {
        let identity = Identity::new().unwrap();
        let link = identity.link("My computer", 8445);
        let link = reqwest::Url::parse(&link).unwrap();
        assert!(link.as_str().starts_with("cornera://upload?"));
        let parts: std::collections::HashMap<_, _> = link.query_pairs().collect();
        assert!(parts["u"].starts_with("https://") && parts["u"].ends_with(":8445"));
        assert_eq!((parts["k"].len(), parts["f"].len()), (64, 64));
        assert_eq!(parts["n"], "My computer");
    }
}
