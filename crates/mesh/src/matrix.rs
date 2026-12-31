use std::ops::{Index, Mul};

use crate::{Scalar, Vector};

/// Turns, scales, shears or mirrors. The first row makes the new x, the second the new y, the third the new z.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Matrix<S = f64>(pub [Vector<S>; 3]);

impl<S: Scalar> Default for Matrix<S> {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl<S: Scalar> Matrix<S> {
    /// Leaves everything as it is.
    pub const IDENTITY: Self = Self(Vector::AXES);

    /// Scales along the axes.
    pub fn scale(by: Vector<S>) -> Self {
        let [x, y, z] = Vector::AXES;
        Self([x * by[0], y * by[1], z * by[2]])
    }

    /// The matrix whose columns are these directions: where the three axes go.
    pub fn from_columns(columns: [Vector<S>; 3]) -> Self {
        Self(columns).transposed()
    }

    /// Where the three axes go.
    pub fn columns(self) -> [Vector<S>; 3] {
        self.transposed().0
    }

    /// Rows and columns swapped.
    pub fn transposed(self) -> Self {
        let rows = self.0;
        Self([0, 1, 2].map(|column| Vector([rows[0][column], rows[1][column], rows[2][column]])))
    }

    /// How much volumes grow; negative if it mirrors, zero if it flattens.
    pub fn determinant(self) -> S {
        let [x, y, z] = self.0;
        x.dot(y.cross(z))
    }

    /// The matrix that takes this one back, or nothing if it flattens.
    pub fn inverse(self) -> Option<Self> {
        let [x, y, z] = self.0;
        let determinant = self.determinant();
        let factor = |vector: Vector<S>| {
            let [a, b, c] = vector.0;
            Some(Vector([a.over(determinant)?, b.over(determinant)?, c.over(determinant)?]))
        };
        Some(Self::from_columns([factor(y.cross(z))?, factor(z.cross(x))?, factor(x.cross(y))?]))
    }

    /// Every value changed in the same way.
    pub fn map<T: Scalar>(self, mut change: impl FnMut(S) -> T) -> Matrix<T> {
        Matrix(self.0.map(|row| row.map(&mut change)))
    }

    /// The same in another kind of number.
    pub fn to<T: Scalar>(self) -> Matrix<T> {
        self.map(|value| T::near(value.real()))
    }

    /// Turns by the angle with this sine and cosine around a direction of length 1, seen against it counter-clockwise.
    pub fn turning(axis: Vector<S>, sin: S, cos: S) -> Self {
        let rest = S::ONE - cos;
        Self::from_columns(
            Vector::AXES.map(|point| point * cos + axis.cross(point) * sin + axis * (axis.dot(point) * rest)),
        )
    }

    /// The turning of a surface direction, which stays at right angles even when the matrix shears.
    pub fn turn_normal(self, normal: Vector<S>) -> Vector<S> {
        let [x, y, z] = self.0;
        Matrix([y.cross(z), z.cross(x), x.cross(y)]) * normal
    }
}

impl Matrix<f64> {
    /// Turns by an angle in degrees around a direction, seen against it counter-clockwise.
    pub fn rotation(around: Vector, degrees: f64) -> Self {
        let Some(axis) = around.unit() else { return Self::IDENTITY };
        let (sin, cos) = degrees.to_radians().sin_cos();
        Self::turning(axis, sin, cos)
    }
}

impl<S> Index<usize> for Matrix<S> {
    type Output = Vector<S>;
    fn index(&self, row: usize) -> &Vector<S> {
        &self.0[row]
    }
}

impl<S: Scalar> Mul<Vector<S>> for Matrix<S> {
    type Output = Vector<S>;
    fn mul(self, point: Vector<S>) -> Vector<S> {
        Vector(self.0.map(|row| row.dot(point)))
    }
}

impl<S: Scalar> Mul for Matrix<S> {
    type Output = Self;
    /// First the right one, then the left one.
    fn mul(self, first: Self) -> Self {
        let columns = first.transposed();
        Self(self.0.map(|row| columns * row))
    }
}

/// Where something is put: turned and scaled by the matrix, then moved by the offset.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Placement<S = f64> {
    /// Turning, scaling, shearing, mirroring.
    pub matrix: Matrix<S>,
    /// Where the origin goes.
    pub offset: Vector<S>,
}

impl<S: Scalar> Default for Placement<S> {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl<S: Scalar> Placement<S> {
    /// Leaves everything where it is.
    pub const IDENTITY: Self = Self { matrix: Matrix::IDENTITY, offset: Vector::ZERO };

    /// Only moves.
    pub const fn at(offset: Vector<S>) -> Self {
        Self { matrix: Matrix::IDENTITY, offset }
    }

    /// Does this around another point than the origin.
    pub fn around(self, pivot: Vector<S>) -> Self {
        Self { matrix: self.matrix, offset: self.offset + pivot - self.matrix * pivot }
    }

    /// The placement that takes this one back, or nothing if it flattens.
    pub fn inverse(self) -> Option<Self> {
        let matrix = self.matrix.inverse()?;
        Some(Self { matrix, offset: -(matrix * self.offset) })
    }

    /// The same in another kind of number.
    pub fn to<T: Scalar>(self) -> Placement<T> {
        Placement { matrix: self.matrix.to(), offset: self.offset.to() }
    }
}

impl<S: Scalar> Mul<Vector<S>> for Placement<S> {
    type Output = Vector<S>;
    fn mul(self, point: Vector<S>) -> Vector<S> {
        self.matrix * point + self.offset
    }
}

impl<S: Scalar> Mul for Placement<S> {
    type Output = Self;
    /// First the right one, then the left one.
    fn mul(self, first: Self) -> Self {
        Self { matrix: self.matrix * first.matrix, offset: self * first.offset }
    }
}
