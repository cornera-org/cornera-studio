//! Loggers that send their recordings to this computer by themselves.

use crate::devices::own_id;
use crate::library::About;
use crate::store::{self, lock};
use crate::{Error, Event, NAME, Result, Service};
use serde::{Deserialize, Serialize};
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak};
use studio_engine::catalog;
use studio_link::{Arrival, Identity, Receiver, Shelf};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    on: bool,
    /// Stays the same, so that loggers know this computer again.
    identity: Option<Identity>,
}

#[derive(Default)]
struct State {
    saved: Saved,
    running: Option<Receiver>,
    problem: Option<Error>,
    device: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ReceiverInfo {
    pub on: bool,
    /// Why nothing can arrive.
    pub problem: Option<Error>,
    pub port: u16,
    /// For the phone app of the logger, as a code to scan. It is a secret.
    pub link: Option<String>,
    /// The last one that asked, since this program started.
    pub device: Option<String>,
}

pub struct Receiving {
    path: PathBuf,
    state: Mutex<State>,
}

impl Receiving {
    pub fn open(path: PathBuf) -> Self {
        let saved = store::read(&path).unwrap_or_default();
        let state = State {
            saved,
            ..State::default()
        };
        Self {
            path,
            state: Mutex::new(state),
        }
    }

    pub fn info(&self, kind: &catalog::Receiver) -> ReceiverInfo {
        let state = lock(&self.state);
        let identity = state.saved.identity.as_ref().filter(|_| state.saved.on);
        ReceiverInfo {
            on: state.saved.on,
            problem: state.problem.clone(),
            port: kind.port,
            link: identity.map(|it| it.link(NAME, kind.port)),
            device: state.device.clone(),
        }
    }

    pub fn switch(&self, on: bool, kind: &catalog::Receiver, service: &Arc<Service>) -> Result<()> {
        // What is arriving may need the state, so nobody waits for it in here.
        let before = {
            let mut state = lock(&self.state);
            state.saved.on = on;
            if on && state.saved.identity.is_none() {
                state.saved.identity = Some(Identity::new()?);
            }
            store::write_secret(&self.path, &state.saved)?;
            state.running.take()
        };
        if let Some(before) = before {
            before.stop();
        }
        self.start(kind, service);
        Ok(())
    }

    /// Does nothing if it is off, or running already.
    pub fn start(&self, kind: &catalog::Receiver, service: &Arc<Service>) {
        let mut state = lock(&self.state);
        if state.running.is_some() {
            return;
        }
        (state.problem, state.device) = (None, None);
        let Some(identity) = state.saved.identity.as_ref().filter(|_| state.saved.on) else {
            return;
        };
        let shelf = Inbox(Arc::downgrade(service));
        let kind = (kind.service.as_str(), kind.port, kind.protocol.as_str());
        match Receiver::start(kind, identity, NAME, shelf) {
            Ok(receiver) => state.running = Some(receiver),
            Err(error) => state.problem = Some(error.into()),
        }
    }

    /// Whether this one is another than the last one.
    fn heard(&self, device: &str) -> bool {
        let mut state = lock(&self.state);
        let new = state.device.as_deref() != Some(device);
        if new {
            state.device = Some(device.to_owned());
        }
        new
    }
}

struct Inbox(Weak<Service>);

impl Shelf for Inbox {
    fn folder(&self, device: &str, id: &str, created: f64) -> Option<PathBuf> {
        let library = &self.0.upgrade()?.library;
        let id = own_id(device, id, created);
        // It would come back.
        (!library.was_deleted(&id)).then(|| library.files(&id))
    }

    fn arrived(&self, arrival: Arrival) -> io::Result<()> {
        let gone = || io::Error::other("the program ends");
        let service = self.0.upgrade().ok_or_else(gone)?;
        let id = own_id(&arrival.device, &arrival.id, arrival.created);
        if !arrival.new && service.library.has(&id) {
            return Ok(());
        }
        let mut about = service.library.get(&id).unwrap_or_else(|_| About {
            name: arrival.name,
            created: arrival.created,
            device: Some(arrival.device),
            ..About::default()
        });
        about.laps = arrival.laps;
        match service.add_copied(&id, about) {
            // One that never got anything to record is not worth a word.
            Ok(()) | Err(Error::NotARecording) => Ok(()),
            Err(error) => Err(io::Error::other(error)),
        }
    }

    fn heard(&self, device: &str) {
        if let Some(service) = self.0.upgrade()
            && service.receiving.heard(device)
        {
            service.tell_receiver();
        }
    }
}

impl Service {
    pub(crate) fn tell_receiver(&self) {
        if let Some(receiver) = self.receiver() {
            (self.emit)(Event::Receiver { receiver });
        }
    }

    pub(crate) fn receiver(&self) -> Option<ReceiverInfo> {
        let catalog = self.catalog();
        Some(self.receiving.info(catalog.receiver.as_ref()?))
    }
}
