//! Which lines are folds between surfaces.
//!
//! Every file is looked at alone, so that all its uses share a model. Where two files join, light therefore depends on
//! the points that the conditional lines at the border name, and half of the primitives name points of the plane that
//! touches the round surface there instead of points of the next surface. Such joins stay visible as a faint crease.

use ldraw::{Drawn, Meaning, Shape, ShapeKind};
use mesh::Fold;

/// The folds that some lines make: the edges and the conditional lines among them.
pub fn folds_in<'a>(lines: impl Iterator<Item = &'a Meaning>) -> impl Iterator<Item = Fold> {
    lines.filter_map(|meaning| match Drawn::of(meaning)? {
        Drawn::Shape(shape) => fold_of(shape),
        _ => None,
    })
}

/// The fold that a shape makes, if it is an edge or a conditional line.
pub fn fold_of(shape: &Shape) -> Option<Fold> {
    let point = |at: usize| shape.points()[at].drawn();
    let beside = match shape.kind() {
        ShapeKind::Line => None,
        ShapeKind::Conditional => Some([point(2), point(3)]),
        _ => return None,
    };
    Some(Fold { ends: [point(0), point(1)], beside })
}
