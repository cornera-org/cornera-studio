//! What the program knows about channels, file formats and devices. All of it is
//! data, so that another logger or another program's files need a catalog and no
//! new version. See `docs/catalogs.md`.

use crate::world::World;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

const BUILT_IN: [&str; 6] = [
    include_str!("../catalog/standard.json"),
    include_str!("../catalog/cornera.json"),
    include_str!("../catalog/aim.json"),
    include_str!("../catalog/alfano.json"),
    include_str!("../catalog/imagery.json"),
    include_str!("../catalog/worlds.json"),
];

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Catalog {
    /// How channels are shown, by their ID.
    pub channels: BTreeMap<String, Style>,
    /// What recordings call them: "stream.field", or "*.field" for any stream.
    pub fields: BTreeMap<String, Field>,
    pub devices: Vec<Device>,
    pub receiver: Option<Receiver>,
    pub converters: Vec<Converter>,
    pub imagery: Vec<Imagery>,
    /// Where the tracks of games are on earth: "format.track", or
    /// "format.track/layout" for a layout that is somewhere else.
    pub worlds: BTreeMap<String, World>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(optional_fields))]
pub struct Style {
    /// By language, such as "en".
    pub name: BTreeMap<String, String>,
    /// To show it in. The recording may have another one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decimals: Option<u8>,
    /// Ends of the scale, or what the values need.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    /// Holds its value until the next one, like a gear.
    pub hold: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(optional_fields))]
pub struct Field {
    /// The ID that it gets.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
    /// If the recording does not tell, and it is not the usual one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
}

/// A kind of device that lets this program copy its recordings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Device {
    /// What it announces on the network (mDNS).
    pub service: String,
    pub port: u16,
    pub protocol: String,
}

/// How devices send recordings to this program by themselves.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Receiver {
    /// What this computer announces on the network (mDNS).
    pub service: String,
    pub port: u16,
    pub protocol: String,
}

/// A program that turns files this one cannot read into one that it can.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Converter {
    /// Of the files it takes, in lower case.
    pub extensions: Vec<String>,
    /// The program and its arguments. {input} and {output} are the files.
    pub command: Vec<String>,
    /// Of the file it makes, such as "csv".
    pub output: String,
}

/// A server with aerial images, as the usual squares of 256 pixels in web
/// Mercator.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Imagery {
    pub id: String,
    pub name: String,
    /// {z}, {x} and {y} are the level and the place of an image. {key} is what
    /// the server gave to the user.
    pub url: String,
    /// Shown with the images.
    pub credit: String,
    /// The last level that it has.
    pub finest: u8,
    /// Its licence allows to keep the images, for places without a network.
    #[serde(default)]
    pub keep: bool,
    /// South, west, north and east of it, in degrees. Nothing is everywhere.
    #[serde(default)]
    pub area: Option<[f64; 4]>,
}

impl Imagery {
    pub fn wants_key(&self) -> bool {
        self.url.contains("{key}")
    }
}

/// Puts one JSON value over another one. Lists are joined.
fn merge(under: &mut Value, over: Value) {
    match (under, over) {
        (Value::Object(under), Value::Object(over)) => {
            for (key, value) in over {
                merge(under.entry(key).or_insert(Value::Null), value);
            }
        }
        (Value::Array(under), Value::Array(over)) => under.extend(over),
        (under, over) => *under = over,
    }
}

impl Catalog {
    /// The built-in one with others over it, the last one on top. Returns how
    /// many could not be read, too.
    pub fn load<'a>(others: impl IntoIterator<Item = &'a str>) -> (Self, usize) {
        let mut whole = Value::Object(Map::new());
        let mut unread = 0;
        for text in BUILT_IN.into_iter().chain(others) {
            let good = serde_json::from_str::<Value>(text)
                .ok()
                .filter(|it| serde_json::from_value::<Self>(it.clone()).is_ok());
            match good {
                Some(value) => merge(&mut whole, value),
                None => unread += 1,
            }
        }
        (serde_json::from_value(whole).unwrap_or_default(), unread)
    }

    /// What a field of a recording is. One that is called like a channel is that
    /// channel.
    pub fn field(&self, stream: &str, field: &str) -> Field {
        let any = self.fields.get(&format!("*.{field}"));
        let own = self.fields.get(&format!("{stream}.{field}"));
        let pick = |part: fn(&Field) -> &Option<String>| {
            [own, any]
                .into_iter()
                .flatten()
                .find_map(|it| part(it).clone())
        };
        Field {
            channel: pick(|it| &it.channel)
                .or_else(|| self.channels.contains_key(field).then(|| field.to_owned())),
            unit: pick(|it| &it.unit),
        }
    }

    /// Where a track of a game is.
    pub fn world(&self, format: &str, track: &str, layout: &str) -> Option<World> {
        let track = format!("{format}.{}", track.to_lowercase());
        let own = self
            .worlds
            .get(&format!("{track}/{}", layout.to_lowercase()));
        own.or_else(|| self.worlds.get(&track)).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::Unit;

    #[test]
    fn the_built_in_ones_are_right() {
        let (catalog, unread) = Catalog::load([]);
        assert_eq!(unread, 0);
        for (id, style) in &catalog.channels {
            assert!(
                style.unit.as_deref().and_then(Unit::parse).is_some(),
                "{id}"
            );
            assert!(
                ["en", "fr", "de", "it", "es"]
                    .iter()
                    .all(|it| style.name.contains_key(*it)),
                "{id}"
            );
        }
        for (name, field) in &catalog.fields {
            if let Some(channel) = field.channel.as_deref().filter(|it| *it != "time") {
                assert!(catalog.channels.contains_key(channel), "{name}");
            }
        }
        for source in &catalog.imagery {
            let all = ["{z}", "{x}", "{y}"];
            assert!(all.iter().all(|it| source.url.contains(it)), "{source:?}");
            assert!(!source.credit.is_empty(), "{source:?}");
        }
    }

    #[test]
    fn others_go_over_it() {
        let own = r#"{
            "channels": { "speed": { "unit": "mph" }, "ride_height": { "name": { "en": "Ride height" } } },
            "fields": { "*.rh": { "channel": "ride_height", "unit": "mm" }, "gps.time": { "unit": "us" } },
            "devices": [{ "service": "_other._tcp", "port": 1, "protocol": "cornera-lan-1" }]
        }"#;
        let (catalog, unread) = Catalog::load([own, "{ broken"]);
        assert_eq!(unread, 1);
        let speed = &catalog.channels["speed"];
        assert_eq!(
            (speed.unit.as_deref(), speed.decimals),
            (Some("mph"), Some(1))
        );
        assert_eq!(
            catalog.field("any", "rh").channel.as_deref(),
            Some("ride_height")
        );
        let time = catalog.field("gps", "time");
        assert_eq!(
            (time.channel.as_deref(), time.unit.as_deref()),
            (Some("time"), Some("us"))
        );
        assert_eq!(
            catalog.field("any", "ride_height").channel.as_deref(),
            Some("ride_height")
        );
        assert_eq!(catalog.field("any", "other").channel, None);
        assert_eq!(catalog.devices.len(), 2);
    }
}
