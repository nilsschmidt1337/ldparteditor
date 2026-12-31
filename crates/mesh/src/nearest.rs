use crate::{Scalar, Vector, crossing::triangles};

/// The point between two ends that is nearest to another one.
pub fn nearest_on_segment<S: Scalar>(to: Vector<S>, [a, b]: [Vector<S>; 2]) -> Vector<S> {
    let way = b - a;
    let part = way.dot(to - a).over(way.dot(way)).unwrap_or(S::ZERO);
    if part <= S::ZERO {
        a
    } else if part >= S::ONE {
        b
    } else {
        a.toward(b, part)
    }
}

/// The first of some points that is nearest to another one.
fn nearest<S: Scalar>(to: Vector<S>, points: impl IntoIterator<Item = Vector<S>>) -> Option<Vector<S>> {
    let distance = |point: Vector<S>| (to - point).dot(to - point);
    points.into_iter().reduce(|best, next| if distance(next) < distance(best) { next } else { best })
}

/// The point of a triangle that is nearest to another one.
pub fn nearest_on_triangle<S: Scalar>(to: Vector<S>, [a, b, c]: [Vector<S>; 3]) -> Vector<S> {
    let normal = Vector::normal([a, b, c]);
    let sides = [[a, b], [b, c], [c, a]];
    let above = |[from, end]: [Vector<S>; 2]| (end - from).cross(to - from).dot(normal) >= S::ZERO;
    if sides.into_iter().all(above)
        && let Some(height) = (to - a).dot(normal).over(normal.dot(normal))
    {
        return to - normal * height;
    }
    nearest(to, sides.map(|side| nearest_on_segment(to, side))).unwrap_or(a)
}

/// The point of a surface with three or four corners that is nearest to another one.
pub fn nearest_on_surface<S: Scalar>(to: Vector<S>, corners: &[Vector<S>]) -> Option<Vector<S>> {
    nearest(to, triangles(corners).map(|half| nearest_on_triangle(to, half)))
}
