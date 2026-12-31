//! Where lines and surfaces meet. The limits are those of the original program: existing parts were made with them.

use crate::lines::along;
use crate::{Exact, Scalar, Vector, nearest_on_triangle};

/// How far outside of a triangle, as a part of its sides, or beyond the end of a line something may be and still meet.
const SLACK: f64 = 1e-5;

/// Surfaces that are this close to each other touch.
const TOUCHING: f64 = 3e-6;

/// Coordinates are often rounded to three places, so corners that are this close to each other are one corner.
const ONE_CORNER: f64 = 1e-3;

/// The middle of this triangle is not on any line a person would draw through it, so what is found there counts for all
/// of it.
const INSIDE: [f64; 3] = [0.432, 0.256, 0.312];

/// Where a line meets the plane of a triangle: how far on the way to the second and to the third corner, and how many
/// lengths of the direction away from its start. Nothing if they run side by side.
fn meet<S: Scalar>(from: Vector<S>, direction: Vector<S>, [a, b, c]: [Vector<S>; 3]) -> Option<[S; 3]> {
    let (first, second, start) = (b - a, c - a, from - a);
    let across = direction.cross(second);
    let turned = start.cross(first);
    let size = first.dot(across);
    Some([start.dot(across).over(size)?, direction.dot(turned).over(size)?, second.dot(turned).over(size)?])
}

/// How many times its direction a line goes from a point to a triangle, if it meets it; negative on the other side. Its
/// sides count, and what is outside of it by this part of them.
fn through<S: Scalar>(from: Vector<S>, direction: Vector<S>, corners: [Vector<S>; 3], slack: S) -> Option<S> {
    let [u, v, distance] = meet(from, direction, corners)?;
    (u >= -slack && v >= -slack && u + v <= S::ONE + slack).then_some(distance)
}

/// How many times its direction a line goes from a point to a triangle, if it meets it; negative on the other side. The
/// sides of the triangle count.
pub fn line_on_triangle<S: Scalar>(from: Vector<S>, direction: Vector<S>, corners: [Vector<S>; 3]) -> Option<S> {
    through(from, direction, corners, S::ZERO)
}

/// How far from a point, in a direction of length 1, a straight line goes through a triangle, as [`line_on_triangle`]
/// does, but with the limits for parts and not if it runs nearly along the triangle.
pub fn distance_along(from: Vector, direction: Vector, corners: [Vector; 3]) -> Option<f64> {
    through(from, direction, corners, SLACK).filter(|_| Vector::normal(corners).dot(direction).abs() >= SLACK)
}

/// Whether a line between two points goes through a triangle. It may also touch it.
pub fn pierces([from, to]: [Vector; 2], corners: [Vector; 3]) -> bool {
    let way = to - from;
    let reach = -SLACK..=way.length() + SLACK;
    way.unit().and_then(|way| distance_along(from, way, corners)).is_some_and(|distance| reach.contains(&distance))
}

/// The point where a line between two points goes through a triangle.
pub fn piercing(ends: [Exact; 2], corners: [Exact; 3]) -> Option<Exact> {
    if pierces(ends.map(Vector::real), corners.map(Vector::real)) { on_plane(ends, corners) } else { None }
}

/// The point where a line through two points goes through the plane of a triangle.
fn on_plane([from, to]: [Exact; 2], corners: [Exact; 3]) -> Option<Exact> {
    let [.., part] = meet(from, to - from, corners)?;
    Some(from.toward(to, part))
}

/// The point where two lines between points cross or touch. If they pass each other closely, it is on the second one.
pub fn crossing(line: [Exact; 2], other: [Exact; 2]) -> Option<Exact> {
    let [seen, across] = [line, other].map(|ends| ends.map(Vector::real));
    if pierces(across, upright(seen, across)) { on_plane(other, upright(line, other)) } else { None }
}

/// The triangle that stands upright on a line, seen from another one that may cross it.
fn upright<S: Scalar>([from, to]: [Vector<S>; 2], [start, end]: [Vector<S>; 2]) -> [Vector<S>; 3] {
    let up = (to - from).cross(end - start);
    [from - up, to, from + up]
}

/// The triangles a surface with three or four corners consists of.
pub fn triangles<T: Copy>(corners: &[T]) -> impl Iterator<Item = [T; 3]> {
    let halves = [[0, 1, 2], [2, 3, 0]];
    let count = corners.len().saturating_sub(2).min(2);
    halves.into_iter().take(count).map(|half| half.map(|at| corners[at]))
}

/// The lines around a surface.
pub fn sides<T: Copy>(corners: &[T]) -> impl Iterator<Item = [T; 2]> {
    (0..corners.len()).map(|at| [corners[at], corners[(at + 1) % corners.len()]])
}

/// All points where a side of one surface goes through the other one.
fn meeting_points(surface: &[Exact], other: &[Exact]) -> Vec<Exact> {
    let through = |surface: &[Exact], other: &[Exact]| -> Vec<Exact> {
        triangles(surface).flat_map(|half| sides(other).filter_map(move |side| piercing(side, half))).collect()
    };
    [through(surface, other), through(other, surface)].concat()
}

/// The two points that are farthest apart. Nothing if that is not more than `least`.
fn farthest(points: &[Exact], least: f64) -> Option<[Exact; 2]> {
    let pairs = points.iter().enumerate().flat_map(|(at, a)| points[at + 1..].iter().map(move |b| [*a, *b]));
    let pairs = pairs.map(|[a, b]| ((b - a).real().length(), [a, b])).filter(|(length, _)| *length > least);
    pairs.max_by(|(a, _), (b, _)| a.total_cmp(b)).map(|(_, pair)| pair)
}

/// The line where two surfaces go through each other, if it is longer than `least`; several if the points where their
/// sides do are not on one line, as they are bent.
pub fn meeting_lines(surface: &[Exact], other: &[Exact], least: f64) -> Vec<[Exact; 2]> {
    let points = meeting_points(surface, other);
    let Some(ends) = farthest(&points, least) else { return vec![] };
    if points.iter().all(|point| along(ends.map(Vector::real), point.real())[1] < least) {
        return vec![ends];
    }
    let halves = triangles(surface).flat_map(|half| triangles(other).map(move |other| (half, other)));
    halves.filter_map(|(half, other)| farthest(&meeting_points(&half, &other), least)).collect()
}

/// A point inside a triangle.
pub fn inner_point([a, b, c]: [Vector; 3]) -> Vector {
    a * INSIDE[0] + b * INSIDE[1] + c * INSIDE[2]
}

/// Whether two surfaces have more in common than a corner of both: one goes through the other, lies on it or touches it
/// with a side. Two surfaces with the same corners in the same order lie on each other completely and are not found.
pub fn meets(surface: &[Vector], other: &[Vector]) -> bool {
    let is_within = |point: Vector, corners: [Vector; 3]| {
        (nearest_on_triangle(point, corners) - point).length() < TOUCHING
            && corners.iter().all(|corner| (*corner - point).length() >= ONE_CORNER)
    };
    // A side of one that has a point in the other ends there, or has a point there in its plane or in one that stands
    // upright on one of its sides.
    let enters = |surface: &[Vector], other: &[Vector]| {
        triangles(surface).any(|[a, b, c]| {
            let front = Vector::normal([a, b, c]);
            let planes = [
                [a, front],
                [a, -front],
                [a, (b - a).cross(front)],
                [b, (c - b).cross(front)],
                [c, (a - c).cross(front)],
            ];
            let height = |point: Vector, [place, normal]: [Vector; 2]| (point - place).dot(normal);
            let is_beyond = |plane: &[Vector; 2]| {
                let far = TOUCHING * plane[1].length();
                other.iter().all(|point| height(*point, *plane) > far)
            };
            !planes.iter().any(is_beyond)
                && sides(other).any(|[from, to]| {
                    let hits = planes[1..].iter().filter_map(|plane| {
                        let [start, end] = [from, to].map(|point| height(point, *plane));
                        (start * end < 0.0).then(|| from.toward(to, start / (start - end)))
                    });
                    [from].into_iter().chain(hits).any(|point| is_within(point, [a, b, c]))
                })
        })
    };
    enters(surface, other) || enters(other, surface)
}

/// How long the part of a line is that lies over a triangle, as seen from its front or back.
pub fn length_over([from, to]: [Vector; 2], corners: [Vector; 3]) -> f64 {
    let front = Vector::normal(corners);
    let (mut start, mut end) = (0.0_f64, 1.0_f64);
    for [a, b] in sides(&corners) {
        // Positive on the inner side of this side.
        let [first, last] = [from, to].map(|point| (b - a).cross(point - a).dot(front));
        let part = first / (first - last);
        if first < 0.0 {
            start = start.max(part);
        }
        if last < 0.0 {
            end = end.min(part);
        }
    }
    (end - start).max(0.0) * (to - from).length()
}
