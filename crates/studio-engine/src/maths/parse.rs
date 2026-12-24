use super::{Mistake, Problem};
use crate::units::Unit;

/// A part of a formula, and where it begins.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub at: usize,
    pub kind: Kind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Number(f64, Unit),
    Name(String),
    Not(Box<Node>),
    Minus(Box<Node>),
    Binary(Operator, Box<Node>, Box<Node>),
    Call(String, Vec<Node>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operator {
    Or,
    And,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
    Equal,
    NotEqual,
    Plus,
    Minus,
    Times,
    Per,
    Power,
}

#[derive(Debug, PartialEq)]
pub struct Program {
    /// Names for parts, in order.
    pub steps: Vec<(String, Node)>,
    pub result: Node,
    /// The unit that the result is wanted in.
    pub unit: Option<(usize, String)>,
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Number(f64, Unit),
    Name(String),
    Sign(&'static str),
}

const SIGNS: &[&str] = &[
    "<=", ">=", "==", "!=", "<", ">", "=", "+", "-", "*", "/", "^", "(", ")", ",",
];

fn is_name(letter: char) -> bool {
    letter.is_alphanumeric() || letter == '_' || letter == '.'
}

/// Where the first letter that is not wanted comes.
fn while_true(text: &str, wanted: impl Fn(char) -> bool) -> usize {
    text.find(|it| !wanted(it)).unwrap_or(text.len())
}

/// The unit right after a number: the longest text that is one. "2 s/x" is 2
/// seconds per x.
fn unit_after(text: &str) -> Option<(usize, Unit)> {
    let gap = while_true(text, |it| it == ' ');
    let rest = &text[gap..];
    let begins = rest.starts_with(|it: char| it.is_alphabetic() || it == '°' || it == '%');
    if !begins {
        return None;
    }
    let mut end = while_true(rest, |it| it.is_alphanumeric() || "°%²³^/*·".contains(it));
    while end > 0 {
        // Not the beginning of a longer name.
        let whole = !rest[end..].starts_with(is_name) || rest[..end].ends_with('%');
        if whole && let Some(unit) = Unit::parse(&rest[..end]) {
            return Some((gap + end, unit));
        }
        end = rest[..end].rfind(['/', '*', '·']).unwrap_or(0);
    }
    None
}

fn tokens(line: &str, start: usize) -> Result<Vec<(usize, Token)>, Mistake> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(letter) = line[at..].chars().next() {
        let rest = &line[at..];
        let position = start + at;
        if letter.is_whitespace() {
            at += letter.len_utf8();
        } else if letter == '#' {
            break;
        } else if letter.is_ascii_digit() || letter == '.' {
            let end = while_true(rest, |it| it.is_ascii_digit() || it == '.');
            let unexpected = || Problem::Unexpected {
                text: rest[..end].to_owned(),
            };
            let value = rest[..end].parse().map_err(|_| unexpected().at(position))?;
            let (length, unit) = unit_after(&rest[end..]).unwrap_or((0, Unit::NONE));
            found.push((position, Token::Number(value, unit)));
            at += end + length;
        } else if is_name(letter) {
            let end = while_true(rest, is_name);
            found.push((position, Token::Name(rest[..end].to_owned())));
            at += end;
        } else if let Some(sign) = SIGNS.iter().find(|it| rest.starts_with(**it)) {
            found.push((position, Token::Sign(sign)));
            at += sign.len();
        } else {
            let text = letter.to_string();
            return Err(Problem::Unexpected { text }.at(position));
        }
    }
    Ok(found)
}

struct Parser {
    tokens: Vec<(usize, Token)>,
    next: usize,
    end: usize,
}

/// Operators by how tightly they bind, the loosest first.
const LEVELS: &[&[(&str, Operator)]] = &[
    &[("or", Operator::Or)],
    &[("and", Operator::And)],
    &[
        ("<=", Operator::LessOrEqual),
        (">=", Operator::GreaterOrEqual),
        ("<", Operator::Less),
        (">", Operator::Greater),
        ("==", Operator::Equal),
        ("!=", Operator::NotEqual),
    ],
    &[("+", Operator::Plus), ("-", Operator::Minus)],
    &[("*", Operator::Times), ("/", Operator::Per)],
];

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.next).map(|it| &it.1)
    }

    fn at(&self) -> usize {
        self.tokens.get(self.next).map_or(self.end, |it| it.0)
    }

    fn eat(&mut self, sign: &str) -> bool {
        let found = match self.peek() {
            Some(Token::Sign(it)) => *it == sign,
            Some(Token::Name(it)) => it == sign,
            _ => false,
        };
        self.next += usize::from(found);
        found
    }

    fn want(&mut self, sign: &str) -> Result<(), Mistake> {
        if self.eat(sign) {
            Ok(())
        } else {
            Err(self.unexpected())
        }
    }

    fn unexpected(&self) -> Mistake {
        let text = match self.peek() {
            None => return Problem::Unfinished.at(self.end),
            Some(Token::Number(it, _)) => it.to_string(),
            Some(Token::Name(it)) => it.clone(),
            Some(Token::Sign(it)) => (*it).to_owned(),
        };
        Problem::Unexpected { text }.at(self.at())
    }

    fn expression(&mut self, level: usize) -> Result<Node, Mistake> {
        let Some(operators) = LEVELS.get(level) else {
            return self.unary();
        };
        // It takes a whole comparison: not a > b.
        let at = self.at();
        if level == 2 && self.eat("not") {
            let kind = Kind::Not(Box::new(self.expression(level)?));
            return Ok(Node { at, kind });
        }
        let mut left = self.expression(level + 1)?;
        loop {
            let at = self.at();
            let Some(&(_, operator)) = operators.iter().find(|it| self.eat(it.0)) else {
                return Ok(left);
            };
            let right = self.expression(level + 1)?;
            let kind = Kind::Binary(operator, Box::new(left), Box::new(right));
            left = Node { at, kind };
        }
    }

    fn unary(&mut self) -> Result<Node, Mistake> {
        let at = self.at();
        if self.eat("-") {
            let kind = Kind::Minus(Box::new(self.unary()?));
            return Ok(Node { at, kind });
        }
        let base = self.atom()?;
        let at = self.at();
        if self.eat("^") {
            let kind = Kind::Binary(Operator::Power, Box::new(base), Box::new(self.unary()?));
            return Ok(Node { at, kind });
        }
        Ok(base)
    }

    fn atom(&mut self) -> Result<Node, Mistake> {
        let at = self.at();
        if self.eat("(") {
            let inside = self.expression(0)?;
            self.want(")")?;
            return Ok(inside);
        }
        let kind = match self.peek().cloned() {
            Some(Token::Number(value, unit)) => {
                self.next += 1;
                Kind::Number(value, unit)
            }
            Some(Token::Name(name)) if !["and", "or", "in", "not"].contains(&name.as_str()) => {
                self.next += 1;
                if self.eat("(") {
                    Kind::Call(name, self.arguments()?)
                } else {
                    Kind::Name(name)
                }
            }
            _ => return Err(self.unexpected()),
        };
        Ok(Node { at, kind })
    }

    fn arguments(&mut self) -> Result<Vec<Node>, Mistake> {
        let mut found = Vec::new();
        if self.eat(")") {
            return Ok(found);
        }
        loop {
            found.push(self.expression(0)?);
            if self.eat(")") {
                return Ok(found);
            }
            self.want(",")?;
        }
    }
}

/// Splits off "in km/h" at the end of a line.
fn split_unit(line: &str) -> (&str, Option<(usize, &str)>) {
    let line = line.split('#').next().unwrap_or_default();
    match line.rfind(" in ") {
        // An inch is a unit too: "3 in" has nothing after it.
        Some(at) if !line[at + 4..].trim().is_empty() => {
            let unit = &line[at + 4..];
            let gap = unit.len() - unit.trim_start().len();
            (&line[..at], Some((at + 4 + gap, unit.trim())))
        }
        _ => (line, None),
    }
}

/// Lines give names to parts. The last one, with or without the word "result",
/// is the result.
pub fn parse(text: &str) -> Result<Program, Mistake> {
    let mut steps = Vec::new();
    let mut result: Option<(Node, Option<(usize, String)>)> = None;
    let mut start = 0;
    for line in text.split('\n') {
        let (formula, unit) = split_unit(line);
        let mut parser = Parser {
            tokens: tokens(formula, start)?,
            next: 0,
            end: start + formula.trim_end().len(),
        };
        let line_start = start;
        start += line.len() + 1;
        if parser.tokens.is_empty() {
            continue;
        }
        if result.is_some() {
            return Err(parser.unexpected());
        }
        let assigns = matches!(
            parser.tokens.as_slice(),
            [(_, Token::Name(_)), (_, Token::Sign("=")), ..]
        );
        if assigns {
            let Token::Name(name) = parser.tokens[0].1.clone() else {
                unreachable!("just looked at it")
            };
            parser.next = 2;
            let value = parser.expression(0)?;
            if parser.peek().is_some() {
                return Err(parser.unexpected());
            }
            if let Some((at, text)) = unit {
                let text = text.to_owned();
                return Err(Problem::Unexpected { text }.at(line_start + at));
            }
            steps.push((name, value));
        } else {
            parser.eat("result");
            let value = parser.expression(0)?;
            if parser.peek().is_some() {
                return Err(parser.unexpected());
            }
            result = Some((value, unit.map(|(at, it)| (line_start + at, it.to_owned()))));
        }
    }
    // Only names: the last one is the result.
    let (result, unit) = match (result, steps.last()) {
        (Some(found), _) => found,
        (None, Some((name, _))) => {
            let kind = Kind::Name(name.clone());
            (Node { at: 0, kind }, None)
        }
        (None, None) => return Err(Problem::Empty.at(0)),
    };
    Ok(Program {
        steps,
        result,
        unit,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units_after_numbers() {
        assert_eq!(unit_after(" Hz)").map(|it| it.0), Some(3));
        assert_eq!(unit_after(" m/s² + 1").map(|it| it.0), Some(6));
        assert_eq!(unit_after(" s/x").map(|it| it.0), Some(2));
        assert_eq!(unit_after("%)").map(|it| it.0), Some(1));
        for text in [" * x", " mass", " and b", ", 2", "", " m_x"] {
            assert_eq!(unit_after(text), None, "{text}");
        }
    }

    #[test]
    fn binds_like_everyone_expects() {
        let binary = |text: &str| match parse(text).unwrap().result.kind {
            Kind::Binary(operator, ..) => operator,
            other => panic!("{other:?}"),
        };
        assert_eq!(binary("1 + 2 * 3"), Operator::Plus);
        assert_eq!(binary("a / b * c"), Operator::Times);
        assert_eq!(binary("a > 1 and b < 2 or c"), Operator::Or);
        assert_eq!(binary("2 ^ 3 ^ 2"), Operator::Power);
    }

    #[test]
    fn tells_where_the_mistake_is() {
        let mistake = |text: &str| parse(text).unwrap_err();
        assert_eq!(mistake("# nothing").problem, Problem::Empty);
        assert_eq!(mistake("a + "), Problem::Unfinished.at(3));
        assert_eq!(mistake("x = 1\nx $ 2").at, 8);
        assert_eq!(mistake("a\nb").at, 2);
        assert_eq!(mistake("min(a b)").at, 6);
    }

    #[test]
    fn the_wanted_unit() {
        let program = parse("a = 3 in\nresult a in mm # comment").unwrap();
        assert_eq!(program.unit, Some((21, "mm".into())));
        assert_eq!(program.steps.len(), 1);
    }
}
