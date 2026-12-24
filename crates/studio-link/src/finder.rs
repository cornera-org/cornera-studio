//! Looks for devices that announce themselves (mDNS).

use crate::Place;
use mdns_sd::{ServiceDaemon, ServiceEvent, instance_name_unescaped};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// Looks for as long as it exists.
pub struct Finder {
    daemon: ServiceDaemon,
}

impl Finder {
    /// Takes the services and their protocols. Tells about all devices that are
    /// there whenever one comes or goes.
    pub fn start(
        services: impl IntoIterator<Item = (String, String)>,
        changed: impl Fn(Vec<Place>) + Send + Sync + 'static,
    ) -> Option<Self> {
        let daemon = ServiceDaemon::new().ok()?;
        let changed = Arc::new(changed);
        let found: Arc<Mutex<BTreeMap<String, Place>>> = Arc::default();
        for (service, protocol) in services {
            let events = daemon.browse(&format!("{service}.local.")).ok()?;
            let (changed, found) = (Arc::clone(&changed), Arc::clone(&found));
            // Ends with the daemon.
            std::thread::spawn(move || {
                while let Ok(event) = events.recv() {
                    let mut found = found.lock().expect("no panics in here");
                    let before = found.clone();
                    match event {
                        ServiceEvent::ServiceResolved(it) => {
                            let Some(address) = it.get_addresses_v4().into_iter().min() else {
                                continue;
                            };
                            let place = Place {
                                name: instance_name_unescaped(&it.fullname),
                                address: format!("{address}:{}", it.port),
                                protocol: protocol.clone(),
                            };
                            found.insert(it.fullname, place);
                        }
                        ServiceEvent::ServiceRemoved(_, name) => {
                            found.remove(&name);
                        }
                        _ => continue,
                    }
                    if *found != before {
                        changed(found.values().cloned().collect());
                    }
                }
            });
        }
        Some(Self { daemon })
    }
}

impl Drop for Finder {
    fn drop(&mut self) {
        let _ = self.daemon.shutdown();
    }
}
