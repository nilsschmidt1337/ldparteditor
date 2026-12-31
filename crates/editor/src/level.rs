//! Where a place on the screen is in the part: how deep, when something is drawn by hand.

use decimal::Decimal;
use ldraw::{Point, Shape};
use mesh::Vector;
use tools::Snap;

/// Surfaces that are seen nearly from their edge say nothing about how deep a place is: less than this part of them is
/// seen.
const EDGE_ON: f64 = 0.02;
/// Differences in depth below this come from calculating.
const TRACE: f64 = 1e-6;
/// How exactly places on slanted surfaces are written.
const PLACES: i32 = 4;

/// The place under the pointer on the steps of movements, given one place that is `seen` there and the direction
/// `along` which is looked. It lies on the surface that is there, where people draw on; or else as deep as the point
/// `before`, so that what is drawn stays level.
pub(crate) fn place(seen: Vector, along: Vector, snap: &Snap, surface: Option<&Shape>, before: Option<Point>) -> Point {
    let straight = (0..3).find(|axis| along[*axis].abs() > 1.0 - TRACE);
    let on_plane =
        |through: Point, facing: Vector| seen + along * ((through.real() - seen).dot(facing) / along.dot(facing));
    if let Some((through, facing)) = surface.and_then(plane).filter(|(_, facing)| facing.dot(along).abs() > EDGE_ON) {
        let steepest = || (0..3).max_by(|a, b| facing[*a].abs().total_cmp(&facing[*b].abs()));
        let mut place = snap.place(on_plane(through, facing));
        if let Some(axis) = straight.or_else(steepest) {
            // The steps would leave the surface in the direction in which it faces, so that follows from the others.
            place[axis] = through[axis];
            let rest = (place - through).real().dot(facing) / facing[axis];
            if rest.abs() > TRACE {
                place[axis] = Decimal::from_f64(place[axis].to_f64() - rest).round_places(PLACES);
            }
        }
        return place;
    }
    let Some(before) = before else { return snap.place(seen) };
    let mut place = snap.place(on_plane(before, along));
    if let Some(axis) = straight {
        place[axis] = before[axis];
    }
    place
}

/// A point of a surface, and the direction it faces.
fn plane(surface: &Shape) -> Option<(Point, Vector)> {
    let through = *surface.points().first()?;
    let facing = match surface.points() {
        [a, b, c] => (*b - *a).cross(*c - *a),
        [a, b, c, d] => (*c - *a).cross(*d - *b),
        _ => return None,
    };
    Some((through, facing.real().unit()?))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "a test may stop")]
mod tests {
    use decimal::Decimal;
    use ldraw::Colour;

    use super::*;

    fn at(numbers: [&str; 3]) -> Point {
        Vector(numbers.map(|number| number.parse().unwrap()))
    }

    fn triangle(corners: [[&str; 3]; 3]) -> Shape {
        Shape::triangle(Colour::MAIN, corners.map(at))
    }

    fn found(seen: [f64; 3], along: [f64; 3], surface: Option<Shape>, before: Option<Point>) -> [String; 3] {
        let mut snap = Snap::default();
        snap.steps[1].shift = "0.5".parse::<Decimal>().unwrap();
        let along = Vector(along).unit().unwrap();
        place(Vector(seen), along, &snap, surface.as_ref(), before).0.map(|value| value.to_string())
    }

    #[test]
    fn a_place_is_on_the_surface_that_is_there() {
        let top = triangle([["0", "-3.12345", "0"], ["9", "-3.12345", "0"], ["0", "-3.12345", "9"]]);
        assert_eq!(found([1.7, 4.0, 2.2], [0.0, 1.0, 0.0], Some(top.clone()), None), ["1.5", "-3.12345", "2"]);
        // From a corner too.
        assert_eq!(found([1.7, -3.12345, 2.2], [1.0, 1.0, 1.0], Some(top), None), ["1.5", "-3.12345", "2"]);
        let slanted = triangle([["0", "0", "0"], ["9", "3", "0"], ["0", "0", "9"]]);
        assert_eq!(found([1.7, 4.0, 2.2], [0.0, 1.0, 0.0], Some(slanted), None), ["1.5", ".5", "2"]);
        let edge_on = triangle([["0", "0", "0"], ["0", "9", "0"], ["0", "0", "9"]]);
        assert_eq!(found([1.7, 4.0, 2.2], [0.0, 1.0, 0.0], Some(edge_on), None), ["1.5", "4", "2"]);
    }

    #[test]
    fn a_place_beside_everything_is_as_deep_as_the_point_before() {
        let before = Some(at(["7", ".123", "9"]));
        assert_eq!(found([1.7, 4.0, 2.2], [0.0, -1.0, 0.0], None, before), ["1.5", ".123", "2"]);
        assert_eq!(found([1.7, 4.0, 2.2], [0.0, 1.0, 0.0], None, None), ["1.5", "4", "2"]);
        // Nothing is exactly as deep in a view from a corner, so only the steps count.
        assert_eq!(found([0.0, 0.0, 0.0], [0.0, 1.0, 1.0], None, Some(at(["5", "2", "2"]))), ["0", "2", "2"]);
    }
}
