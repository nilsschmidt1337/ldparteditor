//! The numbers of a single line, changed one at a time.

use std::sync::Arc;

use decimal::{Decimal, Tidy};
use ldraw::{Change, Edit, LineId, Meaning, Point, Reference, Shape};
use mesh::{Placement, VertexKey};
use tools::{Grip, Refusal, Select, Selection, keyed, measure, mending};

use crate::{Editor, Problem, Step, Viewing};

/// References with a smaller determinant are flat. Other programs can't draw them.
const FLAT: Decimal = Decimal::new(1, 6);

impl Editor {
    /// Puts one point of a line somewhere else. Lines that share it follow if neighbours do. Shapes that become flat
    /// stay, as the next number may make them whole again.
    pub fn set_point(
        &mut self,
        viewing: &Viewing,
        line: LineId,
        at: usize,
        point: Point,
        step: Step,
    ) -> Result<(), Problem> {
        let takes_neighbours = viewing.handling.takes_neighbours;
        let part = self.shown()?;
        let old = self.shape(line)?.points().get(at).copied().ok_or(Problem::NothingMoves)?;
        let (from, mut selection) = (VertexKey::new(old), part.selection().clone());
        let changes = part.document().lines().filter_map(|other| {
            let mut moved = other.clone();
            for (corner, place) in other.meaning().shape()?.points().iter().enumerate() {
                let is_held = other.id() == line && corner == at;
                if is_held || takes_neighbours && VertexKey::new(*place) == from {
                    Arc::make_mut(&mut moved).shape_mut()?.points_mut()[corner] = point;
                }
            }
            (!Arc::ptr_eq(other, &moved)).then_some(Change::Reshape(moved))
        });
        let edit = changes.collect();
        if takes_neighbours && selection.points.remove(&from).is_some() {
            selection.points.extend(keyed([point]));
        }
        self.edit(&edit, Select::These(selection), step)
    }

    /// The point that some line of the part or of a file it uses has here, as it is written there.
    pub fn point_at(&self, at: Point) -> Option<Point> {
        let shapes = self.shapes(self.part()?);
        let mut points = shapes.iter().flat_map(|placed| placed.shape.points()).copied();
        points.find(|point| VertexKey::new(*point) == VertexKey::new(at))
    }

    /// Puts the one point that is selected somewhere else, in every line that uses it.
    pub fn move_point(&mut self, to: Point) -> Result<(), Problem> {
        let edit = self.with_point_at(to)?;
        self.edit(&edit, Select::These(Selection::of_points([to])), Step::New)
    }

    /// Makes the one point that is selected and the one at another place the same. Shapes that lose a corner by that
    /// become what is left of them.
    pub fn join_point(&mut self, to: Point) -> Result<(), Problem> {
        let edit = self.with_point_at(to)?;
        let (edit, _) = mending(self.shown()?.document(), edit);
        self.edit(&edit, Select::These(Selection::of_points([to])), Step::New)
    }

    fn with_point_at(&self, to: Point) -> Result<Edit, Problem> {
        let part = self.shown()?;
        if !part.selection().is_one_point() {
            return Err(Problem::NothingSelected);
        }
        let mut grip =
            Grip::with_neighbours(part.document(), part.file(), self.library(), part.selection(), Tidy::Fine);
        if grip.is_empty() {
            return Err(Problem::NothingMoves);
        }
        Ok(grip.changed(false, |_| to, |whole| whole.placement))
    }

    /// Puts a used file somewhere else, turned and stretched as this says. It must not become flat.
    pub fn set_placement(&mut self, line: LineId, placement: &Placement<Decimal>, step: Step) -> Result<(), Problem> {
        let part = self.shown()?;
        let Some(Meaning::Reference(reference)) = part.document().line(line).map(|line| line.meaning()) else {
            return Err(Problem::NothingMoves);
        };
        if placement.matrix.determinant().abs() < FLAT {
            return Err(Refusal::Impossible("The subpart would be flat".into()).into());
        }
        let moved = Reference { placement: *placement, ..reference.as_ref().clone() };
        self.rewrite(line, &moved.to_string(), step)
    }

    /// Gives a distance, an angle or an edge another length: its last point moves along its direction.
    pub fn set_length(&mut self, viewing: &Viewing, line: LineId, length: Decimal, step: Step) -> Result<(), Problem> {
        let shape = measure::with_length(self.shape(line)?, length);
        self.set_last(viewing, line, shape, "This can't be the length", step)
    }

    /// Changes an angle in degrees: its last point turns around the first one. It keeps its distance, or, if `locked`,
    /// the angle at the second point.
    pub fn set_angle(
        &mut self,
        viewing: &Viewing,
        line: LineId,
        degrees: Decimal,
        locked: bool,
        step: Step,
    ) -> Result<(), Problem> {
        let shape = measure::with_angle(self.shape(line)?, degrees, locked);
        self.set_last(viewing, line, shape, "This can't be the angle", step)
    }

    fn set_last(
        &mut self,
        viewing: &Viewing,
        line: LineId,
        shape: Option<Shape>,
        why: &'static str,
        step: Step,
    ) -> Result<(), Problem> {
        let shape = shape.ok_or(Refusal::Impossible(why.into()))?;
        let at = shape.points().len() - 1;
        self.set_point(viewing, line, at, shape.points()[at], step)
    }

    fn shape(&self, line: LineId) -> Result<&Shape, Problem> {
        let line = self.shown()?.document().line(line);
        line.and_then(|line| line.meaning().shape()).map(|shape| &**shape).ok_or(Problem::NothingMoves)
    }
}
