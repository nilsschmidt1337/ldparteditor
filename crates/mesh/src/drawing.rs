//! Areas in a flat drawing: only x and y count.

use decimal::Decimal;

use crate::crossing::sides;
use crate::{Exact, Scalar, Vector};

/// Points closer than this only differ by the limits of calculation.
const SAME: f64 = 1e-9;

/// The area two directions span; negative if the second one is clockwise from the first one.
fn cross<S: Scalar>(a: Vector<S>, b: Vector<S>) -> S {
    a[0] * b[1] - a[1] * b[0]
}

/// Twice the area of a triangle; negative if its corners go clockwise.
pub fn turn<S: Scalar>([a, b, c]: [Vector<S>; 3]) -> S {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

/// Whether a triangle has a point inside of it or on its sides.
fn holds<S: Scalar>(corners: [Vector<S>; 3], point: Vector<S>) -> bool {
    let [a, b, c] = corners;
    let turns = [[a, b], [b, c], [c, a]].map(|[a, b]| turn([a, b, point]));
    turns.iter().all(|turn| *turn >= S::ZERO) || turns.iter().all(|turn| *turn <= S::ZERO)
}

/// The point where two lines cross or touch. If they lie on each other it is the last one of the second line.
fn meet([a, to]: [Exact; 2], [b, end]: [Exact; 2]) -> Option<Exact> {
    let (way, other, between) = (to - a, end - b, a - b);
    let ([first, second], size) = ([other, way].map(|line| cross(line, between)), cross(way, other));
    let part = if let Some(part) = second.checked_div(size) {
        let is_on = |part| (Decimal::ZERO..=Decimal::ONE).contains(&part);
        Some(part).filter(|part| is_on(*part) && first.checked_div(size).is_some_and(is_on))
    } else {
        let [from, to] = [a, to].map(|end| (end - b).dot(other).checked_div(other.dot(other)));
        let (least, most) = (from.min(to)?.max(Decimal::ZERO), from.max(to)?.min(Decimal::ONE));
        (first.is_zero() && second.is_zero() && least < most).then_some(most)
    };
    Some(b + other * part?)
}

/// The corners of the area that two triangles have in common, in their order around it. Fewer than three if they only
/// touch.
pub fn overlap(first: [Exact; 3], second: [Exact; 3]) -> Vec<Exact> {
    let [of_first, of_second] = [(first, second), (second, first)]
        .map(|(own, other)| own.into_iter().filter(|point| holds(other, *point)).collect::<Vec<_>>());
    if let Some(inner) = [&of_first, &of_second].into_iter().find(|inner| inner.len() == 3) {
        return inner.clone();
    }
    let crossings = sides(&second).flat_map(|side| sides(&first).filter_map(move |other| meet(side, other)));
    let mut corners: Vec<(Exact, Vector)> = Vec::new();
    for point in crossings.chain(of_second).chain(of_first) {
        let place = point.real();
        if corners.iter().all(|(_, corner)| (*corner - place).length() >= SAME) {
            corners.push((point, place));
        }
    }
    let middle = corners.iter().fold(Vector::ZERO, |sum, (_, corner)| sum + *corner) * (1.0 / corners.len() as f64);
    let angles = corners.iter().map(|(_, corner)| (corner[1] - middle[1]).atan2(corner[0] - middle[0]));
    let mut around: Vec<(f64, Exact)> = angles.zip(corners.iter().map(|(corner, _)| *corner)).collect();
    let start = around.first().map_or(0.0, |(angle, _)| *angle);
    around.sort_by(|a, b| (a.0 < start).cmp(&(b.0 < start)).then(a.0.total_cmp(&b.0)));
    around.into_iter().map(|(_, corner)| corner).collect()
}
