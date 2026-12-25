//! With a device that does everything for real: a virtual Mako of
//! <https://github.com/cornera-org/mako-sim>. `tools/simulator.sh` starts one
//! and runs this.

mod common;

use common::{Studio, part};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};
use studio_service::{Error, Event};

/// Its recordings.
const RECORDINGS: &str = "/var/data/db";

struct Unit {
    tool: PathBuf,
    address: String,
}

impl Unit {
    fn new() -> Self {
        let wanted = |name| std::env::var(name).expect("run tools/simulator.sh");
        Self {
            tool: PathBuf::from(wanted("STUDIO_UNIT_TOOL")),
            address: wanted("STUDIO_UNIT"),
        }
    }

    fn tool(&self, arguments: &[&str]) -> String {
        let done = Command::new(&self.tool).args(arguments).output().unwrap();
        let text = String::from_utf8_lossy(&done.stdout).into_owned();
        assert!(done.status.success(), "{arguments:?}: {text}");
        text
    }

    /// Runs commands on it.
    fn run(&self, commands: &str) -> String {
        self.tool(&["ssh", commands])
    }

    /// What its screen or its phone app would ask for.
    fn request(&self, method: &str, params: &Value) {
        let request = json!({ "id": 1, "method": method, "params": params });
        self.run(&format!(
            "mosquitto_pub -t hub/rpc/request -m '{request}' && sleep 1"
        ));
    }
}

fn wait<T>(what: &str, seconds: u64, mut find: impl FnMut() -> Option<T>) -> T {
    let start = Instant::now();
    loop {
        if let Some(found) = find() {
            return found;
        }
        let passed = start.elapsed();
        assert!(passed.as_secs() < seconds, "waited {passed:?} for {what}");
        std::thread::sleep(Duration::from_millis(300));
    }
}

/// The recorded files of a session here, by their paths on the device, with
/// their sizes and hashes.
fn files(studio: &Studio, session: &str) -> Vec<(String, u64, String)> {
    fn collect(folder: &Path, under: &str, all: &mut Vec<(String, u64, String)>) {
        for entry in std::fs::read_dir(folder).unwrap().flatten() {
            let name = format!("{under}/{}", entry.file_name().to_str().unwrap());
            if entry.path().is_dir() {
                collect(&entry.path(), &name, all);
            } else if name.ends_with(".ocf") {
                let content = std::fs::read(entry.path()).unwrap();
                let hash = Sha256::digest(&content);
                let hash = hash.iter().fold(String::new(), |mut text, it| {
                    let _ = write!(text, "{it:02x}");
                    text
                });
                all.push((name, content.len() as u64, hash));
            }
        }
    }
    let mut all = Vec::new();
    let folder = studio.path.join("data/library").join(session).join("files");
    collect(&folder, "", &mut all);
    all.sort();
    all
}

/// Compares what is here with the same bytes on the device.
fn check(unit: &Unit, number: &str, files: &[(String, u64, String)]) {
    let mut commands = format!("cd {RECORDINGS}/{number}");
    for (name, size, _) in files {
        let _ = write!(commands, "; head -c {size} .{name} | sha256sum");
    }
    let there = unit.run(&commands);
    let there: Vec<&str> = there.lines().map(|it| &it[..64]).collect();
    let here: Vec<&str> = files.iter().map(|it| it.2.as_str()).collect();
    assert_eq!(here, there);
}

fn size(files: &[(String, u64, String)]) -> u64 {
    files.iter().map(|it| it.1).sum()
}

/// One after the other, as it takes a while to start one.
#[test]
#[ignore = "needs a virtual device: tools/simulator.sh"]
fn a_virtual_device() {
    let unit = Unit::new();
    let studio = Studio::new();

    // It records test values, as it has no sensors.
    unit.run("dinitctl setenv DUMMY_ENABLED=true && dinitctl restart hub");
    let find = json!({ "do": "pair_device", "name": unit.address, "address": unit.address, "protocol": "cornera-lan-1" });
    let error = wait("an answer", 60, || match studio.ask(&find) {
        Err(Error::Device("unreachable")) => None,
        other => Some(other),
    });
    assert!(
        matches!(error, Err(Error::Device("pairing_off"))),
        "{error:?}"
    );

    // Both show the same code, and somebody confirms it on the device.
    unit.request("bluetooth.pairing.mode.set", &json!({ "enabled": true }));
    std::thread::scope(|scope| {
        let pairing = scope.spawn(|| studio.json(&find));
        let code = wait("the code", 20, || {
            studio.heard(|it| match it {
                Event::Code { code, .. } => Some(code.replace(' ', "")),
                _ => None,
            })
        });
        let shown = format!("passcode={}", code.trim_start_matches('0'));
        wait("the code on the device", 20, || {
            unit.run("tail -n 20 /var/log/hub.log")
                .contains(&shown)
                .then_some(())
        });
        std::thread::sleep(Duration::from_secs(1));
        unit.tool(&["press", "1"]);
        pairing.join().unwrap();
    });
    let start = studio.json(&json!({ "do": "start" }));
    let device = start["devices"][0]["name"].as_str().unwrap().to_owned();
    assert_eq!(start["devices"].as_array().unwrap().len(), 1, "{start}");

    // Copies what is still being recorded, and then only what is new.
    let list = json!({ "do": "list_recordings", "name": device });
    let active = |least: u64| {
        wait("a recording", 60, || {
            let all = studio.json(&list);
            let mut all = all.as_array().unwrap().iter();
            all.find(|it| it["active"] == true && it["missing"].as_u64() >= Some(least))
                .cloned()
        })
    };
    let first = active(10_000);
    let number = first["id"].as_str().unwrap().to_owned();
    let copy = json!({ "do": "copy_recordings", "name": device, "ids": [number] });
    studio.json(&copy);
    let session = studio.json(&list);
    let session = session.as_array().unwrap().iter();
    let session = session
        .filter_map(|it| it["copied"].as_str())
        .next()
        .unwrap()
        .to_owned();
    let before = files(&studio, &session);
    assert!(before.len() >= 15, "{before:?}");
    check(&unit, &number, &before);
    let channels = |studio: &Studio| {
        let detail = studio.json(&json!({ "do": "open", "id": session }));
        detail["channels"].as_array().unwrap().len()
    };
    // Not all of them may have stored something yet.
    assert!(channels(&studio) > 0);

    let second = active(10_000);
    assert_eq!(second["copied"], json!(session));
    studio.json(&copy);
    let after = files(&studio, &session);
    assert!(size(&after) >= size(&before) + 10_000);
    check(&unit, &number, &after);

    // Another computer gets all of it by itself, once the ride is over: here
    // with a power cut, as on a bike.
    let other = Studio::new();
    let receiver = other.json(&json!({ "do": "receive", "on": true }));
    assert_eq!(receiver["problem"], Value::Null);
    // 10.0.2.2 is this computer for the virtual one.
    let server = json!({
        "url": format!("https://10.0.2.2:{}", receiver["port"]),
        "key": part(&receiver, "k"),
        "fingerprint": part(&receiver, "f"),
        "name": part(&receiver, "n"),
    });
    // A cut takes what is not on the disk yet. Copies made before it would have
    // more than the device, so these wait for the disk, and the server for after.
    unit.run("sync");
    unit.tool(&["stop"]);
    unit.tool(&["start"]);
    unit.tool(&["wait", "300"]);
    unit.request("upload.server.set", &server);
    let arrived = wait("the upload", 120, || {
        let start = other.json(&json!({ "do": "start" }));
        let id = start["sessions"][0]["id"].as_str()?.to_owned();
        assert_eq!(start["receiver"]["device"], json!(device));
        Some(id)
    });
    assert_eq!(arrived, session);
    let sent = files(&other, &arrived);
    check(&unit, &number, &sent);
    assert_eq!(channels(&other), 15);

    // Nothing is missing here either once the rest is copied.
    studio.json(&copy);
    assert_eq!(files(&studio, &session), sent);
    let all = studio.json(&list);
    let all = all.as_array().unwrap();
    let same = all.iter().find(|it| it["id"] == json!(number)).unwrap();
    assert_eq!(
        (&same["missing"], &same["active"]),
        (&json!(0), &json!(false))
    );
}
