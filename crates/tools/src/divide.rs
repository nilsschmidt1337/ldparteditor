use std::collections::{BTreeSet, HashSet};

use decimal::Decimal;
use ldraw::{Point, Shape, ShapeKind};
use mesh::{Vector, VertexKey};

use crate::draft::{Corner, Draft, Extent, Piece, ShapeId};
use crate::rectangles::join_triangles;
use crate::settings::{Kind, settings};
use crate::tool::{Input, Operation, Output, Refusal, Select};

/// Not more pieces than this are made at once.
const MOST_PIECES: usize = 200_000;

settings! {
    /// Cuts edges into equal parts, together with everything that shares them.
    pub struct SplitLines {
        parts: u32 = 2, "Parts", Kind::Whole { least: 2, most: 1000 }, "";
    }
}

/// Where an edge is cut.
pub(crate) enum Cut {
    /// At these parts of its length. They begin with 0 and end with 1.
    Parts(Vec<Decimal>),
    /// At this point.
    At(Point),
}

impl Cut {
    fn into_equal(parts: u32) -> Self {
        let part = |at: u32| Decimal::from(at as i32).checked_div(Decimal::from(parts as i32)).unwrap_or(Decimal::ONE);
        Self::Parts((0..=parts).map(part).collect())
    }

    /// The points on the way from one end of an edge to the other, both ends included.
    fn along(&self, a: Point, b: Point) -> Vec<Point> {
        match self {
            Self::Parts(parts) => parts.iter().map(|part| a * (Decimal::ONE - *part) + b * *part).collect(),
            Self::At(point) => vec![a, *point, b],
        }
    }

    /// The pieces of a line or a surface after the edges with `true` were cut.
    fn pieces(&self, shape: &Shape, is_cut: &[bool]) -> Vec<Shape> {
        let points = shape.points();
        if !shape.kind().is_face() {
            let ends = self.along(points[0], points[1]);
            let piece = |ends: &[Point]| Shape::new(shape.kind(), shape.colour, &[ends, &points[2..]].concat());
            return ends.windows(2).filter_map(piece).collect();
        }
        let count = points.len();
        let cuts = is_cut.iter().filter(|is_cut| **is_cut).count();
        // Every pattern begins at the first cut behind a side that is whole.
        let first = (0..count).find(|at| is_cut[*at] && !is_cut[(at + count - 1) % count]).unwrap_or(0);
        let corner = |at: usize| points[(first + at) % count];
        let side = |at: usize| match is_cut[(first + at) % count] {
            true => self.along(corner(at), corner(at + 1)),
            false => vec![corner(at), corner(at + 1)],
        };
        let fan = |tip: Point, line: &[Point]| -> Vec<[Point; 3]> {
            line.windows(2).map(|ends| [ends[0], ends[1], tip]).collect()
        };
        let triangles = match (count, cuts) {
            (3, 1) => fan(corner(2), &side(0)),
            (3, 2) => {
                let (left, right) = (side(1), self.along(corner(1), corner(0)));
                let step = |at: usize| [[right[at + 1], right[at], left[at]], [left[at], left[at + 1], right[at + 1]]];
                // Both lines begin at the same point, so that nothing is before the second triangle.
                (0..left.len() - 1).flat_map(step).skip(1).collect()
            }
            (4, 1) => {
                let line = side(0);
                let pieces = line.len() - 1;
                // Cut in equal parts, both other corners get half of them. At a point one gets all, but not the one
                // that is there itself.
                let near = match self {
                    Self::Parts(_) => pieces / 2,
                    Self::At(point) if VertexKey::new(*point) == VertexKey::new(corner(2)) => 0,
                    Self::At(_) => pieces,
                };
                let between = vec![[line[near], corner(2), corner(3)]];
                [fan(corner(3), &line[..=near]), fan(corner(2), &line[near..]), between].concat()
            }
            (4, 2) if is_cut[(first + 1) % count] => [side(0), side(1)].map(|line| fan(corner(3), &line)).concat(),
            (4, 2) => {
                let (near, far) = (side(0), self.along(corner(3), corner(2)));
                let step = |at: usize| [[far[at], near[at], near[at + 1]], [near[at + 1], far[at + 1], far[at]]];
                (0..near.len() - 1).flat_map(step).collect()
            }
            _ => {
                let centre = Vector::mean(points.iter().copied()).unwrap_or_default();
                let mut around: Vec<_> = (0..count).flat_map(|at| fan(centre, &side(at))).collect();
                if cuts == count {
                    // The round begins at the first cut. It matters for how they are joined afterwards.
                    around.rotate_left(1);
                }
                around
            }
        };
        // A corner that lies on the cut already leaves triangles with two corners at one place.
        let is_whole = |corners: &[Point; 3]| {
            let [a, b, c] = corners.map(VertexKey::new);
            a != b && b != c && c != a
        };
        triangles.into_iter().filter(is_whole).map(|corners| Shape::triangle(shape.colour, corners)).collect()
    }
}

/// Cuts edges in all shapes of the part itself. Tells how many shapes that were.
pub(crate) fn cut_edges(draft: &mut Draft, edges: &HashSet<[Corner; 2]>, cut: &Cut) -> usize {
    let is_cut = |piece: &Piece| -> Vec<bool> { piece.edges().map(|edge| edges.contains(&edge)).collect() };
    let users = edges.iter().flat_map(|edge| draft.between(*edge));
    let users = users.filter(|(_, piece)| piece.is_own() && is_cut(piece).contains(&true));
    // Triangles go first, as the order decides which ones are joined.
    let users: BTreeSet<(ShapeKind, ShapeId)> = users.map(|(id, piece)| (piece.shape.kind(), id)).collect();
    for (_, id) in &users {
        let Some(piece) = draft.get(*id) else { continue };
        let pieces = cut.pieces(&piece.shape, &is_cut(piece));
        draft.swap(*id, pieces);
    }
    users.len()
}

impl Operation for SplitLines {
    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let mut draft = Draft::new(input);
        let selected = Extent::Selection.shapes(&draft, |_| true);
        let of_shapes = selected.iter().filter_map(|id| draft.get(*id)).flat_map(Piece::edges);
        let points: HashSet<_> = draft.selected_points.iter().copied().collect();
        let at_points = points.iter().flat_map(|corner| draft.at(*corner)).flat_map(|(_, piece)| piece.edges());
        let between = at_points.filter(|edge| edge.iter().all(|corner| points.contains(corner)));
        let is_own = |edge: &[Corner; 2]| {
            let mut own = draft.between(*edge).filter(|(_, piece)| piece.is_own());
            own.any(|(_, piece)| piece.edges().any(|other| other == *edge))
        };
        let (edges, inside): (HashSet<_>, HashSet<_>) =
            of_shapes.chain(between).filter(|[a, b]| a != b).partition(is_own);
        let why = "All of these edges belong to files that the part uses, so they can only be split there";
        Refusal::unless(!edges.is_empty() || inside.is_empty(), why)?;
        Refusal::unless_selected(!edges.is_empty(), "lines, surfaces or both ends of an edge")?;
        let sides: usize = edges.iter().map(|edge| draft.between(*edge).count()).sum();
        Refusal::unless(sides * self.parts as usize <= MOST_PIECES, "These would be too many pieces")?;
        let first = draft.next();
        let shapes = cut_edges(&mut draft, &edges, &Cut::into_equal(self.parts));
        join_triangles(&mut draft, first);
        let output = draft.finish(Select::These(<_>::default())).count(edges.len(), "edge split", "edges split");
        Ok(output.count(shapes, "shape divided", "shapes divided"))
    }
}
