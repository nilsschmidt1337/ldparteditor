use std::collections::BTreeSet;

use decimal::Decimal;
use ldraw::{Colour, Shape, ShapeKind, is_line};
use mesh::{Vector, pair};

use crate::draft::{Draft, Extent, Pair, Piece, ShapeId};
use crate::settings::settings;
use crate::tool::{Input, Operation, Output, Refusal};

settings! {
    /// Turns the common side of two triangles, so that it joins their other corners.
    pub struct TurnDiagonal {}
}

/// Whether the other diagonal covers the same surface. In a dented one it runs outside.
fn can_turn(pair: &Pair) -> bool {
    let [a, b, c, d] = pair.points;
    let before = Vector::normal([a, b, d]) + Vector::normal([b, c, d]);
    let keeps_front = |corners: [_; 3]| !is_line(&corners) && Vector::normal(corners).dot(before) > Decimal::ZERO;
    [[a, b, c], [c, d, a]].into_iter().all(keeps_front)
}

/// Turns the common side of two triangles. Conditional lines get the controls that belong to the new triangles. Tells
/// which shapes have changed.
fn turn(draft: &mut Draft, pair: &Pair) -> Vec<ShapeId> {
    let ([a, b, c, d], [first, second, third, fourth]) = (pair.corners, pair.points);
    let mut changed = pair.triangles.to_vec();
    let Some(colour) = draft.get(pair.triangles[0]).map(|piece| piece.shape.colour) else { return changed };
    for (id, corners) in pair.triangles.into_iter().zip([[first, second, third], [third, fourth, first]]) {
        draft.change(id, Shape::triangle(colour, corners));
    }
    for line in draft.lines_between([b, d], ShapeKind::Conditional) {
        let Some(colour) = draft.get(line).map(|piece| piece.shape.colour) else { continue };
        draft.change(line, Shape::conditional(colour, [first, third], [second, fourth]));
        changed.push(line);
    }
    // At every outer side, the corner that its triangle had and the one that it has now.
    let sides = [([a, b], d, third), ([b, c], d, first), ([c, d], b, first), ([d, a], b, third)];
    for (side, before, now) in sides {
        for line in draft.lines_between(side, ShapeKind::Conditional) {
            let Some(piece) = draft.get(line) else { continue };
            let mut shape = piece.shape.clone();
            if let Some(at) = piece.corners()[2..].iter().position(|control| *control == before) {
                shape.points_mut()[2 + at] = now;
                draft.change(line, shape);
                changed.push(line);
            }
        }
    }
    changed
}

impl Operation for TurnDiagonal {
    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let mut draft = Draft::new(input);
        let selected = Extent::Selection.shapes(&draft, |_| true);
        Refusal::unless_selected(!selected.is_empty(), "two triangles with a common side")?;
        let triangles = Extent::Selection.shapes(&draft, |piece| piece.shape.kind() == ShapeKind::Triangle);
        let colour = |id: ShapeId| draft.get(id).map(|piece| piece.shape.colour);
        // Among more than two triangles their colour tells which ones belong together.
        let belong = |one: ShapeId, other: ShapeId| {
            triangles.len() == 2 || colour(one) == colour(other) && colour(one) != Some(Colour::MAIN)
        };
        let mut done = BTreeSet::new();
        let (mut pairs, mut dented) = (Vec::new(), BTreeSet::new());
        for one in &triangles {
            let edges = draft.get(*one).into_iter().flat_map(Piece::edges);
            let beside: BTreeSet<_> = edges.flat_map(|edge| draft.faces_between(edge)).collect();
            let is_free = |id: &ShapeId| triangles.binary_search(id).is_ok() && !done.contains(id);
            let free = beside.into_iter().rev().filter(|other| is_free(one) && is_free(other) && belong(*one, *other));
            let (possible, others): (Vec<_>, Vec<_>) =
                free.filter_map(|other| draft.pair([*one, other])).partition(can_turn);
            dented.extend(others.into_iter().map(|others| pair(others.triangles[0], others.triangles[1])));
            if let Some(pair) = possible.into_iter().next() {
                done.extend(pair.triangles);
                pairs.push(pair);
            }
        }
        dented.retain(|triangles| triangles.iter().all(|id| !done.contains(id)));
        done.extend(dented.iter().flatten());
        let is_possible = dented.is_empty() || selected.iter().any(|id| !done.contains(id)) || !pairs.is_empty();
        Refusal::unless(is_possible, "No other diagonal covers the same surface, as it has a dent")?;
        for pair in &pairs {
            done.extend(turn(&mut draft, pair));
        }
        let mut turned = Vec::new();
        for id in selected.into_iter().filter(|id| !done.contains(id)) {
            let Some(mut shape) = draft.get(id).map(|piece| piece.shape.clone()) else { continue };
            match shape.kind() {
                ShapeKind::Triangle | ShapeKind::Quad => shape.points_mut().rotate_right(1),
                ShapeKind::Line | ShapeKind::Conditional => shape.points_mut().swap(0, 1),
                _ => continue,
            }
            draft.change(id, shape);
            turned.push(id);
        }
        let select = draft.selecting(pairs.iter().flat_map(|pair| pair.triangles).chain(turned.iter().copied()));
        let output = draft.finish(select).count(pairs.len(), "diagonal turned", "diagonals turned");
        let output = output.count(
            turned.len(),
            "other shape begins at its next corner",
            "other shapes begin at their next corner",
        );
        Ok(output.count(dented.len(), "dented pair left as it is", "dented pairs left as they are"))
    }
}
