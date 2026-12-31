use std::collections::{HashMap, HashSet};

use decimal::Decimal;
use ldraw::{Colour, Placed, Point, Shape, ShapeKind};
use mesh::{Vector, VertexKey, pair};

use crate::Scope;
use crate::settings::{Kind, Unit, choice, settings};
use crate::tool::{Input, Operation, Output, Refusal, Select};
use crate::welding::Welding;

/// The colour of an edge that goes with a conditional line.
const DOUBTFUL: Colour = Colour::Code(2);
/// The colour of an edge with only one surface.
const OPEN: Colour = Colour::Code(4);

const ANGLE: Kind = Kind::Number { least: Decimal::ZERO, most: Decimal::new(180, 0), unit: Unit::Angle };

choice! {
    /// How the angle between two surfaces is measured.
    pub enum AngleRange {
        /// Front and back make no difference.
        Folded = "90", "0 to 90°";
        /// Between their fronts, which must be right.
        Full = "180", "0 to 180°";
    }
}

choice! {
    /// What happens to edges with only one surface.
    pub enum Open {
        /// They get a red line.
        Include = "include", "Mark too";
        Exclude = "exclude", "Leave out";
        Only = "only", "Mark only them";
    }
}

settings! {
    /// Adds edges and conditional lines where surfaces meet, chosen by the angle between them.
    pub struct AddEdges {
        flat: Decimal = Decimal::new(1, 1), "Flat up to", ANGLE, "Surfaces that meet at a smaller angle get no line.";
        round: Decimal = Decimal::new(60, 0), "Round up to", ANGLE, "Up to this angle they get a conditional line.";
        sharp: Decimal = Decimal::new(60, 0), "Sharp from", ANGLE,
            "From this angle on they get an edge. In between they get both, the edge in green.";
        range: AngleRange = AngleRange::Folded, "Measure", AngleRange::KIND,
            "0 to 180° tells ridges from folds, but fronts must be right.";
        open: Open = Open::Exclude, "Open edges", Open::KIND, "Edges that belong to one surface only.";
        bent: bool = false, "Lines across bent quads", Kind::Switch, "";
        precision: Decimal = Decimal::new(1, 3), "Same point within",
            Kind::Number { least: Decimal::ZERO, most: Decimal::ONE, unit: Unit::Length }, "";
        scope: Scope = Scope::Everything, "Work on", Scope::KIND, "";
    }
}

/// Two points that are joined, by their numbers.
type Pair = [usize; 2];

/// A surface, seen from one of its edges.
#[derive(Clone, Copy)]
struct Beside<'a> {
    face: &'a Placed,
    /// The place of the edge's first corner in the surface.
    at: usize,
}

impl Beside<'_> {
    fn corner(&self, step: usize) -> Point {
        let corners = self.face.shape.points();
        corners[(self.at + step) % corners.len()]
    }

    /// Where its fronts point to at the edge. A bent surface has two that count.
    fn normals(&self) -> Vec<Point> {
        let last = self.face.shape.points().len() - 1;
        let corners = [[0, 1, 2], [last, 0, 1]];
        let count = if last == 3 { 2 } else { 1 };
        corners[..count].iter().map(|corners| front(self.face, corners.map(|step| self.corner(step)))).collect()
    }
}

/// The direction of the front of a surface with these corners. Without a known front, corners go clockwise.
fn front(face: &Placed, corners: [Point; 3]) -> Point {
    let normal = Vector::normal(corners);
    if face.clockwise == Some(false) { normal } else { -normal }
}

impl AddEdges {
    /// Adds what the angles between two surfaces at an edge ask for.
    fn join(
        &self,
        ends: [Point; 2],
        controls: [Point; 2],
        normals: impl Iterator<Item = [Point; 2]>,
        to: &mut Vec<Shape>,
    ) {
        let [flat, round, sharp] = [self.flat, self.round, self.sharp].map(Decimal::to_f64);
        let mut line = None;
        let mut is_round = false;
        for [a, b] in normals {
            let mut angle = a.angle(b);
            if self.range == AngleRange::Folded {
                angle = angle.min(180.0 - angle);
            }
            is_round |= angle > flat && (angle <= round || angle <= sharp);
            if angle > flat && angle > round {
                line.get_or_insert(if angle <= sharp { DOUBTFUL } else { Colour::EDGE });
            }
        }
        let keys: HashSet<_> = ends.iter().chain(&controls).map(|point| VertexKey::new(*point)).collect();
        if is_round && keys.len() == 4 {
            to.push(Shape::conditional(Colour::EDGE, ends, controls));
        }
        to.extend(line.map(|colour| Shape::line(colour, ends)));
    }
}

impl Operation for AddEdges {
    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let shapes = input.flattened().shapes;
        let is_face = |shape: &&Placed| shape.shape.kind().is_face();
        let mut chosen = shapes.iter().filter(is_face).filter(|face| input.is_in(self.scope, face)).peekable();
        Refusal::unless_selected(self.scope != Scope::Selection || chosen.peek().is_some(), "surfaces")?;
        let welding = Welding::new(&shapes, self.precision.to_f64());
        let mut present: HashSet<Pair> = HashSet::new();
        // All surfaces at an edge, and quads that have it as a diagonal.
        let mut beside: HashMap<Pair, Vec<Beside<'_>>> = HashMap::new();
        let mut across: HashSet<Pair> = HashSet::new();
        for shape in &shapes {
            let corners = welding.corners(shape);
            if matches!(shape.shape.kind(), ShapeKind::Line | ShapeKind::Conditional) {
                present.insert(pair(corners[0], corners[1]));
            }
            if !shape.shape.kind().is_face() {
                continue;
            }
            for at in 0..corners.len() {
                let edge = pair(corners[at], corners[(at + 1) % corners.len()]);
                beside.entry(edge).or_default().push(Beside { face: shape, at });
            }
            if let [a, b, c, d] = corners[..] {
                across.extend([pair(a, c), pair(b, d)]);
            }
        }

        let mut lines = Vec::new();
        for face in chosen {
            let corners = welding.corners(face);
            if let ([a, b, c, d], true) = (&corners[..], self.bent) {
                let points = face.shape.points();
                for (edge, [i, j, k, l]) in [(pair(*a, *c), [0, 1, 2, 3]), (pair(*b, *d), [1, 2, 3, 0])] {
                    if present.insert(edge) {
                        let normals = [[i, j, k], [i, j, l]].map(|corners| front(face, corners.map(|at| points[at])));
                        self.join([points[i], points[k]], [points[j], points[l]], [normals].into_iter(), &mut lines);
                    }
                }
            }
            for at in 0..corners.len() {
                let edge = pair(corners[at], corners[(at + 1) % corners.len()]);
                if edge[0] == edge[1] || !present.insert(edge) {
                    continue;
                }
                let ends = edge.map(|number| welding.point(number));
                let counts = |beside: &&Beside<'_>| self.scope != Scope::OwnLines || beside.face.inside.is_none();
                if beside[&edge].iter().filter(counts).count() == 1 {
                    if self.open != Open::Exclude {
                        let own = [face.shape.points()[at], face.shape.points()[(at + 1) % corners.len()]];
                        lines.push(Shape::line(OPEN, own));
                    }
                } else if self.open != Open::Only {
                    match &beside[&edge][..] {
                        [a, b] if !across.contains(&edge) => {
                            let of_b = b.normals();
                            let normals = a.normals().into_iter().flat_map(|a| of_b.iter().map(move |b| [a, *b]));
                            self.join(ends, [a.corner(2), b.corner(2)], normals, &mut lines);
                        }
                        _ => lines.push(Shape::line(Colour::EDGE, ends)),
                    }
                }
            }
        }

        let count = |is_wanted: fn(&Shape) -> bool| lines.iter().filter(|line| is_wanted(line)).count();
        let conditional = count(|line| line.kind() == ShapeKind::Conditional);
        let open = count(|line| line.colour == OPEN);
        let output = Output { select: Select::Same, ..Output::adding(input.place, &lines) }
            .count(lines.len() - conditional - open, "edge", "edges")
            .count(conditional, "conditional line", "conditional lines")
            .count(open, "open edge", "open edges");
        Ok(output)
    }
}
