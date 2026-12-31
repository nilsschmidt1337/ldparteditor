use std::collections::{BTreeMap, BTreeSet, HashSet};

use ldraw::{Change, Colour, Drawn, LineId, Placed, Point, Shape, ShapeKind};
use mesh::crossing::{distance_along, inner_point, meeting_lines, piercing, triangles};
use mesh::{Join, Near, Vector, VertexKey, divide};

use crate::settings::{Kind, settings};
use crate::sound::finished;
use crate::tool::{Hidden, Input, Operation, Output, Refusal, Select};

/// Shorter cuts don't count.
const SAME: f64 = 1e-4;
/// Where pieces of edges look for bodies around them: in a direction that is hardly ever along a surface.
const ASIDE: Vector = Vector([1.34, -0.77, 2.0]);

settings! {
    /// Cuts selected surfaces and lines where other surfaces that are shown go through them.
    pub struct CutCrossing {
        subfiles: bool = true, "Subfiles cut too", Kind::Switch, "";
        colours: bool = false, "Colour by position", Kind::Switch,
            "Surfaces: 11 inside of a body, 14 outside, 7 not known. Lines: 1, 28 and 0.";
        alone: bool = false, "Hide the rest", Kind::Switch, "Hides all other surfaces and subfiles.";
    }
}

/// Whether shapes of this kind have pieces.
pub(crate) const fn can_cut(kind: ShapeKind) -> bool {
    kind.is_face() || matches!(kind, ShapeKind::Line | ShapeKind::Conditional)
}

/// Surfaces that cut others.
pub(crate) struct Knives {
    faces: Vec<Vec<Point>>,
    tree: Near<usize>,
}

impl Knives {
    pub(crate) fn new(faces: Vec<Vec<Point>>) -> Self {
        let tree = Near::of(&faces);
        Self { faces, tree }
    }

    fn near(&self, points: &[Point]) -> impl Iterator<Item = &[Point]> {
        self.tree.beside(points, SAME).into_iter().map(|at| &self.faces[at][..])
    }

    /// The pieces of a line or a surface. Nothing if no surface meets it.
    pub(crate) fn cut(&self, shape: &Shape) -> Option<Vec<Shape>> {
        let mut pieces = if shape.kind().is_face() { self.cut_face(shape)? } else { self.cut_line(shape)? };
        let mut seen = HashSet::new();
        pieces.retain(|piece| seen.insert(keys(piece).collect::<BTreeSet<_>>()));
        (!pieces.is_empty()).then_some(pieces)
    }

    fn cut_line(&self, line: &Shape) -> Option<Vec<Shape>> {
        let [start, end] = line.ends().try_into().ok()?;
        let hit = |face: &[Point]| triangles(face).find_map(|corners| piercing([start, end], corners));
        let mut stops: Vec<Point> = self.near(&[start, end]).filter_map(hit).collect();
        stops.retain(|stop| ![start, end].map(VertexKey::new).contains(&VertexKey::new(*stop)));
        if stops.is_empty() {
            return None;
        }
        stops.sort_by_cached_key(|stop| (*stop - start).dot(end - start));
        stops.insert(0, start);
        stops.push(end);
        let pieces = stops.windows(2).filter_map(|ends| {
            let mut piece = line.clone();
            piece.points_mut()[..2].copy_from_slice(ends);
            finished(piece)
        });
        Some(pieces.collect())
    }

    fn cut_face(&self, face: &Shape) -> Option<Vec<Shape>> {
        let corners = face.points();
        let cuts = self.near(corners).flat_map(|knife| meeting_lines(corners, knife, SAME));
        let cuts: Vec<[Point; 2]> = cuts.collect();
        if cuts.is_empty() {
            return None;
        }
        let area = divide(Vector::normal(triangles(corners).next()?).real(), corners, cuts, Join::InOrder)?;
        Some(area.triangles().filter_map(|corners| finished(Shape::triangle(face.colour, corners))).collect())
    }
}

fn keys(shape: &Shape) -> impl Iterator<Item = VertexKey> {
    shape.points().iter().map(|point| VertexKey::new(*point))
}

/// Whether a point is inside of a body: a line through it leaves the body once more than it enters on either side.
/// Nothing if the two sides disagree, because the surfaces around it have gaps.
fn is_inside(point: Vector, direction: Vector, faces: &[Vec<Vector>]) -> Option<bool> {
    let direction = direction.unit()?;
    let hits = faces.iter().filter_map(|face| triangles(face).find_map(|half| distance_along(point, direction, half)));
    let (ahead, behind): (Vec<f64>, Vec<f64>) =
        hits.filter(|distance| distance.abs() > SAME).partition(|distance| *distance > 0.0);
    (ahead.len() % 2 == behind.len() % 2).then_some(ahead.len() % 2 == 1)
}

/// The colour that says where a piece is.
fn colour(piece: &Shape, faces: &[Vec<Vector>]) -> Colour {
    let points: Vec<Vector> = piece.points().iter().map(|point| point.real()).collect();
    let (corners, direction, [inside, outside, unknown]) = match points[..] {
        [a, b, c] => ([a, b, c], Vector::normal([a, b, c]), [11, 14, 7]),
        _ => ([points[0], points[1], points[1]], ASIDE, [1, 28, 0]),
    };
    let place = is_inside(inner_point(corners), direction, faces);
    Colour::Code(place.map_or(unknown, |is_inside| if is_inside { inside } else { outside }))
}

impl Operation for CutCrossing {
    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let selected: Vec<_> = input.selected_shapes().filter(|(_, shape)| can_cut(shape.kind())).collect();
        Refusal::unless_selected(!selected.is_empty(), "surfaces or lines")?;
        let mut faces = input.flattened().shapes;
        faces.retain(|placed| placed.shape.kind().is_face());
        let selected_faces = selected.iter().filter(|(_, shape)| shape.kind().is_face());
        let corners: HashSet<VertexKey> = selected_faces.flat_map(|(_, shape)| keys(shape)).collect();
        // Surfaces that share a point with the selection are its surroundings and don't cut it.
        let is_knife = |placed: &&Placed| {
            !input.hidden.lines.contains(&placed.line)
                && (self.subfiles || placed.inside.is_none())
                && !keys(&placed.shape).any(|key| corners.contains(&key))
        };
        let knives = Knives::new(faces.iter().filter(is_knife).map(|placed| placed.shape.points().to_vec()).collect());

        let mut cuts: BTreeMap<LineId, Vec<Shape>> = BTreeMap::new();
        for (at, (line, shape)) in selected.iter().enumerate() {
            (input.progress)(at as f32 / selected.len() as f32);
            if let Some(cut) = knives.cut(shape) {
                cuts.insert(*line, cut);
            }
        }
        if self.colours {
            let faces = faces.iter().map(|placed| placed.shape.points().iter().map(|point| point.real()).collect());
            let faces: Vec<Vec<Vector>> = faces.collect();
            cuts.values_mut().flatten().for_each(|piece| piece.colour = colour(piece, &faces));
        }
        let count = |kind| cuts.values().flatten().filter(|piece| piece.kind() == kind).count();
        let hide = self.alone.then(|| {
            let is_rest = |drawn| match drawn {
                Drawn::Shape(shape) => shape.kind().is_face(),
                Drawn::Reference(_) | Drawn::Solid { .. } => true,
            };
            let rest = input.document.lines().filter(|line| Drawn::of(line.meaning()).is_some_and(is_rest));
            let rest = rest.map(|line| line.id()).filter(|line| !cuts.contains_key(line));
            Hidden { lines: rest.chain(input.hidden.lines.iter().copied()).collect(), ..Hidden::default() }
        });
        let texts = |pieces: &[Shape]| pieces.iter().map(ToString::to_string).collect();
        let swap = |(line, pieces): (&LineId, &Vec<Shape>)| Change::Swap(*line, texts(pieces));
        Ok(Output { hide, ..Output::new(cuts.iter().map(swap).collect(), Select::These(<_>::default())) }
            .count(count(ShapeKind::Triangle), "triangle", "triangles")
            .count(count(ShapeKind::Line), "line", "lines")
            .count(count(ShapeKind::Conditional), "conditional line", "conditional lines"))
    }
}
