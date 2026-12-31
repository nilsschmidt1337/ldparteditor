/// Where numbered things stand in a list. Numbers mostly count on from one to the next, so only the stretches in which
/// they do are kept: that is quick to make, and there are few to search.
#[derive(Clone, Debug)]
pub struct Positions(Vec<Stretch>);

#[derive(Clone, Copy, Debug)]
struct Stretch {
    first: u64,
    at: usize,
    length: usize,
}

impl FromIterator<u64> for Positions {
    /// The positions of different numbers in the order they come.
    fn from_iter<I: IntoIterator<Item = u64>>(numbers: I) -> Self {
        let mut stretches: Vec<Stretch> = Vec::new();
        for (at, number) in numbers.into_iter().enumerate() {
            match stretches.last_mut() {
                Some(last) if last.first + last.length as u64 == number => last.length += 1,
                _ => stretches.push(Stretch { first: number, at, length: 1 }),
            }
        }
        stretches.sort_unstable_by_key(|stretch| stretch.first);
        Self(stretches)
    }
}

impl Positions {
    /// Where a number stands, counted from 0.
    pub fn of(&self, number: u64) -> Option<usize> {
        let behind = self.0.partition_point(|stretch| stretch.first <= number);
        let stretch = self.0[..behind].last()?;
        let inside = (number - stretch.first) as usize;
        (inside < stretch.length).then(|| stretch.at + inside)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_number_is_found_in_any_order() {
        for numbers in [vec![], vec![0, 1, 2, 9, 3, 4], vec![5, 4, 3], vec![7, 8, 0, 1, 2, u64::MAX]] {
            let positions: Positions = numbers.iter().copied().collect();
            for number in (0..12).chain([u64::MAX - 1, u64::MAX]) {
                assert_eq!(positions.of(number), numbers.iter().position(|other| *other == number), "{number}");
            }
        }
    }
}
