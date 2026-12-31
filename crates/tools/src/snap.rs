use decimal::{Decimal, Tidy};
use ldraw::Point;
use mesh::Vector;
use serde::{Deserialize, Serialize};

use crate::{Axes, Motion};

/// How far one step goes when something is moved, turned or scaled by hand.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Steps {
    /// Units of a part.
    pub shift: Decimal,
    /// Degrees.
    pub turn: Decimal,
    /// How many times as large.
    pub scale: Decimal,
}

/// A size of [`Steps`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SnapSize {
    /// The smallest steps.
    Fine,
    /// The usual steps.
    #[default]
    Medium,
    /// Large steps.
    Coarse,
    /// From plate to plate: 8 units up and down, 10 units to the sides.
    Plate,
}

/// A number of [`Snap`] that people can change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SnapValue {
    /// [`Steps::shift`]. From plate to plate it is always the same.
    Shift,
    /// [`Steps::turn`].
    Turn,
    /// [`Steps::scale`].
    Scale,
    /// [`Snap::length`].
    Length,
}

impl SnapValue {
    /// The smallest and the largest number.
    pub const fn range(self) -> [Decimal; 2] {
        match self {
            Self::Shift => [Decimal::new(1, 4), Decimal::new(100, 0)],
            Self::Turn => [Decimal::new(1, 4), Decimal::new(360, 0)],
            Self::Scale => [Decimal::new(1, 2), Decimal::new(100, 0)],
            Self::Length => [Decimal::ZERO, Decimal::new(1, -10)],
        }
    }
}

/// All sizes and which one is used.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Snap {
    /// The one that is used.
    #[serde(skip)]
    pub size: SnapSize,
    /// The steps of each size, in the order of [`SnapSize`].
    pub steps: [Steps; 4],
    /// A length that scaling changes by one shift at a time. Without one it goes by a factor.
    #[serde(skip)]
    pub length: Option<Decimal>,
}

impl Default for Snap {
    fn default() -> Self {
        Self { size: SnapSize::Medium, steps: SnapSize::ALL.map(|(size, _)| size.usual()), length: None }
    }
}

impl SnapSize {
    /// All, with what people read.
    pub const ALL: [(Self, &str); 4] =
        [(Self::Fine, "Fine"), (Self::Medium, "Medium"), (Self::Coarse, "Coarse"), (Self::Plate, "Plate")];

    /// The steps of this size as long as nobody changes them.
    pub const fn usual(self) -> Steps {
        let (shift, turn, scale) = match self {
            Self::Fine => (Decimal::new(1, 4), Decimal::ONE, Decimal::new(1_001, 3)),
            Self::Medium => (Decimal::new(1, 2), Decimal::new(1_125, 2), Decimal::new(11, 1)),
            Self::Coarse => (Decimal::ONE, Decimal::new(90, 0), Decimal::TWO),
            Self::Plate => (Decimal::new(10, 0), Decimal::new(90, 0), Decimal::ONE),
        };
        Steps { shift, turn, scale }
    }
}

impl Snap {
    /// The steps that are used now.
    pub const fn steps(&self) -> &Steps {
        &self.steps[self.size as usize]
    }

    /// How far one step goes along x, y and z.
    pub fn shifts(&self) -> Point {
        const PLATE: Decimal = Decimal::new(8, 0);
        let shift = self.steps().shift;
        Vector([shift, if self.size == SnapSize::Plate { PLATE } else { shift }, shift])
    }

    /// Changes a number of the size that is used, to the nearest one that is allowed.
    pub fn set(&mut self, which: SnapValue, value: Decimal) {
        let [least, most] = which.range();
        let value = value.clamp(least, most);
        let is_plate = self.size == SnapSize::Plate;
        let steps = &mut self.steps[self.size as usize];
        match which {
            SnapValue::Shift if is_plate => {}
            SnapValue::Shift => steps.shift = value,
            SnapValue::Turn => steps.turn = value,
            SnapValue::Scale => steps.scale = value,
            SnapValue::Length => self.length = Some(value).filter(|value| !value.is_zero()),
        }
    }

    /// Uses a size with its usual steps.
    pub fn reset(&mut self, size: SnapSize) {
        self.size = size;
        self.steps[size as usize] = size.usual();
    }

    /// The same with numbers that are allowed. For what comes from outside.
    #[must_use]
    pub fn repaired(mut self) -> Self {
        let size = self.size;
        for (each, _) in SnapSize::ALL {
            self.size = each;
            let Steps { shift, turn, scale } = self.steps().clone();
            self.set(SnapValue::Shift, shift);
            self.set(SnapValue::Turn, turn);
            self.set(SnapValue::Scale, scale);
        }
        self.steps[SnapSize::Plate as usize].shift = SnapSize::Plate.usual().shift;
        Self { size, ..self }
    }

    /// How thoroughly traces of rounding may be removed without undoing the smallest steps.
    pub fn tidy(&self) -> Tidy {
        if self.steps().shift < Decimal::new(1, 3) { Tidy::Fine } else { Tidy::Usual }
    }

    /// How many times as large something becomes by so many steps, or smaller if there are less than none.
    pub fn factor(&self, steps: i64) -> Decimal {
        let Some(length) = self.length else {
            let power = power(self.steps().scale, steps.unsigned_abs());
            return if steps < 0 { Decimal::ONE.checked_div(power).unwrap_or(Decimal::ONE) } else { power };
        };
        // A length never becomes nothing.
        const REST: f64 = 0.001;
        let shift = self.steps().shift;
        let most = (length.to_f64() / shift.to_f64() - REST).ceil() as i64 - 1;
        let steps = steps.max(-most.max(0));
        (length + Decimal::new(steps.into(), 0) * shift).checked_div(length).unwrap_or(Decimal::ONE)
    }

    /// How many steps make something about so many times as large, but not larger.
    pub fn steps_to(&self, ratio: f64) -> i64 {
        const SMALLEST: f64 = 0.01;
        let ratio = ratio.max(SMALLEST);
        match self.length {
            Some(length) => whole_steps(length.to_f64() * (ratio - 1.0) / self.steps().shift.to_f64()),
            // A factor of nearly 1 never changes anything.
            None => Some(self.steps().scale.to_f64().ln())
                .filter(|rate| *rate != 0.0)
                .map_or(0, |rate| whole_steps(ratio.ln() / rate)),
        }
    }

    /// Notes that something was moved: a length that scaling changes has another value then.
    pub fn follow(&mut self, motion: &Motion) {
        if let Motion::Scale(_, factor) = motion {
            self.length = self.length.map(|length| (length * *factor).tidy(Tidy::Usual));
        }
    }

    /// A place on the last step before it, seen from the origin.
    pub fn place(&self, place: Vector) -> Point {
        let shifts = self.shifts();
        Vector([0, 1, 2].map(|axis| whole(place[axis], shifts[axis])))
    }

    /// The step in each direction on some axes, and nothing on the others.
    pub fn along(&self, axes: Axes, forward: bool) -> Point {
        axes.choose(self.shifts().map(|shift| if forward { shift } else { -shift }), Point::ZERO)
    }
}

/// The part of a value that whole steps can reach, counted from zero.
pub fn whole(value: f64, step: Decimal) -> Decimal {
    Decimal::new(whole_steps(value / step.to_f64()).into(), 0) * step
}

/// Whole steps, without missing one by rounding.
fn whole_steps(steps: f64) -> i64 {
    const TRACE: f64 = 1e-7;
    (steps + TRACE.copysign(steps)) as i64
}

fn power(mut base: Decimal, mut times: u64) -> Decimal {
    let mut result = Decimal::ONE;
    while times > 0 {
        if times % 2 == 1 {
            result = result * base;
        }
        times /= 2;
        if times > 0 {
            base = base * base;
        }
    }
    result
}
