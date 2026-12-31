mod selecting;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use decimal::Decimal;
use ldraw::{Document, Line, LineId, Meaning, Placed, Point, ShapeKind};
use mesh::VertexKey;
use serde::{Deserialize, Serialize};

pub use selecting::{Reach, Selecting};

use crate::settings::{Kind, Unit, choice, settings};

/// What is selected in a part.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Selection {
    /// The lines.
    pub lines: BTreeSet<LineId>,
    /// Single shapes that come with a reference which isn't selected as a whole: its line and
    /// [`Placed::inside`](ldraw::Placed::inside). They can be looked at and copied, but not changed.
    pub inside: BTreeSet<(LineId, u32)>,
    /// The points, wherever they are used.
    #[serde(with = "points")]
    pub points: BTreeMap<VertexKey, Point>,
}

/// Sends the points alone, as their keys follow from them.
mod points {
    use super::{BTreeMap, Deserialize, Point, Serialize, VertexKey, keyed};
    use serde::{Deserializer, Serializer};

    pub fn serialize<S: Serializer>(points: &BTreeMap<VertexKey, Point>, to: S) -> Result<S::Ok, S::Error> {
        points.values().collect::<Vec<_>>().serialize(to)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<BTreeMap<VertexKey, Point>, D::Error> {
        Ok(keyed(Vec::<Point>::deserialize(from)?))
    }
}

/// Points by their keys, as a [`Selection`] has them.
pub fn keyed(points: impl IntoIterator<Item = Point>) -> BTreeMap<VertexKey, Point> {
    points.into_iter().map(|point| (VertexKey::new(point), point)).collect()
}

impl Selection {
    /// Whole lines alone.
    pub fn of_lines(lines: impl IntoIterator<Item = LineId>) -> Self {
        Self { lines: lines.into_iter().collect(), ..Self::default() }
    }

    /// Points alone.
    pub fn of_points(points: impl IntoIterator<Item = Point>) -> Self {
        Self { points: keyed(points), ..Self::default() }
    }

    /// Whether nothing is selected.
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty() && self.inside.is_empty() && self.points.is_empty()
    }

    /// Whether single shapes of used files are all that is selected. They belong to those files.
    pub fn is_all_inside(&self) -> bool {
        !self.inside.is_empty() && self.lines.is_empty() && self.points.is_empty()
    }

    /// The one line that is selected, if nothing else is.
    pub fn single(&self) -> Option<LineId> {
        self.lines.first().copied().filter(|_| self.len() == 1)
    }

    /// Whether a single point is all that is selected.
    pub fn is_one_point(&self) -> bool {
        self.points.len() == 1 && self.len() == 1
    }

    /// The lines that are selected or have a selected shape. Some come more than once.
    pub fn touched(&self) -> impl Iterator<Item = LineId> {
        self.lines.iter().chain(self.inside.iter().map(|(line, _)| line)).copied()
    }

    /// Whether a shape is selected, by itself or with all of its file.
    pub fn holds(&self, placed: &Placed) -> bool {
        self.lines.contains(&placed.line) || placed.inside.is_some_and(|at| self.inside.contains(&(placed.line, at)))
    }

    /// Whether all of these points are selected.
    pub fn has_points(&self, points: &[Point]) -> bool {
        points.iter().all(|point| self.points.contains_key(&VertexKey::new(*point)))
    }

    /// How much is selected.
    pub fn len(&self) -> usize {
        self.lines.len() + self.inside.len() + self.points.len()
    }

    /// Adds all of another selection.
    pub fn add(&mut self, other: Self) {
        self.lines.extend(other.lines);
        self.inside.extend(other.inside);
        self.points.extend(other.points);
        self.tidy();
    }

    /// Takes away all of another selection.
    pub fn remove(&mut self, other: &Self) {
        self.lines.retain(|line| !other.lines.contains(line));
        self.inside.retain(|shape| !other.inside.contains(shape) && !other.lines.contains(&shape.0));
        self.points.retain(|key, _| !other.points.contains_key(key));
    }

    /// What is in both.
    pub fn common(&self, other: &Self) -> Self {
        let points = self.points.iter().filter(|(key, _)| other.points.contains_key(key));
        Self {
            lines: self.lines.intersection(&other.lines).copied().collect(),
            inside: self.inside.intersection(&other.inside).copied().collect(),
            points: points.map(|(key, point)| (*key, *point)).collect(),
        }
    }

    /// Leaves out lines that a part doesn't have any more, and single shapes of files that it doesn't use there any
    /// more.
    pub fn keep_to(&mut self, document: &Document, before: &Document) {
        let is_same_file = |now: &Arc<Line>, then: &Arc<Line>| match (now.meaning(), then.meaning()) {
            _ if Arc::ptr_eq(now, then) => true,
            (Meaning::Reference(now), Meaning::Reference(then)) => now.name.eq_ignore_ascii_case(&then.name),
            _ => false,
        };
        self.lines.retain(|line| document.position(*line).is_some());
        self.inside.retain(|(line, _)| {
            document.line(*line).zip(before.line(*line)).is_some_and(|(now, then)| is_same_file(now, then))
        });
    }

    /// Leaves out single shapes of files that are selected as a whole.
    fn tidy(&mut self) {
        self.inside.retain(|(line, _)| !self.lines.contains(line));
    }
}

/// Which kinds of things can be selected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kinds {
    /// Points.
    pub points: bool,
    /// Edges and distances.
    pub lines: bool,
    /// Surfaces with three corners, and angles.
    pub triangles: bool,
    /// Surfaces with four corners.
    pub quads: bool,
    /// Conditional lines.
    pub conditionals: bool,
}

impl Kinds {
    /// Everything.
    pub const ALL: Self = Self { points: true, lines: true, triangles: true, quads: true, conditionals: true };
    /// Nothing.
    pub const NONE: Self = Self { points: false, lines: false, triangles: false, quads: false, conditionals: false };

    /// Whether shapes like this can be selected.
    pub const fn has(self, kind: ShapeKind) -> bool {
        match kind {
            ShapeKind::Vertex => self.points,
            ShapeKind::Line | ShapeKind::Distance => self.lines,
            ShapeKind::Triangle | ShapeKind::Protractor => self.triangles,
            ShapeKind::Quad => self.quads,
            ShapeKind::Conditional => self.conditionals,
        }
    }
}

impl Default for Kinds {
    fn default() -> Self {
        Self::ALL
    }
}

settings! {
    /// How a selection grows to what is around it or like it.
    #[derive(Copy, Serialize, Deserialize)]
    #[serde(default)]
    pub struct Growth {
        same_colour: bool = false, "Same colour", Kind::Switch, "Only colours that are selected already.";
        same_kind: bool = false, "Same kind", Kind::Switch, "Only kinds of shapes that are selected already.";
        same_direction: bool = false, "Same direction", Kind::Switch, "Only surfaces that face the same way.";
        /// How many degrees that is at most. Below zero, it makes no difference which side is the front.
        angle: Decimal = Decimal::ZERO, "Up to",
            Kind::Number { least: Decimal::new(-90, 0), most: Decimal::new(180, 0), unit: Unit::Angle },
            "Below zero, it makes no difference which side is the front.";
        joins: bool = false, "Join close points", Kind::Switch, "Shapes also touch where their points are only close.";
        distance: Decimal = Decimal::new(1, 4), "Closer than",
            Kind::Number { least: Decimal::ZERO, most: Decimal::new(1000, 0), unit: Unit::Length }, "";
        by_edges: bool = false, "Share an edge", Kind::Switch, "One shared point is not enough.";
        hidden: bool = false, "Only what is hidden", Kind::Switch, "Instead of only what is shown.";
        without_subparts: bool = false, "Without subparts", Kind::Switch, "";
        whole_subparts: bool = false, "Whole subparts", Kind::Switch, "All of a subpart as soon as one shape of it fits.";
        /// Edges (type 2) are a border.
        stops_at_edges: bool = false, "Stop at edges", Kind::Switch, "Spreads over surfaces, but not across a line.";
    }
}

choice! {
    /// What a tool looks at.
    pub enum Scope {
        /// All of the part, with the content of its files.
        Everything = "everything", "Whole part";
        OwnLines = "own", "Without subfiles";
        Selection = "selection", "Selection";
    }
}
