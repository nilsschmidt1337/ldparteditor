use crate::Decimal;

/// How thoroughly traces of rounding are removed from a calculated number.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tidy {
    /// Long runs of nines or zeros anywhere behind the point, and a slightly off last digit.
    #[default]
    Usual,
    /// Only runs that start after the first digit behind the point, for work on a fine grid.
    Fine,
    /// Nothing is removed.
    Off,
}

impl Decimal {
    /// What a value was meant to be that several steps of a calculation have reached: a number with few places, if there
    /// is one so near that only the last digits of the steps can have made the difference.
    #[must_use]
    pub fn settled(self) -> Self {
        /// Coordinates that people write have fewer places, and calculated ones differ long before the second limit.
        const MEANT: i32 = 12;
        const EXACT: i32 = 20;
        if self.scale() <= EXACT {
            return self;
        }
        let near = self.round_places(EXACT).stripped();
        if near.scale() <= MEANT { near } else { self }
    }

    /// Turns `0.49999999` or `0.50000001` into `0.5`, as far as `tidy` allows.
    pub fn tidy(self, tidy: Tidy) -> Self {
        let skipped = match tidy {
            Tidy::Usual => 0,
            Tidy::Fine => 1,
            Tidy::Off => return self,
        };
        let text = self.to_string();
        let Some((_, places)) = text.split_once('.') else { return self };
        let run = |pattern| places.get(skipped..).and_then(|rest| rest.find(pattern)).map(|at| at + skipped);
        let first = match (run("9999"), run("0000")) {
            (Some(nines), Some(zeros)) => Some(nines.min(zeros)),
            (nines, zeros) => nines.or(zeros),
        };
        if let Some(at) = first {
            return self.round_places(at as i32 + 1);
        }
        let slightly_off = ["9999", "9998", "9997", "0001", "0002", "0003"].iter().any(|end| places.ends_with(end));
        if tidy == Tidy::Usual && slightly_off { self.round_places(self.scale() - 1) } else { self }
    }
}
