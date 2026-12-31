//! Outlines in the plane of the first two axes. The third coordinate of all points is left out.

use std::collections::VecDeque;

use spade::{ConstrainedDelaunayTriangulation, Point2, Triangulation};

use crate::{Vector, crossing::sides, nearest_on_segment};

/// How many crossings of outlines are possible.
const CROSSINGS: usize = 200_000;

/// Divides the space that some closed outlines enclose into triangles that go counterclockwise and are as wide as
/// possible. All corners have whole coordinates: where outlines cross, they get a corner at the nearest one. The triangles
/// fill everything between the outermost corners, also holes and dents. Those that no side of an outline separates are
/// together in one region, so [`winding`] is the same for all of them. Nothing if the outlines cross too often.
pub fn regions<'a>(outlines: impl IntoIterator<Item = &'a [Vector]>) -> Option<Vec<Vec<[Vector; 3]>>> {
    let mut plane = ConstrainedDelaunayTriangulation::<Point2<f64>>::new();
    let mut crossings = 0;
    for outline in outlines {
        // A point that isn't a number has no place, so it is left out.
        let corners = outline.iter().filter_map(|corner| plane.insert(Point2::new(corner[0], corner[1])).ok());
        let corners: Vec<_> = corners.collect();
        let mut sides: VecDeque<_> = sides(&corners).collect();
        // `add_constraint_and_split` would do this, but its corners are only near the lines they divide, which breaks the
        // triangles around them.
        while let Some([from, to]) = sides.pop_front() {
            let crossed = plane.get_conflicting_edges_between_vertices(from, to).next();
            let crossed = crossed.map(|edge| (edge.fix().as_undirected(), edge.vertices().map(|end| end.fix())));
            let Some((edge, [start, end])) = crossed else {
                plane.add_constraint(from, to);
                continue;
            };
            crossings += 1;
            if crossings > CROSSINGS {
                return None;
            }
            let [a, b, c, d] = [from, to, start, end].map(|corner| point(plane.vertex(corner).position()));
            let [x, y, _] = a.toward(b, (c - a).cross(d - c)[2] / (b - a).cross(d - c)[2]).map(f64::round).0;
            let corner = plane.insert(Point2::new(x, y)).ok()?;
            plane.remove_constraint_edge(edge);
            sides.extend([[start, corner], [corner, end], [from, corner], [corner, to]]);
        }
    }
    let mut is_known = vec![false; plane.num_all_faces()];
    let region = plane.inner_faces().filter_map(|face| {
        let mut region = Vec::new();
        let mut next = vec![face];
        while let Some(face) = next.pop() {
            if !std::mem::replace(&mut is_known[face.index()], true) {
                region.push(face.positions().map(point));
                let open = face.adjacent_edges().into_iter().filter(|edge| !edge.is_constraint_edge());
                next.extend(open.filter_map(|edge| edge.rev().face().as_inner()));
            }
        }
        (!region.is_empty()).then_some(region)
    });
    Some(region.collect())
}

fn point(place: Point2<f64>) -> Vector {
    Vector([place.x, place.y, 0.0])
}

/// How often a closed outline goes counterclockwise around a point.
pub fn winding(outline: &[Vector], point: Vector) -> i32 {
    let turn = |[a, b]: [Vector; 2]| {
        let side = (b - a).cross(point - a)[2];
        match (a[1] <= point[1], b[1] <= point[1]) {
            (true, false) if side > 0.0 => 1,
            (false, true) if side < 0.0 => -1,
            _ => 0,
        }
    };
    sides(outline).map(turn).sum()
}

/// The area inside of a closed outline, negative if it goes clockwise.
pub fn area(outline: &[Vector]) -> f64 {
    sides(outline).map(|[a, b]| a.cross(b)[2]).sum::<f64>() / 2.0
}

/// The two curves that a curve consists of if it is divided after a part of its way. Like all curves here it is given by
/// its start, its control points and its end.
fn halves(curve: &[Vector], at: f64) -> [Vec<Vector>; 2] {
    let (mut first, mut second) = (Vec::new(), Vec::new());
    let mut points = curve.to_vec();
    while let (Some(start), Some(end)) = (points.first(), points.last()) {
        first.push(*start);
        second.push(*end);
        points = points.windows(2).map(|pair| pair[0].toward(pair[1], at)).collect();
    }
    second.reverse();
    [first, second]
}

/// Adds the ends of straight lines to `line` that replace a curve. The curve is halved until its control points are nearer
/// to them than `flatness`, but not more than 10 times, as Java's `FlatteningPathIterator` does.
pub fn straighten(curve: &[Vector], flatness: f64, line: &mut Vec<Vector>) {
    fn halve(curve: &[Vector], flatness: f64, halvings: u32, line: &mut Vec<Vector>) {
        let [start, controls @ .., end] = curve else { return line.extend(curve) };
        let distance = |control: Vector| (control - nearest_on_segment(control, [*start, *end])).length();
        if halvings == 0 || controls.iter().all(|control| distance(*control) < flatness) {
            return line.push(*end);
        }
        for half in halves(curve, 0.5) {
            halve(&half, flatness, halvings - 1, line);
        }
    }
    halve(curve, flatness, 10, line);
}

/// Where a curve with up to two control points turns from up to down or back.
pub fn bends(curve: &[Vector]) -> impl Iterator<Item = Vector> {
    // How fast it goes up, as a sum of powers of the way along the curve.
    let (square, half, rest) = match curve.windows(2).map(|pair| pair[1][1] - pair[0][1]).collect::<Vec<_>>()[..] {
        [a, b] => (0.0, (b - a) / 2.0, a),
        [a, b, c] => (a - 2.0 * b + c, b - a, a),
        // Nothing else has bends.
        _ => (0.0, 0.0, 0.0),
    };
    let root = -(half + (half * half - square * rest).sqrt().copysign(half));
    let places = [root / square, rest / root].into_iter().filter(|at| (0.0..=1.0).contains(at));
    places.filter_map(|at| halves(curve, at)[1].first().copied())
}
