use thiserror::Error;

use crate::{Decimal, Tidy};

/// How deep brackets may be nested.
const DEEPEST: u32 = 64;

/// Why a formula has no result.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum FormulaError {
    /// It breaks off or continues with something unexpected at this byte.
    #[error("can't be read from character {}", .0 + 1)]
    Unexpected(usize),
    /// The name at this byte is neither a constant nor a function.
    #[error("unknown name at character {}", .0 + 1)]
    UnknownName(usize),
    /// The result is infinite or undefined, such as a division by zero.
    #[error("has no result")]
    NoNumber,
}

/// Works out what somebody types, such as `10,5` or `-1/3 * cos(rad(30))`: like [`evaluate`], but nothing is lost when
/// whole numbers are divided, and a comma is a decimal point, except between the two numbers for `atan2`.
pub fn calculate(formula: &str) -> Result<Decimal, FormulaError> {
    typed_number(formula).map_or_else(|| worked_out(formula, &|_| None, Arithmetic::Usual), Ok)
}

/// The number that somebody types with a point or a comma. Nothing is calculated, so all digits are meant.
pub fn typed_number(text: &str) -> Option<Decimal> {
    text.trim().replacen(',', ".", 1).parse().ok()
}

/// Works out a formula in a file, such as `(3 + 1) / 8.0` or `10 * cos(rad(30))`.
///
/// It follows the arithmetic of Java, which existing files were written for: whole numbers stay whole, so
/// `1 / 2` is 0 and `1 / 2.0` is 0.5. Known are `+ - * / %`, comparisons, `a ? b : c`, brackets, `PI`, `sin`,
/// `cos`, `tan`, `asin`, `acos`, `atan`, `atan2`, `sqrt`, `log`, `log10`, `abs`, `signum`, `round`,
/// `toDegrees` or `deg`, `toRadians` or `rad`, and every name `constant` has a value for.
pub fn evaluate(formula: &str, constant: &dyn Fn(&str) -> Option<Decimal>) -> Result<Decimal, FormulaError> {
    if let Ok(number) = formula.trim().parse() {
        return Ok(number); // Nothing is calculated, so all digits are meant.
    }
    worked_out(formula, constant, Arithmetic::Java)
}

/// How formulas are read.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Arithmetic {
    /// Whole numbers stay whole.
    Java,
    /// As people calculate.
    Usual,
}

fn worked_out(
    formula: &str,
    constant: &dyn Fn(&str) -> Option<Decimal>,
    arithmetic: Arithmetic,
) -> Result<Decimal, FormulaError> {
    let mut reader = Reader { text: formula, at: 0, depth: 0, constant, arithmetic, is_first_of_two: false };
    let value = reader.choice()?;
    reader.skip_space();
    if reader.at < formula.len() {
        return Err(FormulaError::Unexpected(reader.at));
    }
    match value {
        Value::Whole(value) => Ok(Decimal::from(value)),
        Value::Long(value) => Ok(Decimal::new(value.into(), 0)),
        // The shortest spelling that means this float, as people would write it.
        Value::Real(value) if value.is_finite() => Ok(value.to_string().parse().unwrap_or(Decimal::ZERO)),
        Value::Real(_) => Err(FormulaError::NoNumber),
    }
    .map(|value| value.tidy(Tidy::Usual))
}

#[derive(Clone, Copy)]
enum Value {
    Whole(i32),
    Long(i64),
    Real(f64),
}

impl Value {
    fn real(self) -> f64 {
        match self {
            Self::Whole(value) => value.into(),
            Self::Long(value) => value as f64,
            Self::Real(value) => value,
        }
    }

    /// Applies an operation in the narrowest kind of number that holds both sides.
    fn with(self, other: Self, (_, whole, long, real): &Operation) -> Result<Self, FormulaError> {
        let result = match (self, other) {
            (Self::Whole(a), Self::Whole(b)) => whole(a, b).map(Self::Whole),
            (Self::Whole(a), Self::Long(b)) => long(a.into(), b).map(Self::Long),
            (Self::Long(a), Self::Whole(b)) => long(a, b.into()).map(Self::Long),
            (Self::Long(a), Self::Long(b)) => long(a, b).map(Self::Long),
            _ => Some(Self::Real(real(self.real(), other.real()))),
        };
        result.ok_or(FormulaError::NoNumber)
    }
}

/// The sign between two values, and what it does to each kind of number.
type Operation = (&'static str, fn(i32, i32) -> Option<i32>, fn(i64, i64) -> Option<i64>, fn(f64, f64) -> f64);

struct Reader<'a> {
    text: &'a str,
    at: usize,
    depth: u32,
    constant: &'a dyn Fn(&str) -> Option<Decimal>,
    arithmetic: Arithmetic,
    /// Whether a comma ends the number here.
    is_first_of_two: bool,
}

impl Reader<'_> {
    fn skip_space(&mut self) {
        let rest = &self.text[self.at..];
        self.at += rest.len() - rest.trim_start().len();
    }

    fn take(&mut self, symbol: &str) -> bool {
        self.skip_space();
        let found = self.text[self.at..].starts_with(symbol);
        if found {
            self.at += symbol.len();
        }
        found
    }

    fn expect(&mut self, symbol: &str) -> Result<(), FormulaError> {
        if self.take(symbol) { Ok(()) } else { Err(FormulaError::Unexpected(self.at)) }
    }

    fn choice(&mut self) -> Result<Value, FormulaError> {
        self.depth += 1;
        if self.depth > DEEPEST {
            return Err(FormulaError::Unexpected(self.at));
        }
        let left = self.sum()?;
        type Comparison = (&'static str, fn(f64, f64) -> bool);
        const COMPARISONS: [Comparison; 6] = [
            ("<=", |a, b| a <= b),
            (">=", |a, b| a >= b),
            ("==", |a, b| a == b),
            ("!=", |a, b| a != b),
            ("<", |a, b| a < b),
            (">", |a, b| a > b),
        ];
        let comparison = COMPARISONS.iter().find(|(symbol, _)| self.take(symbol));
        let result = if let Some((_, holds)) = comparison {
            let right = self.sum()?;
            self.expect("?")?;
            let yes = self.choice()?;
            self.expect(":")?;
            let no = self.choice()?;
            if holds(left.real(), right.real()) { yes } else { no }
        } else {
            left
        };
        self.depth -= 1;
        Ok(result)
    }

    fn sum(&mut self) -> Result<Value, FormulaError> {
        const SUMS: [Operation; 2] = [
            ("+", |a, b| Some(a.wrapping_add(b)), |a, b| Some(a.wrapping_add(b)), |a, b| a + b),
            ("-", |a, b| Some(a.wrapping_sub(b)), |a, b| Some(a.wrapping_sub(b)), |a, b| a - b),
        ];
        const PRODUCTS: [Operation; 3] = [
            ("*", |a, b| Some(a.wrapping_mul(b)), |a, b| Some(a.wrapping_mul(b)), |a, b| a * b),
            ("/", i32::checked_div, i64::checked_div, |a, b| a / b),
            ("%", i32::checked_rem, i64::checked_rem, |a, b| a % b),
        ];
        self.chain(&SUMS, |reader| reader.chain(&PRODUCTS, Self::signed))
    }

    /// Values with some operations between them, from the left to the right.
    fn chain(
        &mut self,
        operations: &[Operation],
        value: fn(&mut Self) -> Result<Value, FormulaError>,
    ) -> Result<Value, FormulaError> {
        let mut result = value(self)?;
        while let Some(operation) = operations.iter().find(|(sign, ..)| self.take(sign)) {
            result = result.with(value(self)?, operation)?;
        }
        Ok(result)
    }

    fn signed(&mut self) -> Result<Value, FormulaError> {
        let mut negative = false;
        loop {
            if self.take("-") {
                negative = !negative;
            } else if !self.take("+") {
                break;
            }
        }
        let value = self.single()?;
        if !negative {
            return Ok(value);
        }
        Ok(match value {
            Value::Whole(value) => Value::Whole(value.wrapping_neg()),
            Value::Long(value) => Value::Long(value.wrapping_neg()),
            Value::Real(value) => Value::Real(-value),
        })
    }

    fn single(&mut self) -> Result<Value, FormulaError> {
        if self.take("(") {
            let value = self.choice()?;
            self.expect(")")?;
            return Ok(value);
        }
        self.skip_space();
        let start = self.at;
        let rest = &self.text[start..];
        match rest.chars().next() {
            Some('0'..='9' | '.') => self.number(rest),
            Some(first) if first.is_alphabetic() || first == '_' => {
                let length = rest.find(|c: char| !c.is_alphanumeric() && c != '_').unwrap_or(rest.len());
                self.at += length;
                self.named(&rest[..length], start)
            }
            _ => Err(FormulaError::Unexpected(start)),
        }
    }

    fn number(&mut self, rest: &str) -> Result<Value, FormulaError> {
        let start = self.at;
        let bytes = rest.as_bytes();
        let count = |from: usize| bytes[from..].iter().take_while(|byte| byte.is_ascii_digit()).count();
        let is_usual = self.arithmetic == Arithmetic::Usual;
        let mut end = count(0);
        match bytes.get(end) {
            Some(b'.') => end += 1 + count(end + 1),
            Some(b',') if is_usual && !self.is_first_of_two => end += 1 + count(end + 1),
            _ => {}
        }
        if let Some(b'e' | b'E') = bytes.get(end) {
            let sign = usize::from(matches!(bytes.get(end + 1), Some(b'+' | b'-')));
            let exponent = count((end + 1 + sign).min(bytes.len()));
            if exponent > 0 {
                end += 1 + sign + exponent;
            }
        }
        let text = &*rest[..end].replace(',', ".");
        let suffix = bytes.get(end).map(u8::to_ascii_lowercase);
        self.at += end + usize::from(matches!(suffix, Some(b'l' | b'd' | b'f')));
        let is_whole = !is_usual && text.bytes().all(|byte| byte.is_ascii_digit());
        let value = match suffix {
            Some(b'l') if is_whole => text.parse().ok().map(Value::Long),
            Some(b'f') => text.parse::<f32>().ok().map(|value| Value::Real(value.into())),
            Some(b'd') => text.parse().ok().map(Value::Real),
            _ if is_whole => text.parse().ok().map(Value::Whole),
            _ => text.parse().ok().map(Value::Real),
        };
        value.ok_or(FormulaError::Unexpected(start))
    }

    fn named(&mut self, name: &str, start: usize) -> Result<Value, FormulaError> {
        if !self.take("(") {
            if let Some(value) = (self.constant)(name) {
                return Ok(Value::Real(value.to_f64()));
            }
            return if name == "PI" {
                Ok(Value::Real(std::f64::consts::PI))
            } else {
                Err(FormulaError::UnknownName(start))
            };
        }
        let is_first = std::mem::replace(&mut self.is_first_of_two, name == "atan2");
        let value = self.choice()?;
        self.is_first_of_two = false;
        let x = value.real();
        let result = match name {
            "sin" => x.sin(),
            "cos" => x.cos(),
            "tan" => x.tan(),
            "asin" => x.asin(),
            "acos" => x.acos(),
            "atan" => x.atan(),
            "atan2" => {
                self.expect(",")?;
                x.atan2(self.choice()?.real())
            }
            "sqrt" => x.sqrt(),
            "log" => x.ln(),
            "log10" => x.log10(),
            "toDegrees" | "deg" => x * (180.0 / std::f64::consts::PI),
            "toRadians" | "rad" => x * (std::f64::consts::PI / 180.0),
            "signum" => {
                if x == 0.0 {
                    x
                } else {
                    x.signum()
                }
            }
            "abs" | "round" => x,
            _ => return Err(FormulaError::UnknownName(start)),
        };
        self.expect(")")?;
        self.is_first_of_two = is_first;
        Ok(match (name, value) {
            ("abs", Value::Whole(value)) => Value::Whole(value.wrapping_abs()),
            ("abs", Value::Long(value)) => Value::Long(value.wrapping_abs()),
            ("abs", Value::Real(value)) => Value::Real(value.abs()),
            ("round", Value::Real(value)) => Value::Long((value + 0.5).floor() as i64),
            ("round", value) => Value::Long(value.real() as i64),
            _ => Value::Real(result),
        })
    }
}
