//! Calculated channels: small formulas over recorded channels that know their
//! units. See `docs/maths.md` for the language.

mod eval;
mod functions;
mod parse;

pub use eval::{Context, Found, evaluate};
pub use functions::NAMES as FUNCTIONS;

use serde::{Deserialize, Serialize};

/// A formula of a user.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Formula {
    /// How other formulas call it. Its channel is "math." and this.
    pub name: String,
    pub text: String,
}

/// A number that belongs to a vehicle, such as its mass.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Constant {
    pub name: String,
    pub value: f64,
    pub unit: String,
}

/// What is wrong with a formula, and where: in UTF-16 units from its beginning,
/// as text fields count.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Mistake {
    pub at: usize,
    pub problem: Problem,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Problem {
    Empty,
    Unexpected {
        text: String,
    },
    /// The formula ends too early.
    Unfinished,
    UnknownUnit {
        text: String,
    },
    UnknownFunction {
        name: String,
    },
    /// Not in this session. The formula itself may be fine.
    MissingChannel {
        name: String,
    },
    /// It needs itself, maybe through another formula.
    Circle {
        name: String,
    },
    Arguments {
        function: String,
        wanted: String,
    },
    /// The units of two values do not go together.
    Units {
        left: String,
        right: String,
    },
    /// A function wants another unit.
    WantsUnit {
        function: String,
        wanted: String,
        found: String,
    },
    NotAChannel,
    NotANumber {
        function: String,
    },
}

impl Problem {
    pub fn at(self, at: usize) -> Mistake {
        Mistake { at, problem: self }
    }
}
