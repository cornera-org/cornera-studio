//! The network API of Cornera's loggers (`http_lan.go` and `lan/` in
//! mako-hub): HTTPS with a certificate of the device's own, and a token.

use super::pinned::{Pin, failure};
use super::unhex;
use crate::{Access, Error, Link, Place, Recording, RemoteFile, Result, hex, random};
use reqwest::StatusCode;
use reqwest::blocking::{Client as Http, RequestBuilder, Response};
use reqwest::header::RANGE;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::ops::ControlFlow;
use std::path::{Component, Path};
use std::time::Duration;

pub const NAME: &str = "cornera-lan-1";
/// Of a list, in one answer.
const PAGE: usize = 50;
/// How long the device waits for someone to confirm, and a bit.
const CONFIRM_TIME: Duration = Duration::from_secs(40);

pub struct Client {
    http: Http,
    root: String,
    token: String,
}

fn send(request: RequestBuilder) -> Result<Response> {
    request.send().map_err(|it| failure(&it))
}

fn read<T: DeserializeOwned>(answer: Response) -> Result<T> {
    answer.json().map_err(|it| failure(&it))
}

pub fn pair(
    place: &Place,
    id: &str,
    name: &str,
    show_code: &mut dyn FnMut(&str),
) -> Result<(String, Access)> {
    #[derive(Deserialize)]
    struct Begun {
        request: String,
        nonce: String,
    }
    #[derive(Deserialize)]
    struct Done {
        token: String,
        #[serde(default)]
        name: String,
    }
    let pin = Pin::new(None);
    let http = pin.client()?;
    let root = format!("https://{}/lan/v1/pair", place.address);
    let mine = random::<32>();
    let commit = hex(&Sha256::digest(mine));
    let ask = json!({ "id": id, "name": name, "commit": commit });
    let answer = send(http.post(&root).json(&ask))?;
    let begun: Begun = match answer.status() {
        StatusCode::OK => read(answer)?,
        StatusCode::FORBIDDEN => return Err(Error::PairingOff),
        StatusCode::CONFLICT => return Err(Error::Busy),
        _ => return Err(Error::Protocol),
    };
    let fingerprint = pin.fingerprint().ok_or(Error::Protocol)?;
    let certificate = unhex(fingerprint).ok_or(Error::Protocol)?;
    let theirs = unhex(&begun.nonce).ok_or(Error::Protocol)?;
    show_code(&code(&certificate, &mine, &theirs));
    let ask = json!({ "request": begun.request, "nonce": hex(&mine) });
    let answer = send(
        http.post(format!("{root}/confirm"))
            .json(&ask)
            .timeout(CONFIRM_TIME),
    )?;
    let done: Done = match answer.status() {
        StatusCode::OK => read(answer)?,
        StatusCode::FORBIDDEN | StatusCode::NOT_FOUND => return Err(Error::Declined),
        _ => return Err(Error::Protocol),
    };
    let access = Access {
        fingerprint: fingerprint.to_owned(),
        token: done.token,
    };
    Ok((done.name, access))
}

/// Covers the certificate, so that nobody in between can have the same one.
fn code(certificate: &[u8], mine: &[u8], theirs: &[u8]) -> String {
    let sum = Sha256::digest([certificate, mine, theirs].concat());
    let number = u32::from_be_bytes([sum[0], sum[1], sum[2], sum[3]]);
    format!("{:06}", number % 1_000_000)
}

impl Client {
    pub fn open(place: &Place, access: &Access) -> Result<Self> {
        Ok(Self {
            http: Pin::new(Some(&access.fingerprint)).client()?,
            root: format!("https://{}", place.address),
            token: access.token.clone(),
        })
    }

    fn get(&self, path: &str) -> RequestBuilder {
        let url = format!("{}{path}", self.root);
        self.http.get(url).bearer_auth(&self.token)
    }

    fn call<T: DeserializeOwned>(&self, method: &str, params: &Value) -> Result<T> {
        #[derive(Deserialize)]
        struct Reply<T> {
            result: Option<T>,
        }
        let ask = json!({
            "jsonrpc": "2.0", "id": 1, "method": method, "params": params, "timeout_ms": 10_000,
        });
        let url = format!("{}/rpc", self.root);
        let answer = send(self.http.post(url).bearer_auth(&self.token).json(&ask))?;
        if answer.status() == StatusCode::UNAUTHORIZED {
            return Err(Error::NotAllowed);
        }
        read::<Reply<T>>(answer)?.result.ok_or(Error::Protocol)
    }

    fn sessions(&self) -> Result<HashMap<u64, Session>> {
        #[derive(Deserialize)]
        struct Page {
            total: usize,
            sessions: Vec<Session>,
        }
        let mut found = HashMap::new();
        let mut offset = 0;
        loop {
            let params = json!({ "offset": offset, "limit": PAGE });
            let page: Page = self.call("device.sessions.list", &params)?;
            offset += page.sessions.len();
            let last = page.sessions.is_empty() || offset >= page.total;
            found.extend(page.sessions.into_iter().map(|it| (it.id, it)));
            if last {
                return Ok(found);
            }
        }
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Session {
    id: u64,
    name: String,
    recording: bool,
    distance_m: f64,
    laps_ms: Vec<f64>,
    lap_starts_ms: Vec<f64>,
    lat: f64,
    lon: f64,
}

impl Session {
    /// Older recordings lack where their first laps began.
    fn laps(&self) -> Vec<(f64, f64)> {
        let missing = self.laps_ms.len().saturating_sub(self.lap_starts_ms.len());
        let laps = self.laps_ms[missing..].iter().zip(&self.lap_starts_ms);
        laps.map(|(took, start)| (start / 1000.0, (start + took) / 1000.0))
            .collect()
    }
}

/// What the logger writes next to a recording once it is over.
pub fn laps(summary: &Path) -> Vec<(f64, f64)> {
    let read = || serde_json::from_slice::<Session>(&fs::read(summary).ok()?).ok();
    read().unwrap_or_default().laps()
}

impl Link for Client {
    fn recordings(&self) -> Result<Vec<Recording>> {
        #[derive(Deserialize)]
        struct List {
            sessions: Vec<Folder>,
        }
        #[derive(Deserialize)]
        struct Folder {
            id: u64,
            created: f64,
            files: Vec<Entry>,
        }
        #[derive(Deserialize)]
        struct Entry {
            path: String,
            size: u64,
        }
        let answer = send(self.get("/sessions/v1/files"))?;
        let folders = match answer.status() {
            StatusCode::OK => read::<List>(answer)?.sessions,
            StatusCode::UNAUTHORIZED => return Err(Error::NotAllowed),
            _ => return Err(Error::Protocol),
        };
        let mut sessions = self.sessions()?;
        // Every start of the device makes a session, also when nothing gets recorded.
        let filled = folders
            .into_iter()
            .filter(|it| it.files.iter().any(|file| is_data(&file.path)));
        let recordings = filled.map(|folder| {
            let about = sessions.remove(&folder.id).unwrap_or_default();
            let inside = format!("{}/", folder.id);
            let files = folder.files.into_iter().filter_map(|it| {
                let path = it.path.strip_prefix(&inside)?;
                stays_inside(path).then(|| RemoteFile {
                    path: path.to_owned(),
                    remote: it.path.clone(),
                    grows: is_data(path),
                    size: it.size,
                })
            });
            Recording {
                created: folder.created,
                active: about.recording,
                laps: about.laps(),
                place: (about.lat != 0.0 || about.lon != 0.0).then_some([about.lat, about.lon]),
                distance: about.distance_m,
                files: files.collect(),
                name: about.name,
                id: folder.id.to_string(),
            }
        });
        Ok(recordings.collect())
    }

    fn fetch(
        &self,
        file: &RemoteFile,
        to: &Path,
        progress: &mut dyn FnMut(u64) -> ControlFlow<()>,
    ) -> Result<()> {
        let missing = file.missing(to);
        if missing == 0 && file.grows {
            return Ok(());
        }
        // The others change in place, also without another size.
        let have = if file.grows { file.size - missing } else { 0 };
        let request = self.get(&format!("/sessions/v1/files/{}", file.remote));
        let request = if have > 0 {
            request.header(RANGE, format!("bytes={have}-"))
        } else {
            request
        };
        let mut answer = send(request)?;
        let target = match answer.status() {
            StatusCode::PARTIAL_CONTENT => OpenOptions::new().append(true).open(to)?,
            StatusCode::OK => {
                if let Some(folder) = to.parent() {
                    fs::create_dir_all(folder)?;
                }
                File::create(to)?
            }
            StatusCode::UNAUTHORIZED => return Err(Error::NotAllowed),
            _ => return Err(Error::Protocol),
        };
        copy(&mut answer, target, progress)
    }
}

pub fn is_data(path: &str) -> bool {
    Path::new(path).extension().is_some_and(|it| it == "ocf")
}

/// A device must not write anywhere else on this computer.
fn stays_inside(path: &str) -> bool {
    let normal = |it| matches!(it, Component::Normal(_));
    !path.is_empty() && !path.contains('\\') && Path::new(path).components().all(normal)
}

fn copy(
    from: &mut Response,
    mut to: File,
    progress: &mut dyn FnMut(u64) -> ControlFlow<()>,
) -> Result<()> {
    let mut buffer = vec![0; 128 << 10];
    loop {
        let count = from.read(&mut buffer).map_err(|_| Error::Unreachable)?;
        if count == 0 {
            to.sync_all()?;
            return Ok(());
        }
        to.write_all(&buffer[..count])?;
        if progress(count as u64).is_break() {
            return Err(Error::Stopped);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_code_is_the_one_of_the_device() {
        // Worked out on its own, from the description in lan/pairing.go.
        let certificate = Sha256::digest(b"certificate");
        assert_eq!(code(&certificate, &[2; 32], &[3; 32]), "416395");
    }

    #[test]
    fn paths_stay_inside() {
        assert!(stays_inside("1/0.ocf") && stays_inside("summary.json"));
        for path in ["", "../x", "1/../../x", "/etc/x", "..\\x"] {
            assert!(!stays_inside(path), "{path}");
        }
    }

    #[test]
    fn laps_without_a_beginning_are_left_out() {
        let session = Session {
            laps_ms: vec![1000.0, 2000.0, 3000.0],
            lap_starts_ms: vec![1000.0, 3000.0],
            ..Session::default()
        };
        assert_eq!(session.laps(), [(1.0, 3.0), (3.0, 6.0)]);
    }
}
