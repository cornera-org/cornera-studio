//! Everything behind the window of Cornera Studio. The window sends a
//! [`Request`] and gets a [`Reply`]; what happens in between comes as an
//! [`Event`]. Nothing here knows how they travel.

mod devices;
mod imagery;
mod library;
mod opened;
mod receiving;
mod store;
mod tracks;
#[cfg(feature = "ts")]
mod types;
mod updates;

use devices::{DeviceInfo, Devices, Progress};
use imagery::{Images, Square};
use library::{About, Library};
use opened::{Opened, Part, Setup, Shelf};
use receiving::{ReceiverInfo, Receiving};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};
use std::time::{SystemTime, UNIX_EPOCH};
use store::{Folder, lock};
use studio_engine::catalog::Style;
use studio_engine::maths::{Constant, FUNCTIONS, Formula, Mistake};
use studio_engine::{Catalog, Track, avro, example, foreign};
use studio_link::Place;
use tracks::Tracks;
#[cfg(feature = "ts")]
pub use types::definitions;

/// Of this computer, for devices.
const NAME: &str = "Cornera Studio";
/// A page has no way to devices, and no folders that people know.
const IN_BROWSER: bool = cfg!(target_family = "wasm");

#[derive(Clone, Debug, thiserror::Error, Serialize)]
#[serde(tag = "kind", content = "detail", rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Error {
    #[error("it is not there")]
    NotFound,
    #[error("not a recording that this program can read")]
    NotARecording,
    #[error("there is no track to measure distances along")]
    NoDistance,
    #[error("the laps are from different tracks")]
    OtherTrack,
    #[error("the program that reads these files does not work")]
    Converter,
    #[error("the formula is wrong")]
    Formula(Mistake),
    #[error("device: {0}")]
    Device(&'static str),
    #[error("{0}")]
    File(String),
    #[error("cannot understand the request: {0}")]
    Request(String),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Self::File(error.to_string())
    }
}

impl From<zip::result::ZipError> for Error {
    fn from(error: zip::result::ZipError) -> Self {
        Self::File(error.to_string())
    }
}

impl From<studio_engine::Error> for Error {
    fn from(error: studio_engine::Error) -> Self {
        match error {
            studio_engine::Error::NotARecording => Self::NotARecording,
            studio_engine::Error::Io(error) => error.into(),
        }
    }
}

impl From<Mistake> for Error {
    fn from(mistake: Mistake) -> Self {
        Self::Formula(mistake)
    }
}

impl From<studio_link::Error> for Error {
    fn from(error: studio_link::Error) -> Self {
        use studio_link::Error as Link;
        Self::Device(match error {
            Link::Unreachable => "unreachable",
            Link::OtherDevice => "other_device",
            Link::NotAllowed => "not_allowed",
            Link::PairingOff => "pairing_off",
            Link::Declined => "declined",
            Link::Busy => "busy",
            Link::Stopped => "stopped",
            Link::PortTaken => "port_taken",
            Link::Protocol | Link::UnknownProtocol(_) => "protocol",
            Link::NotThere => return Self::NotFound,
            Link::Io(error) => return error.into(),
        })
    }
}

/// What a formula may use besides channels, such as a mass or a wheel size.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Vehicle {
    pub id: String,
    pub name: String,
    pub constants: Vec<Constant>,
}

#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SessionInfo {
    pub id: String,
    pub name: String,
    pub notes: String,
    pub vehicle: Option<String>,
    pub device: Option<String>,
    pub track: Option<String>,
    /// Unix time in seconds.
    pub created: f64,
    /// Then it is the time of day at the place, as if that was UTC.
    pub local_time: bool,
    /// In seconds.
    pub duration: f64,
    /// In metres, if the recording has places.
    pub distance: Option<f64>,
    /// In the unit of the speed channel.
    pub top_speed: Option<f64>,
    /// In seconds.
    pub laps: Vec<f64>,
    /// Driven in a game.
    pub simulated: bool,
    /// All that its replay has, and which one this is.
    pub cars: Vec<String>,
    pub car: usize,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Request {
    /// Everything that the window needs at first.
    Start,
    SaveSession {
        id: String,
        name: String,
        notes: String,
        vehicle: Option<String>,
    },
    DeleteSessions {
        ids: Vec<String>,
    },
    Import {
        paths: Vec<PathBuf>,
    },
    /// Makes a session of another car in the same replay.
    AddCar {
        id: String,
        car: usize,
    },
    /// Makes a session to try things out with.
    AddExample,
    ExportCsv {
        id: String,
        lap: u32,
        channels: Vec<(String, String)>,
        path: PathBuf,
    },
    ExportSessions {
        ids: Vec<String>,
        path: PathBuf,
    },

    Open {
        id: String,
    },
    Series {
        id: String,
        part: Part,
        channels: Vec<String>,
    },
    Stats {
        id: String,
        parts: Vec<Part>,
        channels: Vec<String>,
        condition: Option<String>,
    },
    Corners {
        id: String,
        lap: u32,
        other: String,
        reference: u32,
    },

    SaveMaths {
        formulas: Vec<Formula>,
    },
    CheckFormula {
        id: String,
        name: String,
        text: String,
    },
    SaveTrack {
        track: Track,
    },
    /// Moves the finish line of a track, in metres forward.
    MoveFinish {
        id: String,
        metres: f64,
    },
    DeleteTrack {
        id: String,
    },
    SaveVehicle {
        vehicle: Vehicle,
    },
    DeleteVehicle {
        id: String,
    },
    SaveWorkbook {
        id: String,
        workbook: Value,
    },
    DeleteWorkbook {
        id: String,
    },
    SaveSettings {
        settings: Value,
    },
    /// A newer version of this program than the running one.
    NewerVersion,
    SaveStyle {
        id: String,
        style: Style,
    },

    /// The best server that has aerial images of a place.
    FindImagery {
        lat: f64,
        lon: f64,
    },
    Image {
        source: String,
        square: Square,
    },
    /// What a server gave to the user. Nothing forgets it.
    SaveKey {
        source: String,
        key: String,
    },

    WatchDevices {
        on: bool,
    },
    PairDevice {
        name: String,
        address: String,
        protocol: String,
    },
    ForgetDevice {
        name: String,
    },
    ListRecordings {
        name: String,
    },
    CopyRecordings {
        name: String,
        ids: Vec<String>,
    },
    StopCopy,
    /// Lets devices send their recordings by themselves.
    Receive {
        on: bool,
    },
}

/// The answer to [`Request::Start`].
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Start {
    pub sessions: Vec<SessionInfo>,
    pub tracks: Vec<Track>,
    pub vehicles: Vec<Vehicle>,
    pub workbooks: Vec<Value>,
    pub formulas: Vec<Formula>,
    /// Names of functions and their arguments.
    pub functions: Vec<(String, String)>,
    pub catalog: Catalog,
    pub settings: Value,
    pub devices: Vec<DeviceInfo>,
    /// Nothing if no device can send anything.
    pub receiver: Option<ReceiverInfo>,
    /// Endings of the files that can be imported.
    pub extensions: Vec<String>,
    /// The servers of images that the user has a key for.
    pub keys: Vec<String>,
    /// Where all data is. Nothing in a browser, which keeps it somewhere.
    pub folder: Option<String>,
}

#[derive(Debug)]
pub enum Reply {
    Json(String),
    Bytes(Vec<u8>),
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "is", rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Event {
    /// New or changed ones.
    Sessions {
        sessions: Vec<SessionInfo>,
    },
    Tracks {
        tracks: Vec<Track>,
    },
    Devices {
        devices: Vec<DeviceInfo>,
    },
    /// To compare with the one on the device.
    Code {
        name: String,
        code: String,
    },
    Progress {
        name: String,
        progress: Progress,
    },
    /// A device found this computer, for example.
    Receiver {
        receiver: ReceiverInfo,
    },
}

pub struct Service {
    path: PathBuf,
    emit: Box<dyn Fn(Event) + Send + Sync>,
    library: Library,
    tracks: Tracks,
    vehicles: Folder<Vehicle>,
    workbooks: Folder<Value>,
    formulas: Mutex<Arc<Vec<Formula>>>,
    catalog: Mutex<Arc<Catalog>>,
    devices: Devices,
    receiving: Receiving,
    images: Images,
    shelf: Shelf,
}

const OWN_CATALOG: &str = "own.json";

fn read_catalog(folder: &Path) -> Catalog {
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|it| it.path())
        .filter(|it| it.extension().is_some_and(|it| it == "json"))
        .collect();
    // What people chose in the window goes over what they added as files.
    files.sort_by_key(|it| (it.ends_with(OWN_CATALOG), it.clone()));
    let texts: Vec<String> = files
        .iter()
        .filter_map(|it| std::fs::read_to_string(it).ok())
        .collect();
    let mut catalog = Catalog::load(texts.iter().map(String::as_str)).0;
    if IN_BROWSER {
        catalog.devices.clear();
        catalog.receiver = None;
    }
    catalog
}

impl Service {
    /// Opens a data folder, or makes one.
    pub fn open(path: PathBuf, emit: impl Fn(Event) + Send + Sync + 'static) -> Result<Arc<Self>> {
        std::fs::create_dir_all(path.join("catalog"))?;
        let formulas = store::read(&path.join("maths.json")).unwrap_or_else(|| {
            serde_json::from_str(include_str!("../data/maths.json")).unwrap_or_default()
        });
        let service = Arc::new(Self {
            emit: Box::new(emit),
            library: Library::open(path.join("library"))?,
            tracks: Tracks::open(path.join("tracks"))?,
            vehicles: Folder::open(path.join("vehicles"))?,
            workbooks: Folder::open(path.join("workbooks"))?,
            formulas: Mutex::new(Arc::new(formulas)),
            catalog: Mutex::new(Arc::new(read_catalog(&path.join("catalog")))),
            devices: Devices::open(path.join("devices.json")),
            receiving: Receiving::open(path.join("receiver.json")),
            images: Images::open(path.join("imagery"), path.join("keys.json")),
            shelf: Shelf::default(),
            path,
        });
        if !IN_BROWSER {
            let behind = Arc::downgrade(&service);
            std::thread::spawn(move || {
                if let Some(service) = behind.upgrade() {
                    service.catch_up();
                }
            });
        }
        Ok(service)
    }

    /// What can wait until the window is there. A browser has no threads that
    /// could do it meanwhile, so the page asks for it.
    pub fn catch_up(self: &Arc<Self>) {
        if let Some(kind) = &self.catalog().receiver {
            self.receiving.start(kind, self);
            self.tell_receiver();
        }
        self.refresh();
    }

    /// Does what was asked for. It may take a while, so ask from a thread that
    /// can wait.
    pub fn call(self: &Arc<Self>, request: &str) -> Result<Reply> {
        let request = serde_json::from_str(request).map_err(|it| Error::Request(it.to_string()))?;
        let value = match request {
            Request::Series { id, part, channels } => {
                return Ok(Reply::Bytes(self.opened(&id)?.series(part, &channels)?));
            }
            Request::Image { source, square } => {
                let catalog = self.catalog();
                let source = catalog.imagery.iter().find(|it| it.id == source);
                let source = source.ok_or(Error::NotFound)?;
                return Ok(Reply::Bytes(self.images.get(source, square)?));
            }
            Request::Start => json!(self.start()),
            Request::NewerVersion => json!(updates::look(&self.path.join("versions.json"))),
            Request::FindImagery { lat, lon } => {
                json!(self.images.find(&self.catalog().imagery, lat, lon)?)
            }
            Request::SaveKey { source, key } => {
                self.images.save_key(&source, key.trim())?;
                json!(self.images.known())
            }
            Request::SaveSession { .. }
            | Request::DeleteSessions { .. }
            | Request::Import { .. }
            | Request::AddCar { .. }
            | Request::AddExample
            | Request::ExportCsv { .. }
            | Request::ExportSessions { .. } => self.library_request(request)?,
            Request::Open { id } => json!(self.opened(&id)?.detail(&id)),
            Request::Stats {
                id,
                parts,
                channels,
                condition,
            } => {
                let condition = condition.as_deref().filter(|it| !it.trim().is_empty());
                json!(self.opened(&id)?.stats(&parts, &channels, condition)?)
            }
            Request::Corners {
                id,
                lap,
                other,
                reference,
            } => {
                let other = self.opened(&other)?;
                json!(self.opened(&id)?.corners(lap, &other, reference)?)
            }
            Request::CheckFormula { id, name, text } => {
                json!(self.opened(&id)?.check(&name, &text)?)
            }
            Request::WatchDevices { .. }
            | Request::PairDevice { .. }
            | Request::ForgetDevice { .. }
            | Request::ListRecordings { .. }
            | Request::CopyRecordings { .. }
            | Request::StopCopy
            | Request::Receive { .. } => self.device_request(request)?,
            other => {
                self.document_request(other)?;
                Value::Null
            }
        };
        Ok(Reply::Json(value.to_string()))
    }

    fn start(&self) -> Start {
        let known = foreign::EXTENSIONS.iter().map(ToString::to_string);
        let catalog = self.catalog();
        let converted = catalog
            .converters
            .iter()
            .flat_map(|it| it.extensions.clone());
        let own = ["ocf", "avro", library::ARCHIVE].map(String::from);
        Start {
            extensions: own.into_iter().chain(known).chain(converted).collect(),
            sessions: self
                .library
                .all()
                .iter()
                .map(|(id, it)| self.info(id, it))
                .collect(),
            tracks: self.tracks.all(),
            vehicles: self.vehicles.all(),
            workbooks: self.workbooks.all(),
            formulas: lock(&self.formulas).to_vec(),
            functions: FUNCTIONS
                .iter()
                .map(|(name, wanted)| ((*name).to_owned(), (*wanted).to_owned()))
                .collect(),
            settings: store::read(&self.path.join("settings.json")).unwrap_or_default(),
            devices: self.devices.list(),
            receiver: self.receiver(),
            keys: self.images.known(),
            catalog: Catalog::clone(&catalog),
            folder: (!IN_BROWSER).then(|| self.path.to_string_lossy().into_owned()),
        }
    }

    fn catalog(&self) -> Arc<Catalog> {
        Arc::clone(&lock(&self.catalog))
    }

    fn info(&self, id: &str, about: &About) -> SessionInfo {
        let catalog = self.catalog();
        let unit = catalog
            .channels
            .get("speed")
            .and_then(|it| it.unit.as_deref());
        let factor = unit
            .and_then(studio_engine::units::Unit::parse)
            .map_or(1.0, |it| 1.0 / 3.6 / it.scale);
        let summary = about.summary.clone().unwrap_or_default();
        SessionInfo {
            id: id.to_owned(),
            name: about.name.clone(),
            notes: about.notes.clone(),
            vehicle: about.vehicle.clone(),
            device: about.device.clone(),
            track: summary.track,
            created: about.created,
            local_time: about.local_time,
            duration: summary.duration,
            distance: summary.distance,
            top_speed: summary.top_speed.map(|it| it * factor),
            laps: summary
                .laps
                .iter()
                .map(studio_engine::Lap::duration)
                .collect(),
            simulated: summary.simulated,
            cars: summary.cars,
            car: about.car,
        }
    }

    fn tell_sessions<'a>(&self, ids: impl IntoIterator<Item = &'a String>) {
        let sessions: Vec<SessionInfo> = ids
            .into_iter()
            .filter_map(|id| Some(self.info(id, &self.library.get(id).ok()?)))
            .collect();
        if !sessions.is_empty() {
            // Tracks first: the sessions name them.
            (self.emit)(Event::Tracks {
                tracks: self.tracks.all(),
            });
            (self.emit)(Event::Sessions { sessions });
        }
    }

    fn setup(&self, about: &About) -> Setup {
        let vehicle = about.vehicle.as_ref().and_then(|it| self.vehicles.get(it));
        Setup {
            catalog: self.catalog(),
            formulas: Arc::clone(&lock(&self.formulas)),
            constants: vehicle.map(|it| it.constants).unwrap_or_default(),
        }
    }

    fn opened(&self, id: &str) -> Result<Arc<Opened>> {
        self.shelf.get(id, || {
            let about = self.library.get(id)?;
            let session = Arc::new(self.library.read(id, &self.catalog())?);
            let summary = about.summary.clone().unwrap_or_default();
            let track = summary.track.as_ref().and_then(|it| self.tracks.get(it));
            Ok(Opened::new(session, &summary, track, self.setup(&about)))
        })
    }

    /// After a change of what the values depend on. The recordings stay in
    /// memory.
    fn renew(&self) {
        self.shelf.renew(|id, opened| {
            let about = self.library.get(id).ok()?;
            let summary = about.summary.clone()?;
            let track = summary.track.as_ref().and_then(|it| self.tracks.get(it));
            Some(opened.renewed(&summary, track, self.setup(&about)))
        });
    }

    /// Works out the summaries that are missing. A new track may have taken the
    /// place of one from a game.
    fn refresh(&self) {
        let stale = self.library.stale(&self.tracks);
        for id in &stale {
            let _ = self.library.renew(id, &self.catalog(), &self.tracks);
            // It may be somewhere else now.
            self.shelf.drop(id);
        }
        if !stale.is_empty() {
            self.renew();
            self.tell_sessions(&stale);
        }
    }

    fn library_request(&self, request: Request) -> Result<Value> {
        match request {
            Request::SaveSession {
                id,
                name,
                notes,
                vehicle,
            } => {
                self.library.change(&id, |it| {
                    (it.name, it.notes, it.vehicle) = (name, notes, vehicle);
                })?;
                self.renew();
                self.tell_sessions([&id]);
            }
            Request::DeleteSessions { ids } => {
                for id in &ids {
                    self.shelf.drop(id);
                    self.library.delete(id)?;
                }
            }
            Request::Import { paths } => {
                let imported = self.library.import(&paths, &self.catalog(), &self.tracks);
                self.refresh();
                self.tell_sessions(&imported.added);
                return Ok(json!(imported));
            }
            Request::AddCar { id, car } => {
                let catalog = self.catalog();
                let id = self.library.add_car(&id, car, &catalog, &self.tracks)?;
                self.tell_sessions([&id]);
                return Ok(json!(id));
            }
            Request::AddExample => {
                let id = self.add_example()?;
                self.refresh();
                self.tell_sessions([&id]);
                return Ok(json!(id));
            }
            Request::ExportCsv {
                id,
                lap,
                channels,
                path,
            } => {
                self.opened(&id)?.csv(&path, &channels, lap)?;
            }
            Request::ExportSessions { ids, path } => self.library.export(&ids, &path)?,
            _ => unreachable!("not about the library"),
        }
        Ok(Value::Null)
    }

    fn add_example(&self) -> Result<String> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let created = now.as_secs_f64().floor();
        let id = format!("{}_example_{created}", library::date(created));
        for table in example::session(created) {
            let folder = self.library.files(&id).join(&table.name);
            std::fs::create_dir_all(&folder)?;
            std::fs::write(folder.join("0.ocf"), avro::write(&table))?;
        }
        let about = About {
            name: "Example".into(),
            created,
            ..About::default()
        };
        self.library
            .add(&id, about, &self.catalog(), &self.tracks)?;
        Ok(id)
    }

    fn document_request(&self, request: Request) -> Result<()> {
        match request {
            Request::SaveMaths { formulas } => {
                store::write(&self.path.join("maths.json"), &formulas)?;
                *lock(&self.formulas) = Arc::new(formulas);
            }
            // It is the user's from now on.
            Request::SaveTrack { mut track } => {
                track.simulated = false;
                self.tracks.save(track)?;
            }
            Request::MoveFinish { id, metres } => {
                let mut track = self.tracks.get(&id).ok_or(Error::NotFound)?;
                track.move_finish(metres);
                track.simulated = false;
                self.tracks.save(track)?;
                self.summarize_track(&id);
            }
            Request::DeleteTrack { id } => {
                self.tracks.delete(&id)?;
                self.refresh();
            }
            Request::SaveVehicle { vehicle } => self.vehicles.save(&vehicle.id.clone(), vehicle)?,
            Request::DeleteVehicle { id } => self.vehicles.delete(&id)?,
            // The window alone knows what is in these two.
            Request::SaveWorkbook { id, workbook } => return self.workbooks.save(&id, workbook),
            Request::DeleteWorkbook { id } => return self.workbooks.delete(&id),
            Request::SaveSettings { settings } => {
                return store::write(&self.path.join("settings.json"), &settings);
            }
            Request::SaveStyle { id, style } => {
                let folder = self.path.join("catalog");
                let own = folder.join(OWN_CATALOG);
                let mut catalog: Value = store::read(&own).unwrap_or_else(|| json!({}));
                catalog["channels"][&id] = json!(style);
                store::write(&own, &catalog)?;
                *lock(&self.catalog) = Arc::new(read_catalog(&folder));
            }
            _ => unreachable!("not about a document"),
        }
        self.renew();
        Ok(())
    }

    /// The laps are others after its finish line moved.
    fn summarize_track(&self, id: &str) {
        let on_it: Vec<String> = self
            .library
            .all()
            .into_iter()
            .filter(|(_, it)| {
                let summary = it.summary.as_ref();
                summary.is_some_and(|it| it.track.as_deref() == Some(id))
            })
            .map(|(id, _)| id)
            .collect();
        for id in &on_it {
            let _ = self.library.renew(id, &self.catalog(), &self.tracks);
        }
        self.tell_sessions(&on_it);
    }

    /// Takes a session whose files came from a device, or more of them.
    fn add_copied(&self, id: &str, about: About) -> Result<()> {
        self.library.add(id, about, &self.catalog(), &self.tracks)?;
        self.shelf.drop(id);
        self.refresh();
        self.tell_sessions([&id.to_owned()]);
        Ok(())
    }

    fn tell_devices(&self) {
        (self.emit)(Event::Devices {
            devices: self.devices.list(),
        });
    }

    fn device_request(self: &Arc<Self>, request: Request) -> Result<Value> {
        match request {
            Request::WatchDevices { on } => {
                let service: Weak<Self> = Arc::downgrade(self);
                self.devices.watch(on, &self.catalog(), move |places| {
                    if let Some(service) = service.upgrade() {
                        service.devices.arrived(places);
                        service.tell_devices();
                    }
                });
            }
            Request::PairDevice {
                name,
                address,
                protocol,
            } => {
                let place = Place {
                    name: name.clone(),
                    address,
                    protocol,
                };
                self.devices.pair(&place, &mut |code| {
                    (self.emit)(Event::Code {
                        name: name.clone(),
                        code: code.to_owned(),
                    });
                })?;
                self.tell_devices();
            }
            Request::ForgetDevice { name } => {
                self.devices.forget(&name)?;
                self.tell_devices();
            }
            Request::ListRecordings { name } => {
                return Ok(json!(self.devices.recordings(&name, &self.library)?));
            }
            Request::CopyRecordings { name, ids } => {
                let mut last = SystemTime::UNIX_EPOCH;
                let mut progress = |it: &Progress| {
                    // Ten times a second is enough for a bar.
                    if last.elapsed().is_ok_and(|it| it.as_millis() >= 100) {
                        last = SystemTime::now();
                        let (name, progress) = (name.clone(), it.clone());
                        (self.emit)(Event::Progress { name, progress });
                    }
                };
                let mut add = |id: &str, about| self.add_copied(id, about);
                self.devices
                    .copy(&name, &ids, &self.library, &mut progress, &mut add)?;
            }
            Request::StopCopy => self.devices.stop(),
            Request::Receive { on } => {
                let catalog = self.catalog();
                let kind = catalog.receiver.as_ref().ok_or(Error::NotFound)?;
                self.receiving.switch(on, kind, self)?;
                return Ok(json!(self.receiver()));
            }
            _ => unreachable!("not about a device"),
        }
        Ok(Value::Null)
    }
}
