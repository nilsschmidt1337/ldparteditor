use std::collections::{HashMap, HashSet};

use decimal::{Decimal, Tidy};
use ldraw::{Change, Document, Edit, Meaning, Point, Shape};
use mesh::VertexKey;

/// Places of coordinates that are calculated.
pub(crate) const PLACES: i32 = 6;

/// A new shape as it may stand in a part, if anything is left of it. A conditional line that never shows is nothing.
pub(crate) fn sound(shape: Shape) -> Option<Shape> {
    shape.mended(&|_| false).pop().filter(|shape| !shape.is_never_seen())
}

/// A new shape with calculated coordinates as it may stand in a part, if anything is left of it.
pub(crate) fn finished(shape: Shape) -> Option<Shape> {
    sound(shape.map(|point| rounded_point(point, PLACES)))
}

/// Replaces those shapes that an Edit would spoil by moving their points with what is [left](Shape::mended) of them.
/// Tells of how many nothing is.
pub fn mending(document: &Document, mut edit: Edit) -> (Edit, usize) {
    let is_sound = |meaning: &Meaning| meaning.shape().is_none_or(|shape| shape.is_sound());
    let spoilt = edit.changes.iter().filter_map(|change| match change {
        Change::Reshape(new) if !is_sound(new.meaning()) => {
            document.line(new.id()).filter(|old| is_sound(old.meaning())).map(|_| new.id())
        }
        _ => None,
    });
    let spoilt: HashSet<_> = spoilt.collect();
    let after = if spoilt.is_empty() { None } else { document.apply(&edit).ok() };
    let Some(after) = after else { return (edit, 0) };
    let mut users: HashMap<VertexKey, usize> = HashMap::new();
    let faces = after.document.lines().filter_map(|line| line.meaning().shape());
    for face in faces.filter(|shape| shape.kind().is_face()) {
        face.points().iter().for_each(|point| *users.entry(VertexKey::new(*point)).or_default() += 1);
    }
    let is_shared = |point: Point| users.get(&VertexKey::new(point)).is_some_and(|users| *users > 1);
    let mut lost = 0;
    for change in &mut edit.changes {
        if let Change::Reshape(line) = change
            && spoilt.contains(&line.id())
            && let Some(shape) = line.meaning().shape()
        {
            let left = (**shape).clone().mended(&is_shared);
            lost += usize::from(left.is_empty());
            let texts = left.into_iter().map(|shape| line.with_drawn(shape)).collect();
            *change = Change::Swap(line.id(), texts);
        }
    }
    (edit, lost)
}

/// A point without the traces of calculation in its coordinates.
pub(crate) fn tidied(point: Point) -> Point {
    point.map(|value| value.tidy(Tidy::Usual))
}

/// A coordinate with so many places, after its traces of calculation are removed.
pub(crate) fn rounded(value: Decimal, places: i32) -> Decimal {
    value.round_places(places).tidy(Tidy::Usual)
}

/// A point with so many places in every coordinate.
pub(crate) fn rounded_point(point: Point, places: i32) -> Point {
    point.map(|value| rounded(value, places))
}
