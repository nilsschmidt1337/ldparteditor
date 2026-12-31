//! Lengths and angles: of measuring lines, in other units, and of a picture to draw over.

use decimal::{Decimal, Tidy};
use ldraw::{Backdrop, Point, Shape, ShapeKind};
use mesh::{Matrix, Scalar, Vector};

/// The angles that can be set, in degrees.
pub const ANGLES: [Decimal; 2] = [Decimal::new(1, 4), Decimal::new(1_799_999, 4)];
/// The lengths that can be set.
pub const LENGTHS: [Decimal; 2] = [Decimal::new(1, 8), Decimal::new(1, -10)];

/// A length in every unit that people use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lengths {
    /// Units of a part.
    pub ldu: Decimal,
    /// Millimetres.
    pub mm: Decimal,
    /// Studs, to one place behind the point.
    pub studs: Decimal,
    /// Inches.
    pub inches: Decimal,
}

impl Lengths {
    const LDU_PER_MM: Decimal = Decimal::new(25, 1);
    const LDU_PER_STUD: Decimal = Decimal::new(20, 0);
    const LDU_PER_INCH: Decimal = Decimal::new(64, 0);

    /// From units of a part.
    pub fn from_ldu(ldu: Decimal) -> Self {
        Self {
            ldu,
            mm: ldu * Decimal::new(4, 1),
            studs: (ldu * Decimal::new(5, 2)).round_places(1),
            inches: ldu * Decimal::new(15_625, 6),
        }
    }

    /// From millimetres.
    pub fn from_mm(mm: Decimal) -> Self {
        const INCHES_PER_MM: Decimal = Decimal::new(3_937_007_874_015_748_031_496_062_992_126, 32);
        Self { mm, inches: mm * INCHES_PER_MM, ..Self::from_ldu(mm * Self::LDU_PER_MM) }
    }

    /// From studs.
    pub fn from_studs(studs: Decimal) -> Self {
        Self { studs, ..Self::from_ldu(studs * Self::LDU_PER_STUD) }
    }

    /// From inches.
    pub fn from_inches(inches: Decimal) -> Self {
        Self { inches, ..Self::from_ldu(inches * Self::LDU_PER_INCH) }
    }
}

/// How long the last side of a measuring line or an edge is.
pub fn length(shape: &Shape) -> Option<Decimal> {
    far_end(shape).map(|(at, _)| (shape.points()[at] - shape.points()[0]).length())
}

/// The angle that a measuring line shows, in degrees.
pub fn angle(shape: &Shape) -> Option<f64> {
    match (shape.kind(), shape.points()) {
        (ShapeKind::Protractor, [corner, a, b]) => Some((*a - *corner).angle(*b - *corner)),
        _ => None,
    }
}

/// The point that moves when the length changes: which one, and in which direction it is seen from the first.
fn far_end(shape: &Shape) -> Option<(usize, Point)> {
    let at = match shape.kind() {
        ShapeKind::Line | ShapeKind::Distance => 1,
        ShapeKind::Protractor => 2,
        _ => return None,
    };
    Some((at, (shape.points()[at] - shape.points()[0]).unit()?))
}

/// The same with another length: the last point moves along its direction. Nothing if the length can't be used.
pub fn with_length(shape: &Shape, length: Decimal) -> Option<Shape> {
    let (at, direction) = far_end(shape).filter(|_| (LENGTHS[0]..=LENGTHS[1]).contains(&length))?;
    let mut shape = shape.clone();
    shape.points_mut()[at] = exact(shape.points()[0] + direction * length);
    Some(shape)
}

/// The same with another angle in degrees: the last point turns around the first one. It keeps its distance, or, if
/// `locked`, the angle at the second point. Nothing if there is no such triangle.
pub fn with_angle(shape: &Shape, degrees: Decimal, locked: bool) -> Option<Shape> {
    const HALF_TURN: f64 = 180.0;
    let (ShapeKind::Protractor, [corner, a, b]) = (shape.kind(), shape.points()) else { return None };
    if !(ANGLES[0]..=ANGLES[1]).contains(&degrees) {
        return None;
    }
    let (to_a, to_b) = (*a - *corner, *b - *corner);
    let along = to_a.unit()?;
    // Without a plane of its own, any one does.
    let across = (to_b - along * along.dot(to_b)).unit().or_else(|| {
        let least = (0..3).min_by_key(|axis| along[*axis].abs())?;
        along.cross(Vector::AXES[least]).unit()
    })?;
    let radians = |degrees: Decimal| (degrees * Decimal::PI).over(Decimal::new(180, 0)).unwrap_or_default();
    let length = if locked {
        let other = (*corner - *a).angle(*b - *a);
        let rest = Decimal::from_f64(HALF_TURN - other) - degrees;
        let sine = |degrees| radians(degrees).sin();
        if rest < ANGLES[0] { None } else { (to_a.length() * sine(Decimal::from_f64(other))).over(sine(rest)) }?
    } else {
        to_b.length()
    };
    let angle = radians(degrees);
    let mut shape = shape.clone();
    shape.points_mut()[2] = exact(*corner + (along * angle.cos() + across * angle.sin()) * length);
    Some(shape)
}

/// A calculated point without the last places, where rounding leaves its traces. Everything that people type stays.
pub fn exact(point: Point) -> Point {
    const PLACES: i32 = 15;
    point.map(|value| value.round_places(PLACES).stripped())
}

/// A line for people that tells what a measuring line shows. Distances along the axes are seen in `axes`.
pub fn comment(shape: &Shape, axes: &Matrix<Decimal>) -> Option<String> {
    match (shape.kind(), shape.points()) {
        (ShapeKind::Distance, [a, b]) => {
            let [x, y, z] = exact(axes.transposed() * (*a - *b)).0;
            Some(format!("0 //~  DIST: {} DX: {x} DY: {y} DZ: {z}", length(shape)?))
        }
        (ShapeKind::Protractor, _) => Some(format!(
            "0 //~  ANGLE: {} LENGTH: {}",
            Decimal::from_f64(angle(shape)?).round_places(4),
            length(shape)?
        )),
        _ => None,
    }
}

/// A picture to draw over, made so much larger that a line on it gets another length. The place where the line starts
/// stays where it is on the picture. Nothing if one of the lengths is zero.
pub fn calibrated(backdrop: &Backdrop, line: [Point; 2], length: Decimal) -> Option<Backdrop> {
    let factor = length.over((line[1] - line[0]).length()).filter(|factor| !factor.is_zero())?.abs();
    let start: Point = (backdrop.placement().matrix.transposed() * line[0].real()).to();
    let tidy = |value: Decimal| value.tidy(Tidy::Usual);
    let mut origin = backdrop.origin;
    for axis in [0, 1] {
        origin[axis] = tidy(start[axis] + (origin[axis] - start[axis]) * factor);
    }
    Some(Backdrop { origin, scale: backdrop.scale.map(|size| tidy(size * factor)), ..backdrop.clone() })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "a test may stop")]
mod tests {
    use mesh::Placement;

    use super::*;

    /// What lies under the start of the line on the picture stays there, however the picture is turned.
    #[test]
    fn a_line_on_the_picture_gets_its_length_and_keeps_its_start() {
        let number = |text: &str| text.parse::<Decimal>().unwrap();
        let point = |numbers: [&str; 3]| Vector(numbers.map(number));
        let picture = Backdrop {
            origin: point(["10", "-4", "3"]),
            angles: point(["30", "20", "70"]),
            scale: [number("40"), number("30")],
            path: String::new(),
        };
        let line = [point(["7", "2", "1"]), point(["7", "2", "6"])];
        let larger = calibrated(&picture, line, number("20")).unwrap();
        assert_eq!(larger.scale, [number("160"), number("120")]);
        let on_picture = |picture: &Backdrop| {
            let Placement { matrix, offset } = picture.placement();
            let [x, y, _] = (matrix.transposed() * (line[0].real() - offset)).0;
            [x / picture.scale[0].to_f64(), y / picture.scale[1].to_f64()]
        };
        let (before, after) = (on_picture(&picture), on_picture(&larger));
        assert!((0..2).all(|axis| (before[axis] - after[axis]).abs() < 1e-5), "{before:?} {after:?}");
        assert_eq!(calibrated(&picture, [line[0]; 2], Decimal::ONE), None);
    }

    /// proves: INT-088 DLG-016 DLG-017 DLG-018 DLG-019
    #[test]
    fn a_length_in_one_unit_gives_the_others() {
        let texts = |lengths: Lengths| {
            [lengths.ldu, lengths.mm, lengths.studs, lengths.inches].map(|length| length.stripped().to_string())
        };
        assert_eq!(texts(Lengths::from_ldu(Decimal::new(64, 0))), ["64", "25.6", "3.2", "1"]);
        assert_eq!(
            texts(Lengths::from_mm(Decimal::new(-8, 0))),
            ["-20", "-8", "-1", "-.31496062992125984251968503937008"]
        );
        assert_eq!(texts(Lengths::from_studs(Decimal::new(225, 2))), ["45", "18", "2.25", ".703125"]);
        assert_eq!(texts(Lengths::from_inches(Decimal::new(5, 1))), ["32", "12.8", "1.6", ".5"]);
        assert_eq!(texts(Lengths::from_ldu(Decimal::new(17, 0)))[2], ".9", "studs have one place: .85 goes up");
    }
}
