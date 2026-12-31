use crate::{Placement, Scalar, Vector};

/// A box with sides along the axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds<S = f64> {
    /// The corner with the lowest coordinates.
    pub low: Vector<S>,
    /// The corner with the highest coordinates.
    pub high: Vector<S>,
}

impl<S: Scalar> Bounds<S> {
    /// The smallest box around some points, if there are any.
    pub fn around(points: impl IntoIterator<Item = Vector<S>>) -> Option<Self> {
        points.into_iter().map(|point| Self { low: point, high: point }).reduce(Self::joined)
    }

    /// The smallest box around both.
    pub fn joined(self, other: Self) -> Self {
        Self { low: self.low.zip(other.low, S::least), high: self.high.zip(other.high, S::most) }
    }

    /// Its size along each axis.
    pub fn size(self) -> Vector<S> {
        self.high - self.low
    }

    /// Its twelve edges.
    pub fn edges(self) -> impl Iterator<Item = [Vector<S>; 2]> {
        let sides = [self.low, self.high];
        let corner = move |at: usize| Vector([0, 1, 2].map(|axis| sides[at >> axis & 1][axis]));
        let ends = (0..8).flat_map(|at| [1, 2, 4].map(|bit| [at, at | bit])).filter(|[from, to]| from != to);
        ends.map(move |ends| ends.map(corner))
    }

    /// The same in another kind of number.
    pub fn to<T: Scalar>(self) -> Bounds<T> {
        Bounds { low: self.low.to(), high: self.high.to() }
    }

    /// Whether they have something in common.
    pub fn touches(self, other: Self) -> bool {
        (0..3).all(|axis| self.low[axis] <= other.high[axis] && self.high[axis] >= other.low[axis])
    }
}

impl Bounds {
    /// What is around no point at all. It touches nothing.
    pub const NOTHING: Self = Self { low: Vector([f64::INFINITY; 3]), high: Vector([f64::NEG_INFINITY; 3]) };

    /// The box that reaches so much farther to every side.
    pub fn widened(self, by: f64) -> Self {
        Self { low: self.low.map(|value| value - by), high: self.high.map(|value| value + by) }
    }

    /// The point in the middle.
    pub fn middle(self) -> Vector {
        (self.low + self.high) * 0.5
    }

    /// The smallest box around this one after it was put somewhere.
    pub fn placed(self, placement: &Placement) -> Self {
        let (middle, half) = (*placement * self.middle(), placement.matrix.map(f64::abs) * (self.size() * 0.5));
        Self { low: middle - half, high: middle + half }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "a test may stop")]
mod tests {
    use super::*;
    use crate::Matrix;

    #[test]
    fn a_box_goes_around_everything_also_after_it_was_turned() {
        let bounds = Bounds::around([Vector([1.0, 5.0, -2.0]), Vector([3.0, 1.0, 0.0])]).unwrap();
        assert_eq!(bounds, Bounds { low: Vector([1.0, 1.0, -2.0]), high: Vector([3.0, 5.0, 0.0]) });
        assert_eq!((bounds.middle(), bounds.size()), (Vector([2.0, 3.0, -1.0]), Vector([2.0, 4.0, 2.0])));
        let turned = Placement { matrix: Matrix::rotation(Vector::AXES[2], 90.0), offset: Vector([10.0, 0.0, 0.0]) };
        let placed = bounds.placed(&turned);
        assert!((placed.size() - Vector([4.0, 2.0, 2.0])).length() < 1e-9);
        assert!((placed.middle() - turned * bounds.middle()).length() < 1e-9);
        assert!(bounds.touches(Bounds { low: bounds.high, high: bounds.high }));
        assert_eq!(Bounds::<f64>::around([]), None);
        let lengths: Vec<f64> = bounds.edges().map(|[from, to]| (to - from).length()).collect();
        assert_eq!((lengths.len(), lengths.iter().sum::<f64>()), (12, 32.0));
    }
}
