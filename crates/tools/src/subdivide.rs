use std::collections::{BTreeMap, BTreeSet, HashSet};

use decimal::Decimal;
use ldraw::{Colour, Point, Quad, Shape, ShapeKind};
use mesh::{Vector, VertexKey};

use crate::draft::{Corner, Draft, Extent, Piece, ShapeId};
use crate::settings::{choice, settings};
use crate::sound::{PLACES, rounded_point};
use crate::tool::{Input, Operation, Output, Refusal, Select};
use crate::triangles::split_quads;

choice! {
    /// What surfaces are divided into.
    pub enum Division {
        /// Every surface gets a quad at each corner, as in the method of Catmull and Clark.
        Quads = "quads", "Quads";
        /// Every triangle gets four, as in the method of Loop.
        Triangles = "triangles", "Triangles";
    }
}

settings! {
    /// Divides the selected surfaces into smaller ones and makes them rounder.
    pub struct Subdivide {
        into: Division = Division::Quads, "Divide into", Division::KIND,
            "Points on lines stay where they are. All conditional lines of the part are removed.";
    }
}

/// Whether only these surfaces use a corner. One of something else stays, or it would tear a gap.
fn is_free(draft: &Draft, faces: &BTreeSet<ShapeId>, corner: Corner) -> bool {
    let holds = |(id, piece): (ShapeId, &Piece)| {
        piece.shape.kind() == ShapeKind::Line || piece.is_face() && !faces.contains(&id)
    };
    !draft.at(corner).any(holds)
}

/// Where the corners of surfaces go, by the points beside them.
fn moves(draft: &Draft, faces: &BTreeSet<ShapeId>, to: fn(Point, &[Point]) -> Point) -> BTreeMap<Corner, Point> {
    // The other ends of the edges at a corner, once for each surface.
    let beside = |corner: Corner| {
        let edges = draft.faces_at(corner).flat_map(|(_, face)| face.edges());
        let others = edges.filter(|edge| edge.contains(&corner)).map(|[a, b]| if a == corner { b } else { a });
        others.map(|other| draft.point(other)).collect::<Vec<_>>()
    };
    let free = corners(draft, faces).into_iter().filter(|corner| is_free(draft, faces, *corner));
    free.map(|corner| (corner, to(draft.point(corner), &beside(corner)))).collect()
}

fn corners(draft: &Draft, faces: &BTreeSet<ShapeId>) -> BTreeSet<Corner> {
    faces.iter().filter_map(|id| draft.get(*id)).flat_map(|face| face.corners()).copied().collect()
}

/// Whether a surface can keep its front after some of its corners have moved a bit: a quad with a dent can, but not one
/// that lies on itself.
fn keeps_front(before: &Shape, after: &Shape) -> bool {
    let halves = |points: &[Point], first: usize| {
        let half = |begin: usize| Vector::normal([0, 1, 2].map(|at| points[(begin + at) % points.len()]));
        [half(first), if points.len() == 4 { half(first + 2) } else { Point::ZERO }]
    };
    let [one, other] = halves(before.points(), 0);
    let fronts = |first| halves(after.points(), first).map(|half| half.dot(one + other));
    [0, 1].into_iter().any(|first| fronts(first).iter().all(|half| !half.is_negative()))
}

/// Moves corners as far as every surface keeps its front. The others stay where they are.
fn settle(draft: &mut Draft, faces: &BTreeSet<ShapeId>, mut moves: BTreeMap<Corner, Point>) {
    // The middle of a divided line can be where a corner is.
    moves.retain(|corner, _| is_free(draft, faces, *corner));
    moves.values_mut().for_each(|point| *point = rounded_point(*point, PLACES));
    loop {
        let spoils = |id: &ShapeId| {
            let face = draft.get(*id)?;
            let after = face.moved(&moves);
            (after != face.shape && !keeps_front(&face.shape, &after)).then(|| face.corners())
        };
        let stay: BTreeSet<Corner> = faces.iter().filter_map(spoils).flatten().copied().collect();
        if stay.is_empty() {
            break;
        }
        moves.retain(|corner, _| !stay.contains(corner));
    }
    draft.move_corners(&moves);
}

/// The smaller surfaces of one: at every corner with the middles of its edges beside it.
fn pieces(shape: &Shape, into: Division) -> Vec<Shape> {
    let points = shape.points();
    let count = points.len();
    let middles: Vec<_> = (0..count).map(|at| middle(points[at], points[(at + 1) % count])).collect();
    let centre = Vector::mean(points.iter().copied()).unwrap_or_default();
    let at_corner = |at: usize| (points[at], middles[at], middles[(at + count - 1) % count]);
    let at_corners = (0..count).map(at_corner).filter_map(|(tip, next, last)| match into {
        Division::Quads => Shape::new(ShapeKind::Quad, shape.colour, &[tip, next, centre, last]),
        Division::Triangles => Shape::new(ShapeKind::Triangle, shape.colour, &[tip, next, last]),
    });
    let inner = Shape::new(ShapeKind::Triangle, shape.colour, &middles).filter(|_| into == Division::Triangles);
    at_corners.chain(inner).collect()
}

fn middle(a: Point, b: Point) -> Point {
    a.toward(b, Decimal::new(5, 1))
}

/// Where the method of Catmull and Clark moves a point: to the mean of the middles of its edges.
fn by_quads(point: Point, beside: &[Point]) -> Point {
    let middle = Vector::mean(beside.iter().copied()).unwrap_or(point);
    point.toward(middle, Decimal::new(5, 1))
}

/// Where the method of Loop moves a point.
fn by_triangles(point: Point, beside: &[Point]) -> Point {
    let turn = std::f64::consts::TAU / (beside.len() + 1) as f64;
    let stay = 3.0 / 8.0 + (3.0 / 8.0 + turn.cos() / 4.0).powi(2);
    let middle = Vector::mean(beside.iter().copied()).unwrap_or(point);
    middle.toward(point, Decimal::from_f64(stay))
}

impl Operation for Subdivide {
    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let mut draft = Draft::new(input);
        let mut faces = Extent::Selection.faces(&draft)?;
        if self.into == Division::Triangles {
            faces = split_quads(&mut draft, faces);
            // A quad that counts as a line has no triangles, so it stays.
            faces.retain(|id| draft.get(*id).is_some_and(|face| face.shape.kind() == ShapeKind::Triangle));
            Refusal::unless_selected(!faces.is_empty(), "surfaces")?;
        }
        let conditional = Extent::Part.shapes(&draft, |piece| piece.shape.kind() == ShapeKind::Conditional);
        conditional.iter().for_each(|id| _ = draft.remove(*id));
        let divided: BTreeSet<_> = faces.into_iter().collect();
        let moved = moves(&draft, &divided, by_quads);
        // The middles of edges beside surfaces that aren't divided.
        let mut border = HashSet::new();
        let edges: BTreeSet<_> = divided.iter().filter_map(|id| draft.get(*id)).flat_map(Piece::edges).collect();
        for edge in edges {
            let [from, to] = edge.map(|corner| draft.point(corner));
            let half = middle(from, to);
            if draft.faces_between(edge).iter().any(|id| !divided.contains(id)) {
                border.insert(VertexKey::new(half));
            }
            for line in draft.lines_between(edge, ShapeKind::Line) {
                let is_there = |end: Corner| {
                    draft.corner(half).is_some_and(|half| !draft.lines_between([end, half], ShapeKind::Line).is_empty())
                };
                let ends = edge.into_iter().filter(|end| !is_there(*end)).map(|end| draft.point(end));
                let halves: Vec<_> = ends.map(|end| Shape::line(Colour::EDGE, [end, half])).collect();
                draft.swap(line, halves);
            }
        }
        let mut new = BTreeSet::new();
        for id in divided {
            let Some(face) = draft.get(id) else { continue };
            let smaller = pieces(&face.shape, self.into);
            new.extend(draft.swap(id, smaller));
        }
        let made = corners(&draft, &new);
        draft.round_corners(made, PLACES);
        let moved = match self.into {
            Division::Quads => {
                let at_corner = |(corner, to)| Some((draft.corner(rounded_point(draft.point(corner), PLACES))?, to));
                moved.into_iter().filter_map(at_corner).collect()
            }
            Division::Triangles => {
                let mut rounder = moves(&draft, &new, by_triangles);
                rounder.retain(|corner, _| !border.contains(&VertexKey::new(draft.point(*corner))));
                rounder
            }
        };
        settle(&mut draft, &new, moved);
        let is_dented = |id: &ShapeId| {
            let face = draft.get(*id).and_then(|face| <[Point; 4]>::try_from(face.shape.points()).ok());
            face.is_some_and(|corners| Quad::new(&corners).inward_corner().is_some())
        };
        let (dented, mut new): (Vec<_>, Vec<_>) = new.into_iter().partition(is_dented);
        new.extend(split_quads(&mut draft, dented));
        // Of surfaces that are hardly larger than the smallest step between coordinates, nothing is left.
        draft.clean(new.iter().copied());
        let count = new.iter().filter(|id| draft.get(**id).is_some()).count();
        Ok(draft.finish(Select::Added).count(count, "surface", "surfaces").count(
            conditional.len(),
            "conditional line removed",
            "conditional lines removed",
        ))
    }
}
