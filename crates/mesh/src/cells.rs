use std::collections::HashMap;

use crate::Vector;

/// Finds points close to another one without looking at all of them. It only knows numbers, so whoever asks compares
/// the points themselves.
#[derive(Clone, Debug)]
pub struct Cells {
    reach: f64,
    /// Space is divided into cubes. They are large enough that few points have others in more than one of them within
    /// reach, and small enough that few others are in them.
    size: f64,
    numbers: HashMap<[u64; 3], Vec<usize>>,
}

impl Cells {
    /// For points that are at most `reach` away along each axis. Without a reach none is ever close to another one.
    pub fn new(reach: f64) -> Self {
        Self { reach, size: 4.0 * reach, numbers: HashMap::new() }
    }

    fn cell(&self, point: Vector) -> [u64; 3] {
        // As floats, since far out there are more cells than whole numbers. Adding nothing makes -0 the same as 0.
        point.map(|value| ((value / self.size).floor() + 0.0).to_bits()).0
    }

    /// Remembers a point by a number.
    pub fn add(&mut self, point: Vector, number: usize) {
        if self.size > 0.0 {
            self.numbers.entry(self.cell(point)).or_default().push(number);
        }
    }

    /// The numbers of all points within reach and of some others.
    pub fn near(&self, point: Vector) -> impl Iterator<Item = usize> {
        let reach = Vector([self.reach; 3]);
        // What is within reach is in one or two cells along each axis.
        let [x, y, z] = [0, 1, 2].map({
            let [low, high] = [self.cell(point - reach), self.cell(point + reach)];
            move |axis| [Some(low[axis]), (high[axis] != low[axis]).then_some(high[axis])].into_iter().flatten()
        });
        let cells = x.flat_map(move |x| {
            y.clone().flat_map({
                let z = z.clone();
                move |y| z.clone().map(move |z| [x, y, z])
            })
        });
        cells.filter_map(|cell| self.numbers.get(&cell)).flatten().copied()
    }
}

#[cfg(test)]
mod tests {
    use super::Cells;
    use crate::Vector;

    #[test]
    fn everything_within_reach_is_found_once() {
        for reach in [0.001, 1.0, 7.5] {
            let steps = [-1.0, -0.5, 0.0, 0.5, 1.0];
            for middle in [Vector::ZERO, Vector([4.0, -4.0, 2.0]) * reach, Vector([1e6, -3.3, 0.1])] {
                let mut cells = Cells::new(reach);
                let others = steps.iter().flat_map(|x| steps.iter().flat_map(|y| steps.map(|z| Vector([*x, *y, z]))));
                // A little less, as sums are rounded.
                let others: Vec<_> = others.map(|way| middle + way * (reach * 0.999_999)).collect();
                others.iter().enumerate().for_each(|(number, point)| cells.add(*point, number));
                let mut found: Vec<_> = cells.near(middle).collect();
                found.sort_unstable();
                assert_eq!(found, (0..others.len()).collect::<Vec<_>>(), "{middle:?} {reach}");
            }
        }
    }

    #[test]
    fn without_a_reach_nothing_is_found() {
        let mut cells = Cells::new(0.0);
        cells.add(Vector::ZERO, 0);
        assert_eq!(cells.near(Vector::ZERO).count(), 0);
    }
}
