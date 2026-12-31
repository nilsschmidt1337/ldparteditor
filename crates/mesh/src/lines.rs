//! Lines that lie on each other.

use crate::groups::groups;
use crate::{Exact, Near, Vector};

/// Lines that are this close to each other touch.
const TOUCHING: f64 = 0.001;
/// Lines whose directions differ by less than this go the same way.
const PARALLEL: f64 = 1e-5;

/// How far a point is along a line from its start, and how far beside it if the line went on forever.
pub(crate) fn along([start, end]: [Vector; 2], point: Vector) -> [f64; 2] {
    let (way, to_point) = ((end - start).unit().unwrap_or(Vector::ZERO), point - start);
    [to_point.dot(way), to_point.cross(way).length()]
}

/// Whether two lines lie on one straight line and touch.
fn continues([start, end]: [Vector; 2], other: [Vector; 2]) -> bool {
    let [way, direction] = [[start, end], other].map(|[a, b]| (b - a).unit().unwrap_or(Vector::ZERO));
    let [[from, aside], [to, off]] = other.map(|point| along([start, end], point));
    way.cross(direction).length() < PARALLEL
        && aside.max(off) < TOUCHING
        && from.min(to) < (end - start).length() + TOUCHING
        && from.max(to) > -TOUCHING
}

/// Makes one line of all that lie on each other or continue each other.
pub fn united(lines: &[[Exact; 2]]) -> Vec<[Exact; 2]> {
    let tree = Near::of(lines);
    let seen: Vec<[Vector; 2]> = lines.iter().map(|ends| ends.map(Vector::real)).collect();
    let touching = |line: usize| {
        let near = tree.beside(&seen[line], 2.0 * TOUCHING).into_iter();
        near.filter(|other| continues(seen[line], seen[*other])).collect::<Vec<_>>()
    };
    let united = groups(lines.len(), touching).into_iter().filter_map(|group| {
        let place = |point: &Exact| along(seen[group[0]], point.real())[0];
        let ends = || group.iter().flat_map(|line| lines[*line]);
        let start = ends().min_by(|a, b| place(a).total_cmp(&place(b)))?;
        Some([start, ends().max_by(|a, b| place(a).total_cmp(&place(b)))?])
    });
    united.collect()
}
