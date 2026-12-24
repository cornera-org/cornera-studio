use super::functions;
use super::parse::{Kind, Node, Operator, parse};
use super::{Constant, Mistake, Problem};
use crate::channel::{Channel, sample};
use crate::laps::Lap;
use crate::units::{Dimension, GRAVITY, Unit};
use std::collections::HashMap;
use std::sync::Arc;

/// What a formula can refer to.
pub struct Context<'a> {
    pub constants: &'a [Constant],
    pub laps: &'a [Lap],
    pub channel: &'a dyn Fn(&str) -> Found,
}

pub enum Found {
    Channel(Arc<Channel>),
    Missing,
    /// It is being worked out right now.
    Circle,
}

/// A value in SI units.
#[derive(Clone)]
pub(super) struct Quantity {
    pub data: Data,
    pub dimension: Dimension,
}

#[derive(Clone)]
pub(super) enum Data {
    Number(f64),
    Signal(Signal),
}

#[derive(Clone)]
pub(super) struct Signal {
    pub time: Arc<Vec<f64>>,
    pub values: Arc<Vec<f64>>,
    pub step: bool,
}

impl Quantity {
    pub fn number(value: f64, dimension: Dimension) -> Self {
        Self {
            data: Data::Number(value),
            dimension,
        }
    }
}

/// Calculates each sample of the values together. The one with the most samples
/// sets the rate, and the others are read in between theirs.
pub(super) fn each(parts: &[&Data], change: impl Fn(&[f64]) -> f64) -> Data {
    let signals = parts.iter().filter_map(|it| match it {
        Data::Signal(it) => Some(it),
        Data::Number(_) => None,
    });
    let step = signals.clone().all(|it| it.step);
    let Some(base) = signals.max_by_key(|it| it.time.len()) else {
        let numbers: Vec<f64> = parts
            .iter()
            .map(|it| match it {
                Data::Number(it) => *it,
                Data::Signal(_) => unreachable!("there is none"),
            })
            .collect();
        return Data::Number(change(&numbers));
    };
    let time = Arc::clone(&base.time);
    let columns: Vec<Result<f64, Arc<Vec<f64>>>> = parts
        .iter()
        .map(|it| match it {
            Data::Number(it) => Ok(*it),
            Data::Signal(it) if Arc::ptr_eq(&it.time, &time) => Err(Arc::clone(&it.values)),
            Data::Signal(it) => Err(sample(&it.time, &it.values, it.step, &time).into()),
        })
        .collect();
    let mut row = vec![0.0; parts.len()];
    let values: Vec<f64> = (0..time.len())
        .map(|index| {
            for (cell, column) in row.iter_mut().zip(&columns) {
                *cell = match column {
                    Ok(number) => *number,
                    Err(values) => values[index],
                };
            }
            change(&row)
        })
        .collect();
    Data::Signal(Signal {
        time,
        values: values.into(),
        step,
    })
}

struct Evaluator<'a> {
    context: &'a Context<'a>,
    names: HashMap<String, Quantity>,
}

impl Evaluator<'_> {
    fn node(&self, node: &Node) -> Result<Quantity, Mistake> {
        match &node.kind {
            Kind::Number(value, unit) => Ok(Quantity::number(unit.to_si(*value), unit.dimension)),
            Kind::Name(name) => self.name(name).map_err(|it| it.at(node.at)),
            Kind::Minus(inside) => {
                let inside = self.node(inside)?;
                Ok(Quantity {
                    data: each(&[&inside.data], |it| -it[0]),
                    ..inside
                })
            }
            Kind::Not(inside) => {
                let inside = self.node(inside)?;
                Ok(Quantity {
                    data: each(&[&inside.data], |it| f64::from(it[0] == 0.0)),
                    dimension: Dimension::NONE,
                })
            }
            Kind::Binary(Operator::Power, base, exponent) => self.power(node.at, base, exponent),
            Kind::Binary(operator, left, right) => {
                binary(*operator, &self.node(left)?, &self.node(right)?)
                    .map_err(|it| it.at(node.at))
            }
            Kind::Call(name, arguments) => {
                let arguments = arguments
                    .iter()
                    .map(|it| Ok((it.at, self.node(it)?)))
                    .collect::<Result<Vec<_>, Mistake>>()?;
                functions::call(name, node.at, &arguments, self.context.laps)
            }
        }
    }

    fn name(&self, name: &str) -> Result<Quantity, Problem> {
        if let Some(known) = self.names.get(name) {
            return Ok(known.clone());
        }
        if let Some(constant) = self.context.constants.iter().find(|it| it.name == name) {
            let unknown = || Problem::UnknownUnit {
                text: constant.unit.clone(),
            };
            let unit = Unit::parse(&constant.unit).ok_or_else(unknown)?;
            return Ok(Quantity::number(unit.to_si(constant.value), unit.dimension));
        }
        match name {
            "pi" => return Ok(Quantity::number(std::f64::consts::PI, Dimension::NONE)),
            "g" => return Ok(Quantity::number(GRAVITY, Dimension([1, -2, 0, 0, 0]))),
            _ => {}
        }
        let name = name.to_owned();
        let channel = match (self.context.channel)(&name) {
            Found::Channel(channel) => channel,
            Found::Missing => return Err(Problem::MissingChannel { name }),
            Found::Circle => return Err(Problem::Circle { name }),
        };
        // An unknown unit is a plain number.
        let unit = Unit::parse(&channel.unit).unwrap_or(Unit::NONE);
        let values = if unit == Unit::NONE {
            Arc::clone(&channel.values)
        } else {
            Arc::new(channel.values.iter().map(|it| unit.to_si(*it)).collect())
        };
        Ok(Quantity {
            data: Data::Signal(Signal {
                time: Arc::clone(&channel.time),
                values,
                step: channel.step,
            }),
            dimension: unit.dimension,
        })
    }

    /// With a unit, only whole powers make sense.
    fn power(&self, at: usize, base: &Node, exponent: &Node) -> Result<Quantity, Mistake> {
        let (base, power) = (self.node(base)?, self.node(exponent)?);
        let dimension = if base.dimension == Dimension::NONE {
            Dimension::NONE
        } else {
            match power.data {
                Data::Number(it) if it.fract() == 0.0 && it.abs() < 10.0 => {
                    base.dimension.power(it as i8)
                }
                _ => {
                    return Err(Problem::Units {
                        left: base.dimension.symbol(),
                        right: String::new(),
                    }
                    .at(at));
                }
            }
        };
        Ok(Quantity {
            data: each(&[&base.data, &power.data], |it| it[0].powf(it[1])),
            dimension,
        })
    }
}

fn binary(operator: Operator, left: &Quantity, right: &Quantity) -> Result<Quantity, Problem> {
    let truth = |it: bool| f64::from(it);
    let (a, b) = (left.dimension, right.dimension);
    let dimension = match operator {
        Operator::Times => a.times(b),
        Operator::Per => a.per(b),
        Operator::And | Operator::Or => Dimension::NONE,
        _ if a != b => {
            return Err(Problem::Units {
                left: a.symbol(),
                right: b.symbol(),
            });
        }
        Operator::Plus | Operator::Minus => a,
        _ => Dimension::NONE,
    };
    let parts = [&left.data, &right.data];
    let data = match operator {
        Operator::Plus => each(&parts, |it| it[0] + it[1]),
        Operator::Minus => each(&parts, |it| it[0] - it[1]),
        Operator::Times => each(&parts, |it| it[0] * it[1]),
        Operator::Per => each(&parts, |it| it[0] / it[1]),
        Operator::Less => each(&parts, |it| truth(it[0] < it[1])),
        Operator::LessOrEqual => each(&parts, |it| truth(it[0] <= it[1])),
        Operator::Greater => each(&parts, |it| truth(it[0] > it[1])),
        Operator::GreaterOrEqual => each(&parts, |it| truth(it[0] >= it[1])),
        Operator::Equal => each(&parts, |it| truth(it[0] == it[1])),
        Operator::NotEqual => each(&parts, |it| truth(it[0] != it[1])),
        Operator::And => each(&parts, |it| truth(it[0] != 0.0 && it[1] != 0.0)),
        Operator::Or => each(&parts, |it| truth(it[0] != 0.0 || it[1] != 0.0)),
        Operator::Power => unreachable!("has its own function"),
    };
    Ok(Quantity { data, dimension })
}

/// Works out a formula. Its channel has the given ID.
pub fn evaluate(id: &str, text: &str, context: &Context) -> Result<Channel, Mistake> {
    run(id, text, context).map_err(|it| Mistake {
        at: text[..it.at.min(text.len())].encode_utf16().count(),
        ..it
    })
}

fn run(id: &str, text: &str, context: &Context) -> Result<Channel, Mistake> {
    let program = parse(text)?;
    let mut evaluator = Evaluator {
        context,
        names: HashMap::new(),
    };
    for (name, node) in &program.steps {
        let value = evaluator.node(node)?;
        evaluator.names.insert(name.clone(), value);
    }
    let result = evaluator.node(&program.result)?;
    let Data::Signal(signal) = result.data else {
        return Err(Problem::NotAChannel.at(program.result.at));
    };
    let (unit, symbol) = match program.unit {
        None => (Unit::NONE, result.dimension.symbol()),
        Some((at, text)) => {
            let unknown = || Problem::UnknownUnit { text: text.clone() }.at(at);
            let unit = Unit::parse(&text).ok_or_else(unknown)?;
            if unit.dimension != result.dimension {
                return Err(Problem::Units {
                    left: result.dimension.symbol(),
                    right: text,
                }
                .at(at));
            }
            (unit, text.replace("deg", "°"))
        }
    };
    let values = if unit == Unit::NONE {
        signal.values
    } else {
        Arc::new(signal.values.iter().map(|it| unit.from_si(*it)).collect())
    };
    Ok(Channel {
        id: id.to_owned(),
        name: None,
        unit: symbol,
        step: signal.step,
        time: signal.time,
        values,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channel(id: &str, unit: &str, time: &[f64], values: &[f64]) -> Arc<Channel> {
        Arc::new(Channel {
            id: id.into(),
            name: None,
            unit: unit.into(),
            step: false,
            time: Arc::new(time.to_vec()),
            values: Arc::new(values.to_vec()),
        })
    }

    fn run(text: &str) -> Result<(Vec<f64>, String), Problem> {
        let channels = [
            channel("speed", "km/h", &[0.0, 1.0, 2.0], &[36.0, 72.0, 108.0]),
            channel("yaw_rate", "°/s", &[0.0, 0.5, 1.0, 1.5, 2.0], &[10.0; 5]),
            channel("temp", "°C", &[0.0, 1.0, 2.0], &[20.0, 30.0, 40.0]),
            channel("angle", "°", &[0.0, 1.0, 2.0], &[350.0, 10.0, 30.0]),
        ];
        let laps = [Lap {
            number: 1,
            start: 0.0,
            end: 1.5,
        }];
        let context = Context {
            constants: &[Constant {
                name: "mass".into(),
                value: 200.0,
                unit: "kg".into(),
            }],
            laps: &laps,
            channel: &|name| match name {
                "me" => Found::Circle,
                _ => channels
                    .iter()
                    .find(|it| it.id == name)
                    .map_or(Found::Missing, |it| Found::Channel(Arc::clone(it))),
            },
        };
        let found = evaluate("math.x", text, &context).map_err(|it| it.problem)?;
        Ok((
            found
                .values
                .iter()
                .map(|it| (it * 1e6).round() / 1e6)
                .collect(),
            found.unit,
        ))
    }

    #[test]
    fn the_example_of_the_manual() {
        let text = "# Lean angle from GPS speed and yaw rate\n\
                    yaw = lowpass(yaw_rate, 4 Hz)\n\
                    lean = atan(speed * yaw / g)\n\n\
                    result lean in deg";
        let (values, unit) = run(text).unwrap();
        assert_eq!((values.len(), unit.as_str()), (5, "°"));
        let expected = (20.0 * 10_f64.to_radians() / GRAVITY).atan().to_degrees();
        assert!((values[2] - expected).abs() < 1e-5);
    }

    #[test]
    fn keeps_track_of_units() {
        assert_eq!(
            run("speed").unwrap(),
            (vec![10.0, 20.0, 30.0], "m/s".into())
        );
        assert_eq!(run("derivative(speed)").unwrap().1, "m/s^2");
        let (power, _) = run("mass * derivative(speed) * speed in kW").unwrap();
        assert_eq!(power, [20.0, 40.0, 60.0]);
        assert_eq!(run("temp + 5 K in °C").unwrap().0, [25.0, 35.0, 45.0]);
        assert_eq!(run("sqrt(speed ^ 2)").unwrap().0, [10.0, 20.0, 30.0]);
        assert_eq!(
            run("speed + temp"),
            Err(Problem::Units {
                left: "m/s".into(),
                right: "K".into()
            })
        );
        assert_eq!(
            run("speed in bar"),
            Err(Problem::Units {
                left: "m/s".into(),
                right: "bar".into()
            })
        );
        assert!(matches!(run("sin(speed)"), Err(Problem::WantsUnit { .. })));
    }

    #[test]
    fn conditions_and_functions() {
        assert_eq!(
            run("if(speed > 60 km/h and not temp > 35 °C, 1, 0)")
                .unwrap()
                .0,
            [0.0, 1.0, 0.0]
        );
        assert_eq!(
            run("max(speed, 54 km/h) in km/h").unwrap().0,
            [54.0, 72.0, 108.0]
        );
        assert_eq!(
            run("unwrap(angle) in deg").unwrap().0,
            [350.0, 370.0, 390.0]
        );
        assert_eq!(
            run("integrate(speed)").unwrap(),
            (vec![0.0, 15.0, 40.0], "m".into())
        );
        assert_eq!(
            run("interp(speed, 0 m/s, 0, 20 m/s, 100 %) in %")
                .unwrap()
                .0,
            [50.0, 100.0, 100.0]
        );
        let (lap, _) = run("lap_max(speed)").unwrap();
        assert!(lap[0] == 20.0 && lap[1] == 20.0 && lap[2].is_nan());
        assert_eq!(run("delay(speed, 1 s)").unwrap().0, [10.0, 10.0, 20.0]);
    }

    #[test]
    fn says_what_is_wrong() {
        assert_eq!(
            run("rpm"),
            Err(Problem::MissingChannel { name: "rpm".into() })
        );
        assert_eq!(run("me"), Err(Problem::Circle { name: "me".into() }));
        assert_eq!(
            run("fly(speed)"),
            Err(Problem::UnknownFunction { name: "fly".into() })
        );
        assert_eq!(run("1 + 1"), Err(Problem::NotAChannel));
        assert!(matches!(
            run("lowpass(speed)"),
            Err(Problem::Arguments { .. })
        ));
        assert!(matches!(
            run("lowpass(speed, derivative(speed) / speed)"),
            Err(Problem::NotANumber { .. })
        ));
    }
}
