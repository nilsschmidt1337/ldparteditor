use std::cmp::Ordering;

use decimal::Decimal;

use crate::Vector;

/// Tells which points are the same one: two points with equal keys are one vertex of the part.
///
/// The original program compares points as 32-bit floats in thousandths of a unit, rounded to two places. Close
/// to the origin that joins points less than about 0.00001 apart; far from it, floats are coarser and so is the
/// joining. Existing files depend on it, so the key takes exactly the same steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct VertexKey([u32; 3]);

impl VertexKey {
    /// The key of an exact point.
    pub fn new(point: Vector<Decimal>) -> Self {
        Self::from_floats(point.map(Decimal::to_f32))
    }

    /// The key of a point that is known as 32-bit floats only.
    pub fn from_floats(point: Vector<f32>) -> Self {
        Self(point.map(|value| rounded(value * 1000.0).to_bits()).0)
    }

    fn floats(self) -> [f32; 3] {
        self.0.map(f32::from_bits)
    }
}

/// Rounded to two places, halves away from zero, as if calculated without any error; never `-0`.
fn rounded(value: f32) -> f32 {
    if value.abs() >= 16_777_216.0 || !value.is_finite() {
        return value; // Such floats are whole numbers already.
    }
    // A 32-bit float times 100 fits a 64-bit float exactly, so this rounds the true value.
    let hundredths = (f64::from(value.abs()) * 100.0 + 0.5) as u32;
    // No hundredth is so close to the middle between two 32-bit floats that rounding twice makes a difference.
    let result = (f64::from(hundredths) / 100.0) as f32;
    if value < 0.0 && result != 0.0 { -result } else { result }
}

impl Ord for VertexKey {
    /// By x, then y, then z.
    fn cmp(&self, other: &Self) -> Ordering {
        let (a, b) = (self.floats(), other.floats());
        a.iter().zip(&b).map(|(a, b)| a.total_cmp(b)).find(|order| order.is_ne()).unwrap_or(Ordering::Equal)
    }
}

impl PartialOrd for VertexKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
