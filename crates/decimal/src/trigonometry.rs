use crate::Decimal;

impl Decimal {
    /// The sine of an angle in radians, to about 30 places.
    pub fn sin(self) -> Self {
        let (quadrant, rest) = self.quadrant();
        match quadrant {
            0 => sine(rest),
            1 => cosine(rest),
            2 => -sine(rest),
            _ => -cosine(rest),
        }
    }

    /// The cosine of an angle in radians, to about 30 places.
    pub fn cos(self) -> Self {
        let (quadrant, rest) = self.quadrant();
        match quadrant {
            0 => cosine(rest),
            1 => -sine(rest),
            2 => -cosine(rest),
            _ => sine(rest),
        }
    }

    /// The nearest quarter turn, counted from 0 to 3, and the angle left from there: at most an eighth of a turn.
    fn quadrant(self) -> (i32, Self) {
        let half_pi = Self::PI * Self::new(5, 1);
        let turns = self.checked_div(half_pi).unwrap_or_default().round_places(0);
        let quarter = turns.checked_rem(Self::from(4)).unwrap_or_default().to_f64() as i32;
        (quarter.rem_euclid(4), self - turns * half_pi)
    }
}

fn sine(angle: Decimal) -> Decimal {
    series(angle, angle, 2)
}

fn cosine(angle: Decimal) -> Decimal {
    series(Decimal::ONE, angle, 1)
}

/// Adds up a Taylor series whose terms follow from each other by `-angle² / (n · (n + 1))`.
fn series(first: Decimal, angle: Decimal, start: i32) -> Decimal {
    let square = -(angle * angle);
    let (mut sum, mut term) = (first, first);
    // Below an eighth of a turn, 32 digits are reached after 14 terms.
    for n in (start..).step_by(2).take(16) {
        let divisor = Decimal::from(n * (n + 1));
        term = (term * square).checked_div(divisor).unwrap_or_default();
        sum = sum + term;
    }
    sum
}
