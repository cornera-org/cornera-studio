//! The types that the window sees, for TypeScript.

use crate::{
    Error, Event, Request, SessionInfo, Start, Vehicle, devices, imagery, library, opened,
    receiving, updates,
};
use studio_engine::{Lap, World, catalog, corners, grid, maths, stats, track};
use ts_rs::{Config, TS};

pub fn definitions() -> String {
    let config = Config::new();
    let mut text = String::from("// Made by `just types` from the Rust code. Do not edit.\n");
    macro_rules! add {
        ($($name:ty),* $(,)?) => {
            $(text += &format!("\nexport {}\n", <$name as TS>::decl(&config));)*
        };
    }
    // Values that only the window knows.
    text += "\nexport type JsonValue = unknown;\n";
    add!(
        Request,
        Event,
        Error,
        Start,
        SessionInfo,
        Vehicle,
        library::Imported,
        devices::DeviceInfo,
        devices::RemoteInfo,
        devices::Progress,
        receiving::ReceiverInfo,
        updates::Release,
        opened::Part,
        opened::LapInfo,
        opened::ChannelInfo,
        opened::SessionDetail,
        Lap,
        grid::Axis,
        stats::Stats,
        corners::CornerReport,
        corners::Cause,
        track::Track,
        track::Corner,
        maths::Formula,
        maths::Constant,
        maths::Mistake,
        maths::Problem,
        catalog::Catalog,
        catalog::Style,
        catalog::Field,
        catalog::Device,
        catalog::Receiver,
        catalog::Converter,
        catalog::Imagery,
        imagery::Square,
        World,
    );
    // The comments leave spaces at the ends of lines.
    text.lines()
        .map(|it| it.trim_end().to_owned() + "\n")
        .collect()
}
