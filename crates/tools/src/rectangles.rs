use std::collections::BTreeSet;

use decimal::{Decimal, Tidy};
use ldraw::{Colour, Point, Quad, Reference, Shape, ShapeKind, is_flat, is_line};
use mesh::{Matrix, Placement, Vector, VertexKey};

use crate::draft::{Draft, Extent, Pair, ShapeId};
use crate::settings::{Kind, Unit, settings};
use crate::sound::tidied;
use crate::tool::{Input, Operation, Output, Refusal, Select};

/// Joined triangles and what became of them while showing the result.
const JOINED: Colour = Colour::Code(14);
const RECTANGLE: Colour = Colour::Code(1);

/// The largest angle between triangles that other tools join.
const FLAT: Decimal = Decimal::new(95, 2);

/// The rect primitives, and which of their edges have a line. The first edge goes from the first to the second corner.
pub(crate) const RECTANGLES: [(&str, [bool; 4]); 5] = [
    ("rect.dat", [true, true, true, true]),
    ("rect1.dat", [false, true, false, false]),
    ("rect2a.dat", [false, true, true, false]),
    ("rect2p.dat", [true, false, true, false]),
    ("rect3.dat", [false, true, true, true]),
];

settings! {
    /// Joins pairs of triangles to quads and turns rectangles with edge lines into rect primitives.
    pub struct JoinRectangles {
        triangles: bool = true, "Join triangles", Kind::Switch, "";
        angle: Decimal = FLAT, "Flat up to",
            Kind::Number { least: Decimal::ZERO, most: Decimal::new(90, 0), unit: Unit::Angle },
            "Triangles that meet at a larger angle stay.", when "triangles" = ["true"];
        rectangles: bool = false, "Make rect primitives", Kind::Switch,
            "Rectangles and parallelograms with edge lines become rect.dat and its variants.";
        beside_conditional: bool = false, "Also beside conditional lines", Kind::Switch, "",
            when "rectangles" = ["true"];
        any_matrix: bool = false, "Also with uneven matrices", Kind::Switch,
            "Allows matrices that are sheared or turned and have decimals.", when "rectangles" = ["true"];
        coloured: bool = false, "Show the result in colours", Kind::Switch,
            "New quads become yellow, new rect primitives blue.";
        scope: Extent = Extent::Part, "Work on", Extent::KIND, "";
    }
}

/// How much longer one diagonal is than the other one in the quad that two triangles can become. The most regular quad
/// has 1.
fn unevenness(draft: &Draft, pair: &Pair, angle: Decimal) -> Option<Decimal> {
    let [one, other] = [draft.get(pair.triangles[0])?, draft.get(pair.triangles[1])?];
    let [a, b, c, d] = pair.points;
    let bends = |one: [Point; 3], other: [Point; 3], either_side: bool| {
        let bend = Vector::normal(one).angle(Vector::normal(other));
        let bend = if either_side { bend.min(180.0 - bend) } else { bend };
        // The original can't tell angles below this from zero.
        bend >= 1e-6 && bend > angle.to_f64()
    };
    if !one.is_own()
        || !other.is_own()
        || one.shape.colour != other.shape.colour
        || !draft.are_alike(one, other)
        || one.clockwise != other.clockwise
        || bends([a, b, d], [b, c, d], true)
        || bends([a, b, c], [c, d, a], false)
        || Quad::new(&pair.points).inward_corner().is_some()
        || is_line(&pair.points)
    {
        return None;
    }
    let diagonal = |a: Point, b: Point| (a - b).dot(a - b) + Decimal::ONE;
    let (one_way, other_way) = (diagonal(a, c), diagonal(b, d));
    one_way.max(other_way).checked_div(one_way.min(other_way))
}

/// Joins a triangle with the neighbour that gives the most regular quad. Neighbours that were `chosen` go first. Tells
/// the new quad and how many conditional lines were between them.
fn join(
    draft: &mut Draft,
    triangle: ShapeId,
    angle: Decimal,
    is_chosen: impl Fn(&ShapeId) -> bool,
    colour: Option<Colour>,
) -> Option<(ShapeId, usize)> {
    let [a, b, c] = *draft.get(triangle)?.corners() else { return None };
    let pairs = [[a, b], [a, c], [b, c]].into_iter().filter_map(|side| {
        let pair = draft.pair(draft.faces_between(side).try_into().ok()?)?;
        Some(((!pair.triangles.iter().all(&is_chosen), unevenness(draft, &pair, angle)?), pair))
    });
    let (_, pair) = pairs.min_by_key(|(order, _)| *order)?;
    let [first, second] = pair.triangles;
    let quad = Shape::quad(colour.unwrap_or(draft.get(first)?.shape.colour), pair.points);
    _ = draft.remove(first);
    let quad = *draft.swap(second, [quad]).first()?;
    let [a, b, c, d] = pair.corners;
    let across = [[a, c], [b, d]].map(|diagonal| draft.lines_between(diagonal, ShapeKind::Conditional)).concat();
    across.iter().for_each(|line| _ = draft.remove(*line));
    Some((quad, across.len()))
}

/// Joins flat pairs of triangles to quads that are new since the `first` one, or of one of them and a neighbour.
pub(crate) fn join_triangles(draft: &mut Draft, first: ShapeId) {
    let new = first..draft.next();
    for triangle in new.clone() {
        join(draft, triangle, FLAT, |id| new.contains(id), None);
    }
}

impl JoinRectangles {
    /// The rect primitive that can stand for a quad and lines at its edges, with those lines.
    fn rectangle(&self, draft: &Draft, quad: ShapeId) -> Option<(Reference, Vec<ShapeId>)> {
        let piece = draft.get(quad)?;
        let mut corners = <[Point; 4]>::try_from(piece.shape.points()).ok()?;
        let [a, b, c, d] = corners;
        if a + c != b + d {
            return None;
        }
        let between = |kind| piece.edges().map(move |edge| draft.lines_between(edge, kind).first().copied());
        if !self.beside_conditional && between(ShapeKind::Conditional).any(|line| line.is_some()) {
            return None;
        }
        let mut lines: Vec<_> = between(ShapeKind::Line).collect();
        if piece.clockwise == Some(true) {
            // The corners of the primitives go the other way round.
            corners[1..].reverse();
            lines.reverse();
        }
        // The first corner of the primitive may be any corner of the quad.
        let fits = |edges: &[bool; 4], first: usize| (0..4).all(|at| edges[at] == lines[(first + at) % 4].is_some());
        let first = |(name, edges)| Some((name, (0..4).find(|first| fits(&edges, *first))?));
        let (name, first) = RECTANGLES.into_iter().find_map(first)?;
        let half = Decimal::new(5, 1);
        let [a, b, d] = [0, 1, 3].map(|step| corners[(first + step) % 4]);
        // As a file has them. The corners have to be at the same places still.
        let [x, z] = [b - a, d - a].map(|side| tidied(side * half));
        let offset = (corners[0] + corners[2]) * half;
        let is_there = |corner, way| VertexKey::new(corner) == VertexKey::new(offset + way);
        let matrix = with_thickness([x, z.cross(x) * Decimal::TWO, z])?;
        // As it isn't flat, one value in every row is also one in every column.
        let is_straight = matrix.0.iter().all(|row| row.0.iter().filter(|value| !value.is_zero()).count() == 1);
        if !is_there(a, -x - z) || !is_there(b, x - z) || !(self.any_matrix || is_straight || !has_decimals(&matrix)) {
            return None;
        }
        let placement = Placement { matrix, offset };
        let colour = if self.coloured { RECTANGLE } else { piece.shape.colour };
        Some((Reference { colour, placement, name: name.into() }, lines.into_iter().flatten().collect()))
    }
}

/// The matrix with these columns. As the primitives are flat, the second one may be any that isn't in their plane; the
/// first axis for which that is so makes the shortest text. There is none for a surface without height.
fn with_thickness(columns: [Point; 3]) -> Option<Matrix<Decimal>> {
    let [x, y, z] = columns;
    if (y.length() - Decimal::ONE).abs() <= Decimal::new(1, 6) {
        return Some(Matrix::from_columns(columns));
    }
    let along = |axis: usize| {
        let is_negative = y[axis].tidy(Tidy::Usual).is_negative();
        Matrix::from_columns([x, Vector::AXES[axis] * if is_negative { -Decimal::ONE } else { Decimal::ONE }, z])
    };
    [1, 0, 2].map(along).into_iter().find(|matrix| !is_flat(matrix))
}

fn has_decimals(matrix: &Matrix<Decimal>) -> bool {
    matrix.0.iter().flat_map(|row| row.0).any(|value| {
        let value = value.tidy(Tidy::Usual);
        value != value.round_places(0)
    })
}

impl Operation for JoinRectangles {
    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let mut draft = Draft::new(input);
        let faces = self.scope.faces(&draft)?;
        let chosen = if self.scope == Extent::Selection { faces.iter().copied().collect() } else { BTreeSet::new() };
        let (mut quads, mut conditional, mut rectangles, mut edges) = (0, 0, 0, 0);
        for face in faces {
            let Some(piece) = draft.get(face) else { continue };
            let mut quad = face;
            if piece.shape.kind() == ShapeKind::Triangle {
                if !self.triangles {
                    continue;
                }
                let colour = self.coloured.then_some(JOINED);
                let is_chosen = |id: &ShapeId| chosen.contains(id);
                let joined = join(&mut draft, face, self.angle, is_chosen, colour);
                let Some((joined, between)) = joined else { continue };
                quad = joined;
                quads += 1;
                conditional += between;
            }
            if self.rectangles
                && let Some((reference, lines)) = self.rectangle(&draft, quad)
            {
                draft.swap_for_text(quad, reference.to_string());
                rectangles += 1;
                edges += lines.len();
                lines.into_iter().for_each(|line| _ = draft.remove(line));
            }
        }
        Ok(draft
            .finish(Select::These(<_>::default()))
            .count(quads, "pair of triangles joined", "pairs of triangles joined")
            .count(rectangles, "rect primitive", "rect primitives")
            .count(conditional, "conditional line removed", "conditional lines removed")
            .count(edges, "line removed", "lines removed"))
    }
}
