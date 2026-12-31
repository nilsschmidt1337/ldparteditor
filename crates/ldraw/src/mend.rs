//! What is left of a shape whose points have met or have come onto one line.

use std::collections::BTreeSet;

use mesh::VertexKey;

use crate::check::{Quad, is_never_seen, is_same_point};
use crate::{Colour, IssueKind, Limits, Point, STRAIGHT, Shape, ShapeKind};

/// The corners of a surface at which its outline goes straight on or straight back.
fn straight_corners(corners: &[Point]) -> impl Iterator<Item = usize> {
    let count = corners.len();
    (0..count).filter(move |at| {
        let [before, here, after] = [at + count - 1, *at, at + 1].map(|at| corners[at % count]);
        !STRAIGHT.contains(&(before - here).angle(after - here))
    })
}

/// Whether two sides of a surface lie on one line.
pub fn is_line(corners: &[Point]) -> bool {
    straight_corners(corners).next().is_some()
}

impl Shape {
    /// What can stay of it. That is the shape itself, unless points have met or a surface has a corner that isn't one:
    /// then it is as many triangles as cover the same area, and nothing if there is no area or length left. A corner
    /// that `is_shared` with other surfaces stays one, so that no gap opens there.
    pub fn mended(self, is_shared: &dyn Fn(Point) -> bool) -> Vec<Self> {
        let mut seen = BTreeSet::new();
        let mut points = self.points().to_vec();
        points.retain(|point| seen.insert(VertexKey::new(*point)));
        let is_whole = points.len() == self.points().len();
        match (self.kind(), &points[..]) {
            (ShapeKind::Quad, [a, b, c]) => Self::triangle(self.colour, [*a, *b, *c]).mended(is_shared),
            _ if !is_whole => Vec::new(),
            (ShapeKind::Triangle, _) if is_line(&points) => Vec::new(),
            (ShapeKind::Quad, _) => match straight_corners(&points).next() {
                Some(corner) => {
                    let pieces = self.without_corner(corner, is_shared(points[corner]));
                    pieces.into_iter().flat_map(|piece| piece.mended(is_shared)).collect()
                }
                None => vec![self],
            },
            _ => vec![self],
        }
    }

    /// Whether all of it can stay, see [`Self::mended`].
    pub fn is_sound(&self) -> bool {
        matches!(&self.clone().mended(&|_| false)[..], [mended] if mended == self)
    }

    /// Whether it is a conditional line whose control points are on opposite sides from wherever one looks.
    pub fn is_never_seen(&self) -> bool {
        self.kind() == ShapeKind::Conditional
            && is_never_seen(&self.points().iter().map(|point| point.real()).collect::<Vec<_>>())
    }

    /// A surface without corners that are so close to the next one that they count as the same. Nothing if fewer than
    /// three are left.
    pub(crate) fn without_same_corners(self) -> Option<Self> {
        let points = self.points();
        let is_other = |at: &usize| !is_same_point(points[*at].real(), points[(at + 1) % points.len()].real());
        let left: Vec<Point> = (0..points.len()).filter(is_other).map(|at| points[at]).collect();
        match left[..] {
            _ if !self.kind().is_face() || left.len() == points.len() => Some(self),
            [a, b, c] => Some(Self::triangle(self.colour, [a, b, c])),
            _ => None,
        }
    }

    /// Two triangles instead of a quad, divided along the line that starts at a corner, with a conditional line between
    /// them if it can ever be seen.
    pub(crate) fn halves(&self, corner: usize) -> Vec<Self> {
        let Some([a, b, c, d]) = self.points().first_chunk().copied() else { return vec![self.clone()] };
        let [a, b, c, d] = if corner.is_multiple_of(2) { [a, b, c, d] } else { [b, c, d, a] };
        let edge = Self::conditional(Colour::EDGE, [c, a], [b, d]);
        let faces = [[a, b, c], [c, d, a]].map(|corners| Self::triangle(self.colour, corners));
        faces.into_iter().chain((!edge.is_never_seen()).then_some(edge)).collect()
    }

    /// The same surface without a dent, and not bent too much: a quad with one of them is divided.
    pub(crate) fn evened(self) -> Vec<Self> {
        let Some(corners) = self.points().first_chunk::<4>().filter(|_| self.kind() == ShapeKind::Quad) else {
            return vec![self];
        };
        let (quad, limits) = (Quad::new(corners), Limits::default());
        match quad.fault(limits) {
            Some((IssueKind::Concave, _)) => self.halves(quad.inward_corner().unwrap_or_default()),
            Some((IssueKind::Bent, _)) => self.halves(quad.bent_corner(limits)),
            _ => vec![self],
        }
    }

    /// The triangles of a quad that goes straight on at a corner: one without it, or two that meet there if something
    /// else needs it.
    pub(crate) fn without_corner(&self, corner: usize, stays: bool) -> Vec<Self> {
        let Some([a, b, c, d]) = self.points().first_chunk().copied() else { return vec![self.clone()] };
        let mut around = [a, b, c, d];
        around.rotate_left(corner % 4);
        let [here, next, opposite, last] = around;
        let is_spike = (next - here).dot(last - here) > decimal::Decimal::ZERO;
        let triangle = |corners| Self::triangle(self.colour, corners);
        if stays && !is_spike {
            vec![triangle([here, next, opposite]), triangle([opposite, last, here])]
        } else {
            vec![triangle([next, opposite, last])]
        }
    }
}
