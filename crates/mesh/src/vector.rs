use std::ops::{Add, Index, IndexMut, Mul, Neg, Sub};

use decimal::Decimal;
use serde::{Deserialize, Serialize};

/// A kind of number that points are made of.
pub trait Scalar:
    Copy + PartialEq + PartialOrd + Add<Output = Self> + Sub<Output = Self> + Mul<Output = Self> + Neg<Output = Self>
{
    /// 0
    const ZERO: Self;
    /// 1
    const ONE: Self;

    /// The quotient, or nothing when dividing by zero.
    fn over(self, divisor: Self) -> Option<Self>;
    /// The square root; zero for anything below it.
    fn root(self) -> Self;
    /// The lower one of both.
    fn least(self, other: Self) -> Self;
    /// The higher one of both.
    fn most(self, other: Self) -> Self;
    /// The nearest 64-bit float.
    fn real(self) -> f64;
    /// The nearest number of this kind.
    fn near(value: f64) -> Self;
}

macro_rules! float_scalar {
    ($float:ty) => {
        impl Scalar for $float {
            const ZERO: Self = 0.0;
            const ONE: Self = 1.0;

            fn over(self, divisor: Self) -> Option<Self> {
                (divisor != 0.0).then(|| self / divisor)
            }
            fn root(self) -> Self {
                self.max(0.0).sqrt()
            }
            fn least(self, other: Self) -> Self {
                self.min(other)
            }
            fn most(self, other: Self) -> Self {
                self.max(other)
            }
            fn real(self) -> f64 {
                self.into()
            }
            fn near(value: f64) -> Self {
                value as Self
            }
        }
    };
}

float_scalar!(f32);
float_scalar!(f64);

impl Scalar for Decimal {
    const ZERO: Self = Decimal::ZERO;
    const ONE: Self = Decimal::ONE;

    fn over(self, divisor: Self) -> Option<Self> {
        self.checked_div(divisor)
    }
    fn root(self) -> Self {
        self.sqrt().unwrap_or_default()
    }
    fn least(self, other: Self) -> Self {
        Ord::min(self, other)
    }
    fn most(self, other: Self) -> Self {
        Ord::max(self, other)
    }
    fn real(self) -> f64 {
        self.to_f64()
    }
    fn near(value: f64) -> Self {
        Decimal::from_f64(value)
    }
}

/// A point or a direction in space.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Vector<S = f64>(pub [S; 3]);

impl<S: Scalar> Vector<S> {
    /// The origin.
    pub const ZERO: Self = Self([S::ZERO; 3]);
    /// The directions of the three axes.
    pub const AXES: [Self; 3] =
        [Self([S::ONE, S::ZERO, S::ZERO]), Self([S::ZERO, S::ONE, S::ZERO]), Self([S::ZERO, S::ZERO, S::ONE])];

    /// The point with these coordinates.
    pub const fn new(x: S, y: S, z: S) -> Self {
        Self([x, y, z])
    }

    /// A place of a picture among others in space, all at the same depth.
    pub const fn flat([x, y]: [S; 2]) -> Self {
        Self([x, y, S::ZERO])
    }

    /// Every coordinate changed in the same way.
    pub fn map<T>(self, change: impl FnMut(S) -> T) -> Vector<T> {
        Vector(self.0.map(change))
    }

    /// Coordinates of both, combined pair by pair.
    pub fn zip<T>(self, other: Self, combine: impl Fn(S, S) -> T) -> Vector<T> {
        let ([a, b, c], [d, e, f]) = (self.0, other.0);
        Vector([combine(a, d), combine(b, e), combine(c, f)])
    }

    /// How far one direction points along the other, times both lengths.
    pub fn dot(self, other: Self) -> S {
        let [x, y, z] = self.zip(other, |a, b| a * b).0;
        x + y + z
    }

    /// The direction at right angles to both, as long as the area they span.
    pub fn cross(self, other: Self) -> Self {
        let ([a, b, c], [d, e, f]) = (self.0, other.0);
        Self([b * f - c * e, c * d - a * f, a * e - b * d])
    }

    /// The direction at right angles to a triangle, as long as twice its area.
    pub fn normal([a, b, c]: [Self; 3]) -> Self {
        (b - a).cross(c - a)
    }

    /// The length.
    pub fn length(self) -> S {
        self.dot(self).root()
    }

    /// The same direction with length 1, or nothing for a vector without length.
    pub fn unit(self) -> Option<Self> {
        let length = self.length();
        let [x, y, z] = self.0;
        Some(Self([x.over(length)?, y.over(length)?, z.over(length)?]))
    }

    /// The angle to another direction in degrees, from 0 to 180. Zero if either has no length.
    pub fn angle(self, other: Self) -> f64 {
        let (a, b) = (self.real(), other.real());
        // Without the sum, a dot product of -0 would make half a turn of no length.
        a.cross(b).length().atan2(a.dot(b) + 0.0).to_degrees()
    }

    /// The point this far on the way to another one; 0 is here, 1 is there.
    pub fn toward(self, other: Self, part: S) -> Self {
        self + (other - self) * part
    }

    /// The middle of some points, or nothing if there are none.
    pub fn mean(points: impl IntoIterator<Item = Self>) -> Option<Self> {
        let (mut sum, mut count) = (Self::ZERO, S::ZERO);
        for point in points {
            (sum, count) = (sum + point, count + S::ONE);
        }
        let [x, y, z] = sum.0;
        Some(Self([x.over(count)?, y.over(count)?, z.over(count)?]))
    }

    /// Whether every coordinate is a usable number.
    pub fn is_finite(self) -> bool {
        self.0.iter().all(|value| value.real().is_finite())
    }

    /// The same in 64-bit floats.
    pub fn real(self) -> Vector<f64> {
        self.map(S::real)
    }

    /// The same in another kind of number.
    pub fn to<T: Scalar>(self) -> Vector<T> {
        self.map(|value| T::near(value.real()))
    }
}

impl Vector<Decimal> {
    /// The same for drawing.
    pub fn drawn(self) -> Vector<f32> {
        self.map(Decimal::to_f32)
    }
}

impl<S: Scalar> Add for Vector<S> {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        self.zip(other, |a, b| a + b)
    }
}

impl<S: Scalar> Sub for Vector<S> {
    type Output = Self;
    fn sub(self, other: Self) -> Self {
        self.zip(other, |a, b| a - b)
    }
}

impl<S: Scalar> Mul<S> for Vector<S> {
    type Output = Self;
    fn mul(self, factor: S) -> Self {
        self.map(|value| value * factor)
    }
}

impl<S: Scalar> Neg for Vector<S> {
    type Output = Self;
    fn neg(self) -> Self {
        self.map(|value| -value)
    }
}

impl<S> Index<usize> for Vector<S> {
    type Output = S;
    fn index(&self, axis: usize) -> &S {
        &self.0[axis]
    }
}

impl<S> IndexMut<usize> for Vector<S> {
    fn index_mut(&mut self, axis: usize) -> &mut S {
        &mut self.0[axis]
    }
}
