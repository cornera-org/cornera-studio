//! Physical units: reading "km/h", converting between units, and checking that
//! a calculation does not add metres to seconds.

/// Powers of metre, second, kilogram, kelvin and ampere. Angles have none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Dimension(pub [i8; 5]);

/// Their symbols, in the order that people write them.
const NAMES: [(usize, &str); 5] = [(2, "kg"), (0, "m"), (1, "s"), (3, "K"), (4, "A")];

impl Dimension {
    pub const NONE: Self = Self([0; 5]);
    pub const TIME: Self = Self([0, 1, 0, 0, 0]);
    pub const FREQUENCY: Self = Self([0, -1, 0, 0, 0]);

    pub fn times(self, other: Self) -> Self {
        self.plus(other, 1)
    }

    pub fn per(self, other: Self) -> Self {
        self.plus(other, -1)
    }

    fn plus(mut self, other: Self, factor: i8) -> Self {
        for (power, more) in self.0.iter_mut().zip(other.0) {
            *power += more * factor;
        }
        self
    }

    pub fn power(mut self, exponent: i8) -> Self {
        self.0.iter_mut().for_each(|power| *power *= exponent);
        self
    }

    /// Of a square root. Nothing for half a metre-power.
    pub fn root(mut self) -> Option<Self> {
        if self.0.iter().any(|power| power % 2 != 0) {
            return None;
        }
        self.0.iter_mut().for_each(|power| *power /= 2);
        Some(self)
    }

    /// The SI unit, as [`Unit::parse`] reads it.
    pub fn symbol(self) -> String {
        let part = |sign: i8| {
            let factors = NAMES
                .iter()
                .filter_map(|(index, name)| match self.0[*index] * sign {
                    ..=0 => None,
                    1 => Some((*name).to_owned()),
                    power => Some(format!("{name}^{power}")),
                });
            factors.collect::<Vec<_>>()
        };
        let (above, below) = (part(1), part(-1));
        let above = if above.is_empty() && !below.is_empty() {
            "1".to_owned()
        } else {
            above.join("*")
        };
        below.iter().fold(above, |text, it| text + "/" + it)
    }
}

/// A unit: `value * scale + offset` is the value in SI units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Unit {
    pub dimension: Dimension,
    pub scale: f64,
    pub offset: f64,
}

type Definition = (&'static str, [i8; 5], f64, f64);

const RADIANS: f64 = std::f64::consts::PI / 180.0;
/// Standard gravity, in m/s².
pub const GRAVITY: f64 = 9.80665;

/// Symbol, powers, scale and offset.
#[rustfmt::skip]
const UNITS: &[Definition] = &[
    ("m", [1, 0, 0, 0, 0], 1.0, 0.0),
    ("km", [1, 0, 0, 0, 0], 1000.0, 0.0),
    ("cm", [1, 0, 0, 0, 0], 0.01, 0.0),
    ("mm", [1, 0, 0, 0, 0], 0.001, 0.0),
    ("mi", [1, 0, 0, 0, 0], 1609.344, 0.0),
    ("ft", [1, 0, 0, 0, 0], 0.3048, 0.0),
    ("in", [1, 0, 0, 0, 0], 0.0254, 0.0),
    ("s", [0, 1, 0, 0, 0], 1.0, 0.0),
    ("ms", [0, 1, 0, 0, 0], 0.001, 0.0),
    ("us", [0, 1, 0, 0, 0], 1e-6, 0.0),
    ("min", [0, 1, 0, 0, 0], 60.0, 0.0),
    ("h", [0, 1, 0, 0, 0], 3600.0, 0.0),
    ("Hz", [0, -1, 0, 0, 0], 1.0, 0.0),
    ("rpm", [0, -1, 0, 0, 0], std::f64::consts::PI / 30.0, 0.0),
    ("kg", [0, 0, 1, 0, 0], 1.0, 0.0),
    ("lb", [0, 0, 1, 0, 0], 0.453_592_37, 0.0),
    ("rad", [0; 5], 1.0, 0.0),
    ("deg", [0; 5], RADIANS, 0.0),
    ("°", [0; 5], RADIANS, 0.0),
    ("%", [0; 5], 0.01, 0.0),
    ("km/h", [1, -1, 0, 0, 0], 1.0 / 3.6, 0.0),
    ("mph", [1, -1, 0, 0, 0], 0.44704, 0.0),
    ("g", [1, -2, 0, 0, 0], GRAVITY, 0.0),
    ("N", [1, -2, 1, 0, 0], 1.0, 0.0),
    ("kN", [1, -2, 1, 0, 0], 1000.0, 0.0),
    ("Nm", [2, -2, 1, 0, 0], 1.0, 0.0),
    ("J", [2, -2, 1, 0, 0], 1.0, 0.0),
    ("kJ", [2, -2, 1, 0, 0], 1000.0, 0.0),
    ("W", [2, -3, 1, 0, 0], 1.0, 0.0),
    ("kW", [2, -3, 1, 0, 0], 1000.0, 0.0),
    ("hp", [2, -3, 1, 0, 0], 745.699_872, 0.0),
    ("Pa", [-1, -2, 1, 0, 0], 1.0, 0.0),
    ("kPa", [-1, -2, 1, 0, 0], 1000.0, 0.0),
    ("bar", [-1, -2, 1, 0, 0], 1e5, 0.0),
    ("psi", [-1, -2, 1, 0, 0], 6894.757, 0.0),
    ("A", [0, 0, 0, 0, 1], 1.0, 0.0),
    ("V", [2, -3, 1, 0, -1], 1.0, 0.0),
    ("mV", [2, -3, 1, 0, -1], 0.001, 0.0),
    ("K", [0, 0, 0, 1, 0], 1.0, 0.0),
    ("°C", [0, 0, 0, 1, 0], 1.0, 273.15),
    ("°F", [0, 0, 0, 1, 0], 5.0 / 9.0, 459.67 * 5.0 / 9.0),
];

/// Units that people choose from for a channel, by what they measure.
const CHOICES: &[&[&str]] = &[
    &["km/h", "mph", "m/s"],
    &["g", "m/s²"],
    &["°C", "°F"],
    &["m", "km", "ft", "mi"],
    &["mm", "cm", "in"],
    &["bar", "psi", "kPa"],
    &["kW", "hp"],
    &["°", "rad"],
    &["°/s", "rad/s"],
    &["V", "mV"],
    &["Nm"],
    &["s", "ms", "min"],
];

impl Unit {
    pub const NONE: Self = Self {
        dimension: Dimension::NONE,
        scale: 1.0,
        offset: 0.0,
    };

    /// Reads a unit such as "km/h", "m/s²", "deg/s" or "kg*m^2".
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        if text.is_empty() || text == "1" {
            return Some(Self::NONE);
        }
        if let Some(known) = find(text) {
            return Some(known);
        }
        let mut whole = Self::NONE;
        let mut rest = text;
        let mut divide = false;
        loop {
            let end = rest.find(['/', '*', '·']).unwrap_or(rest.len());
            let (factor, after) = rest.split_at(end);
            if !(factor == "1" && !divide) {
                let part = parse_factor(factor)?;
                let sign = if divide { -1 } else { 1 };
                whole.dimension = whole.dimension.times(part.dimension.power(sign));
                whole.scale *= part.scale.powi(i32::from(sign));
            }
            let Some(operator) = after.chars().next() else {
                return Some(whole);
            };
            divide = operator == '/';
            rest = &after[operator.len_utf8()..];
        }
    }

    pub fn to_si(self, value: f64) -> f64 {
        value * self.scale + self.offset
    }

    pub fn from_si(self, value: f64) -> f64 {
        (value - self.offset) / self.scale
    }

    /// The factor and offset that turn a value in this unit into another one.
    pub fn conversion(self, to: Self) -> Option<(f64, f64)> {
        (self.dimension == to.dimension)
            .then_some((self.scale / to.scale, (self.offset - to.offset) / to.scale))
    }
}

fn find(symbol: &str) -> Option<Unit> {
    let &(_, powers, scale, offset) = UNITS.iter().find(|it| it.0 == symbol)?;
    Some(Unit {
        dimension: Dimension(powers),
        scale,
        offset,
    })
}

/// A symbol with a power: "s", "s²" or "s^2".
fn parse_factor(text: &str) -> Option<Unit> {
    let (symbol, power) = if let Some((symbol, power)) = text.split_once('^') {
        (symbol, power.parse().ok()?)
    } else if let Some(symbol) = text.strip_suffix('²') {
        (symbol, 2)
    } else if let Some(symbol) = text.strip_suffix('³') {
        (symbol, 3)
    } else {
        (text, 1)
    };
    let unit = find(symbol)?;
    Some(Unit {
        dimension: unit.dimension.power(power),
        scale: unit.scale.powi(i32::from(power)),
        // In a product, a degree Celsius is a difference.
        offset: 0.0,
    })
}

/// Other units for values in this one, itself first.
pub fn choices(symbol: &str) -> Vec<&str> {
    let mut found = vec![symbol];
    if let Some(group) = CHOICES.iter().find(|group| group.contains(&symbol)) {
        found.extend(group.iter().filter(|it| **it != symbol));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn convert(value: f64, from: &str, to: &str) -> f64 {
        let (from, to) = (Unit::parse(from).unwrap(), Unit::parse(to).unwrap());
        let (scale, offset) = from.conversion(to).unwrap();
        let direct = to.from_si(from.to_si(value));
        assert!((value * scale + offset - direct).abs() < 1e-9);
        direct
    }

    #[test]
    fn converts() {
        assert!((convert(100.0, "km/h", "m/s") - 27.777_777).abs() < 1e-5);
        assert!((convert(100.0, "°C", "°F") - 212.0).abs() < 1e-9);
        assert!((convert(1.0, "g", "m/s²") - GRAVITY).abs() < 1e-12);
        assert!((convert(180.0, "deg/s", "rad/s") - std::f64::consts::PI).abs() < 1e-12);
        assert!((convert(3.0, "kg*m^2/s^3", "W") - 3.0).abs() < 1e-12);
    }

    #[test]
    fn refuses_what_it_does_not_know() {
        for text in ["furlong", "m/", "m//s", "^2", "m^x"] {
            assert_eq!(Unit::parse(text), None, "{text}");
        }
        let (metre, second) = (Unit::parse("m").unwrap(), Unit::parse("s").unwrap());
        assert_eq!(metre.conversion(second), None);
    }

    #[test]
    fn names_what_it_reads() {
        for text in ["m/s^2", "kg*m^2/s^3", "1/s", "m", ""] {
            assert_eq!(Unit::parse(text).unwrap().dimension.symbol(), text);
        }
    }

    #[test]
    fn choices_measure_the_same() {
        for group in CHOICES {
            let first = Unit::parse(group[0]).unwrap();
            for symbol in *group {
                let other = Unit::parse(symbol).unwrap();
                assert!(first.conversion(other).is_some(), "{symbol}");
            }
        }
    }
}
