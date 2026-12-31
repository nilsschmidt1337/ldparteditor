use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::ops::{Add, Mul, Neg, Sub};
use std::str::FromStr;

use ethnum::{I256, U256};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Significant digits kept by arithmetic.
const DIGITS: u32 = 32;
/// Significant digits a number can hold at all.
const CAPACITY: u32 = 38;
/// The largest power of ten, up or down, a number can reach. Beyond it, it becomes zero or stays at the limit.
const LARGEST_SCALE: i32 = 1_000;

/// `mantissa / 10^scale`, with at most 38 significant digits.
///
/// Trailing zeros are kept, as `1.50` is a different spelling of `1.5`; comparing ignores them.
#[derive(Clone, Copy, Default, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
// Without gaps it takes 24 bytes instead of 32. Parts hold hundreds of thousands of these, and moving them all is mostly
// a matter of reaching the memory.
#[repr(Rust, packed(8))]
pub struct Decimal {
    mantissa: i128,
    scale: i32,
}

/// The text is not a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
#[error("not a number")]
pub struct ParseError;

impl Decimal {
    /// 0
    pub const ZERO: Self = Self::new(0, 0);
    /// 1
    pub const ONE: Self = Self::new(1, 0);
    /// 2
    pub const TWO: Self = Self::new(2, 0);
    /// The ratio of a circle's circumference to its diameter.
    pub const PI: Self = Self::new(31_415_926_535_897_932_384_626_433_832_795, 31);

    /// `mantissa / 10^scale`. A mantissa beyond 38 digits is not accepted by the compiler or saturates.
    pub const fn new(mantissa: i128, scale: i32) -> Self {
        Self { mantissa, scale }
    }

    /// How many digits stand behind the point, trailing zeros included. Negative for whole tens.
    pub const fn scale(self) -> i32 {
        self.scale
    }

    /// Whether the value is zero.
    pub const fn is_zero(self) -> bool {
        self.mantissa == 0
    }

    /// Whether the value is below zero.
    pub const fn is_negative(self) -> bool {
        self.mantissa < 0
    }

    /// The value without its sign.
    pub const fn abs(self) -> Self {
        Self::new(self.mantissa.abs(), self.scale)
    }

    /// The value of a float to 38 digits, or zero if it has none.
    pub fn from_f64(value: f64) -> Self {
        if value == 0.0 || !value.is_finite() {
            return Self::ZERO;
        }
        let bits = value.to_bits();
        let exponent = ((bits >> 52) & 0x7ff) as i32;
        let fraction = bits & ((1 << 52) - 1);
        let (mut mantissa, mut power) =
            if exponent == 0 { (fraction, -1074) } else { (fraction | (1 << 52), exponent - 1075) };
        let spare = mantissa.trailing_zeros();
        mantissa >>= spare;
        power += spare as i32;

        // m * 2^p = m * 5^-p / 10^-p; the wide number is shortened whenever it runs full.
        let (mut digits, mut scale) = (U256::from(mantissa), 0);
        let factor = if power < 0 { U256::new(5) } else { U256::new(2) };
        for _ in 0..power.unsigned_abs() {
            if digits.leading_zeros() < 4 {
                digits /= U256::new(10);
                scale -= 1;
            }
            digits *= factor;
        }
        scale += (-power).max(0);
        let result = Self::rounded(digits, scale, CAPACITY);
        if value < 0.0 { -result } else { result }
    }

    /// The nearest 64-bit float.
    pub fn to_f64(self) -> f64 {
        if self.mantissa.unsigned_abs() < 1 << 53 {
            // Both sides are exact floats, so one operation rounds once and correctly. Processors turn 64 bits into a
            // float much quicker than 128.
            let mantissa = self.mantissa as i64 as f64;
            if let Some(power) = FLOAT_POWERS[..=22].get(self.scale.unsigned_abs() as usize) {
                return if self.scale >= 0 { mantissa / power } else { mantissa * power };
            }
        }
        self.divided().unwrap_or_else(|| self.reparsed())
    }

    /// The nearest 64-bit float, unless that takes more than a division with twice the digits of a float.
    fn divided(self) -> Option<f64> {
        // Everything is calculated to at least 100 bits.
        const DOUBT: f64 = 1.0 / (1u128 << 98) as f64;
        let (above, above_rest) = split(self.mantissa);
        let (below, below_rest) = *SPLIT_POWERS.get(usize::try_from(self.scale).ok()?)?;
        let near = above / below;
        let (product, product_rest) = exact_product(near, below);
        let rest = (above - product) - product_rest + (above_rest - near * below_rest);
        let (rest, doubt) = (rest / below, near.abs() * DOUBT);
        let [least, most] = [near + (rest - doubt), near + (rest + doubt)];
        (least == most).then_some(near + rest)
    }

    /// The nearest 32-bit float.
    #[inline]
    pub fn to_f32(self) -> f32 {
        const HALFWAY: u64 = 1 << 28;
        // The mantissa, the power and the division are each rounded once, so together they are off by less.
        const DOUBT: u64 = 4;
        let Some(power) = FLOAT_POWERS.get(self.scale.unsigned_abs() as usize) else { return self.reparsed() };
        let mantissa = i64::try_from(self.mantissa).map_or(self.mantissa as f64, |short| short as f64);
        let near = if self.scale >= 0 { mantissa / power } else { mantissa * power };
        // Rounding again only goes wrong next to the middle between two 32-bit floats. The smallest ones have fewer
        // digits, and their middles are elsewhere.
        let is_clear = (near.to_bits() & (2 * HALFWAY - 1)).abs_diff(HALFWAY) > DOUBT;
        let is_usual = near == 0.0 || near.abs() >= f64::from(f32::MIN_POSITIVE);
        if is_clear && is_usual { near as f32 } else { self.reparsed() }
    }

    #[cold]
    fn reparsed<F: FromStr + Default>(self) -> F {
        format!("{}e{}", { self.mantissa }, -self.scale).parse().unwrap_or_default()
    }

    /// Rounded to this many digits behind the point, halves away from zero.
    pub fn round_places(self, places: i32) -> Self {
        if self.scale > places {
            Self::shortened(self.mantissa, self.scale, (self.scale - places) as u32)
        } else {
            let missing = (places - self.scale) as u32;
            let padded = power_of_ten(missing).and_then(|power| self.mantissa.checked_mul(power));
            padded.map_or(self, |mantissa| Self::new(mantissa, places))
        }
    }

    /// Without the zeros at its end.
    pub fn stripped(self) -> Self {
        if self.mantissa == 0 {
            return Self::ZERO;
        }
        let mut result = self;
        while result.mantissa % 10 == 0 {
            result = Self::new(result.mantissa / 10, result.scale - 1);
        }
        result
    }

    /// Adds the shortest plain spelling to a text: no exponent, no trailing zeros, no zero before the point.
    pub fn write_to<W: fmt::Write>(self, text: &mut W) -> fmt::Result {
        let mut memory = [0; MOST_DIGITS];
        let all = written(self.mantissa.unsigned_abs(), &mut memory);
        let digits = all.trim_end_matches('0');
        if digits.is_empty() {
            return text.write_str("0");
        }
        if self.mantissa < 0 {
            text.write_str("-")?;
        }
        let zeros = |text: &mut W, count| (0..count).try_for_each(|_| text.write_str("0"));
        let scale = self.scale - (all.len() - digits.len()) as i32;
        let places = scale.unsigned_abs() as usize;
        if scale <= 0 {
            text.write_str(digits)?;
            return zeros(text, places);
        }
        let (whole, rest) = digits.split_at(digits.len().saturating_sub(places));
        text.write_str(whole)?;
        text.write_str(".")?;
        zeros(text, places - rest.len())?;
        text.write_str(rest)
    }

    /// The quotient, or nothing when dividing by zero.
    pub fn checked_div(self, divisor: Self) -> Option<Self> {
        if divisor.is_zero() {
            return None;
        }
        // Enough extra digits for a quotient of at least 33; a remainder can only matter for exact halves.
        let wanted = DIGITS + 2 + digits(divisor.mantissa.unsigned_abs());
        let extra = wanted.saturating_sub(digits(self.mantissa.unsigned_abs()));
        let numerator = U256::from(self.mantissa.unsigned_abs()) * U256::new(10).pow(extra);
        let denominator = U256::from(divisor.mantissa.unsigned_abs());
        let quotient = numerator / denominator;
        let scale = self.scale.saturating_sub(divisor.scale);
        let result = Self::rounded(quotient, scale.saturating_add(extra as i32), DIGITS);
        // An exact quotient is as short as possible, but not shorter than the operands ask for.
        let mut shortest = result;
        while shortest.scale > scale && shortest.mantissa % 10 == 0 {
            shortest = Self::new(shortest.mantissa / 10, shortest.scale - 1);
        }
        let result = if quotient * denominator == numerator { shortest } else { result };
        Some(if (self.mantissa < 0) != (divisor.mantissa < 0) { -result } else { result })
    }

    /// The square root, or nothing for a value below zero.
    pub fn sqrt(self) -> Option<Self> {
        if self.is_negative() {
            return None;
        }
        // The root of m * 10^2k is the root of m times 10^k.
        let mut extra = 2 * (DIGITS + 2) - digits(self.mantissa.unsigned_abs());
        if (self.scale + extra as i32) % 2 != 0 {
            extra += 1;
        }
        let square = U256::from(self.mantissa.unsigned_abs()) * U256::new(10).pow(extra);
        if square == U256::ZERO {
            return Some(Self::ZERO);
        }
        let mut root = U256::ONE << (256 - square.leading_zeros()).div_ceil(2);
        loop {
            let next = (root + square / root) >> 1;
            if next >= root {
                break;
            }
            root = next;
        }
        Some(Self::rounded(root, (self.scale + extra as i32) / 2, DIGITS))
    }

    /// The remainder of a division that rounds towards zero, or nothing when dividing by zero.
    pub fn checked_rem(self, divisor: Self) -> Option<Self> {
        let times = self.checked_div(divisor)?;
        let whole = if times.scale > 0 {
            power_of_ten(times.scale as u32).map_or(Self::ZERO, |power| Self::new(times.mantissa / power, 0))
        } else {
            times
        };
        Some(self - whole * divisor)
    }

    /// [`Decimal::rounded`] to [`DIGITS`] for digits that are not too many already, which is much quicker.
    fn fitted(mantissa: i128, scale: i32) -> Self {
        const LIMIT: u128 = POWERS_OF_TEN[DIGITS as usize].unsigned_abs();
        let value = mantissa.unsigned_abs();
        if value < LIMIT && scale.abs() <= LARGEST_SCALE {
            return Self::new(mantissa, scale);
        }
        let surplus = digits(value).saturating_sub(DIGITS);
        let power = POWERS_OF_TEN[surplus as usize].unsigned_abs();
        let mut rounded = (value + power / 2) / power;
        let mut scale = scale.saturating_sub(surplus as i32);
        if rounded >= LIMIT {
            rounded /= 10;
            scale -= 1;
        }
        if scale > LARGEST_SCALE {
            return Self::ZERO;
        }
        let rounded = rounded as i128;
        Self::new(if mantissa < 0 { -rounded } else { rounded }, scale.max(-LARGEST_SCALE))
    }

    /// The number the digits stand for, rounded to at most `limit` of them.
    fn rounded(mut mantissa: U256, mut scale: i32, limit: u32) -> Self {
        let length = wide_digits(mantissa);
        if length > limit {
            let surplus = length - limit;
            let power = U256::new(10).pow(surplus);
            mantissa = (mantissa + power / 2) / power;
            scale = scale.saturating_sub(surplus as i32);
            if wide_digits(mantissa) > limit {
                mantissa /= U256::new(10);
                scale -= 1;
            }
        }
        if scale > LARGEST_SCALE { Self::ZERO } else { Self::new(mantissa.as_i128(), scale.max(-LARGEST_SCALE)) }
    }

    fn shortened(mantissa: i128, scale: i32, surplus: u32) -> Self {
        let scale = scale - surplus as i32;
        let Some(power) = power_of_ten(surplus) else { return Self::new(0, scale) };
        let half_away = if mantissa < 0 { -(power / 2) } else { power / 2 };
        Self::new((mantissa / power) + (mantissa % power + half_away) / power, scale)
    }
}

const POWERS_OF_TEN: [i128; CAPACITY as usize + 1] = {
    let mut powers = [1; CAPACITY as usize + 1];
    let mut at = 1;
    while at < powers.len() {
        powers[at] = powers[at - 1] * 10;
        at += 1;
    }
    powers
};

/// The nearest floats, which are exact up to 1e22.
const FLOAT_POWERS: [f64; CAPACITY as usize + 1] = [
    1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15, 1e16, 1e17, 1e18, 1e19, 1e20,
    1e21, 1e22, 1e23, 1e24, 1e25, 1e26, 1e27, 1e28, 1e29, 1e30, 1e31, 1e32, 1e33, 1e34, 1e35, 1e36, 1e37, 1e38,
];

/// The nearest float, and the one nearest to what it lacks.
const fn split(number: i128) -> (f64, f64) {
    let near = number as f64;
    (near, (number - near as i128) as f64)
}

/// The powers of ten, each in two floats.
const SPLIT_POWERS: [(f64, f64); POWERS_OF_TEN.len()] = {
    let mut powers = [(0.0, 0.0); POWERS_OF_TEN.len()];
    let mut at = 0;
    while at < powers.len() {
        powers[at] = split(POWERS_OF_TEN[at]);
        at += 1;
    }
    powers
};

/// A product of two floats and what it lacks, as Veltkamp and Dekker found.
fn exact_product(a: f64, b: f64) -> (f64, f64) {
    let halves = |number: f64| {
        let wide = number * ((1u32 << 27) + 1) as f64;
        let high = wide - (wide - number);
        (high, number - high)
    };
    let (product, (a_high, a_low), (b_high, b_low)) = (a * b, halves(a), halves(b));
    (product, a_low * b_low - (((product - a_high * b_high) - a_low * b_high) - a_high * b_low))
}

fn power_of_ten(exponent: u32) -> Option<i128> {
    POWERS_OF_TEN.get(exponent as usize).copied()
}

/// As many digits as a mantissa can have.
const MOST_DIGITS: usize = 39;

/// The digits of a number as text, nothing for zero. Parts hold hundreds of thousands of numbers, and the usual
/// formatting takes twice as long.
fn written(mut value: u128, memory: &mut [u8; MOST_DIGITS]) -> &str {
    let mut start = MOST_DIGITS;
    // Processors divide 64 bits much quicker than 128, so the last digits are cut off in groups.
    const GROUP: usize = 19;
    const POWER: u128 = 10_u128.pow(GROUP as u32);
    while value > 0 {
        let rest = if value > u128::from(u64::MAX) { value / POWER } else { 0 };
        let mut group = (value - rest * POWER) as u64;
        value = rest;
        let end = if value > 0 { start - GROUP } else { 0 };
        while start > end && (group > 0 || value > 0) {
            start -= 1;
            memory[start] = b'0' + (group % 10) as u8;
            group /= 10;
        }
    }
    std::str::from_utf8(&memory[start..]).unwrap_or_default()
}

fn digits(value: u128) -> u32 {
    value.checked_ilog10().map_or(1, |log| log + 1)
}

fn wide_digits(value: U256) -> u32 {
    if *value.high() == 0 {
        return digits(*value.low());
    }
    let mut count = 38;
    let mut rest = value / U256::new(10).pow(38);
    while rest != U256::ZERO {
        rest /= U256::new(10);
        count += 1;
    }
    count
}

impl Neg for Decimal {
    type Output = Self;
    fn neg(self) -> Self {
        Self::new(-self.mantissa, self.scale)
    }
}

impl Add for Decimal {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        let (fine, coarse) = if self.scale >= other.scale { (self, other) } else { (other, self) };
        let distance = (fine.scale - coarse.scale) as u32;
        // A zero can have any scale, however coarse, and is still nothing.
        let aligned = if coarse.is_zero() {
            Some(0)
        } else {
            power_of_ten(distance).and_then(|power| coarse.mantissa.checked_mul(power))
        };
        let sum = aligned.and_then(|aligned| aligned.checked_add(fine.mantissa));
        if let Some(sum) = sum {
            return Self::fitted(sum, fine.scale);
        }
        // Too far apart to align in full: what is far below the last digit only counts as a trace.
        let room = (DIGITS + 4).min(distance);
        let aligned = I256::from(coarse.mantissa) * I256::new(10).pow(room);
        let scale = coarse.scale + room as i32;
        let lost = distance - room;
        let trace = power_of_ten(lost).map_or(0, |power| fine.mantissa / power);
        let trace = if trace == 0 { fine.mantissa.signum() } else { trace };
        let sum = aligned + I256::from(trace);
        let result = Self::rounded(sum.unsigned_abs(), scale, DIGITS);
        if sum < I256::ZERO { -result } else { result }
    }
}

impl Sub for Decimal {
    type Output = Self;
    fn sub(self, other: Self) -> Self {
        self + -other
    }
}

impl Mul for Decimal {
    type Output = Self;
    fn mul(self, other: Self) -> Self {
        let product = self.mantissa.checked_mul(other.mantissa);
        let scale = self.scale.saturating_add(other.scale);
        if let Some(product) = product {
            return Self::fitted(product, scale);
        }
        let product = U256::from(self.mantissa.unsigned_abs()) * U256::from(other.mantissa.unsigned_abs());
        let result = Self::rounded(product, scale, DIGITS);
        if (self.mantissa < 0) != (other.mantissa < 0) { -result } else { result }
    }
}

impl Ord for Decimal {
    fn cmp(&self, other: &Self) -> Ordering {
        if self.scale == other.scale {
            return { self.mantissa }.cmp(&{ other.mantissa });
        }
        { (*self - *other).mantissa }.cmp(&0)
    }
}

impl PartialOrd for Decimal {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Decimal {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Decimal {}

impl Hash for Decimal {
    fn hash<H: Hasher>(&self, state: &mut H) {
        let short = self.stripped();
        (short.mantissa, short.scale).hash(state);
    }
}

impl From<i32> for Decimal {
    fn from(value: i32) -> Self {
        Self::new(i128::from(value), 0)
    }
}

impl FromStr for Decimal {
    type Err = ParseError;

    /// Reads `1.5`, `.5`, `1.`, `+1`, `1e-3`; never a comma. Digits beyond the 32nd are rounded away.
    fn from_str(text: &str) -> Result<Self, ParseError> {
        let bytes = text.as_bytes();
        let (negative, unsigned) = match bytes {
            [b'-', rest @ ..] => (true, rest),
            [b'+', rest @ ..] => (false, rest),
            rest => (false, rest),
        };
        let (mut mantissa, mut scale) = (0u128, 0i32);
        let (mut any, mut point, mut kept, mut round_up) = (false, false, 0, None);
        let mut rest = unsigned;
        while let [byte, tail @ ..] = rest {
            match byte {
                b'0'..=b'9' => {
                    any = true;
                    let digit = u128::from(byte - b'0');
                    if kept < DIGITS {
                        mantissa = mantissa * 10 + digit;
                        kept += u32::from(mantissa != 0);
                        scale += i32::from(point);
                    } else {
                        round_up.get_or_insert(digit >= 5);
                        scale -= i32::from(!point);
                    }
                }
                b'.' if !point => point = true,
                _ => break,
            }
            if scale.abs() > LARGEST_SCALE {
                return Err(ParseError);
            }
            rest = tail;
        }
        if !any {
            return Err(ParseError);
        }
        if let [b'e' | b'E', exponent @ ..] = rest {
            let exponent: i32 = std::str::from_utf8(exponent).ok().and_then(|t| t.parse().ok()).ok_or(ParseError)?;
            scale = scale.checked_sub(exponent).ok_or(ParseError)?;
        } else if !rest.is_empty() {
            return Err(ParseError);
        }
        if scale.abs() > LARGEST_SCALE {
            return Err(ParseError);
        }
        let mantissa = U256::from(mantissa + u128::from(round_up == Some(true)));
        let result = Self::rounded(mantissa, scale, DIGITS);
        Ok(if negative { -result } else { result })
    }
}

impl TryFrom<String> for Decimal {
    type Error = ParseError;

    fn try_from(text: String) -> Result<Self, ParseError> {
        text.parse()
    }
}

impl From<Decimal> for String {
    fn from(value: Decimal) -> Self {
        value.to_string()
    }
}

impl fmt::Display for Decimal {
    /// See [`Decimal::write_to`].
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.write_to(f)
    }
}

impl fmt::Debug for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}
