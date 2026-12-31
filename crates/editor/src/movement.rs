//! Moving what is selected, and the pivot around which that happens.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use decimal::{Decimal, Tidy};
use ldraw::{Drawn, LineId, Placed, Point, flatten, flatten_lines};
use mesh::{Placement, Vector};
use tools::{Carried, Grip, Kinds, Refusal, Select, Selection, pivot};

use crate::history::Step;
use crate::part::{Drag, Part};
use crate::{Editor, Handle, Problem, Viewing};

impl Editor {
    /// Takes hold of what is selected, to move it.
    pub fn grab(&mut self, viewing: &Viewing) -> Result<(), Problem> {
        self.writable()?;
        let part = self.shown()?;
        let (document, selection, tidy) = (part.document(), part.selection(), viewing.snap.tidy());
        if selection.is_empty() {
            return Err(Problem::NothingSelected);
        }
        let grip = if viewing.handling.takes_neighbours {
            Grip::with_neighbours(document, part.file(), self.library(), selection, tidy)
        } else {
            Grip::new(document, selection, tidy)
        };
        if grip.is_empty() {
            // Points of the part itself can always be moved.
            return Err(if selection.lines.is_empty() { Refusal::InSubpart.into() } else { Problem::NothingMoves });
        }
        let pivot = self.pivot();
        let part = self.part_mut()?;
        part.let_go();
        let start = part.history.now().clone();
        let followers =
            grip.shapes().map(|(line, ..)| line).filter(|line| !start.selection.lines.contains(line)).collect();
        // Single shapes of used files stay where they are.
        let middle = part.known_middle().filter(|_| start.selection.inside.is_empty());
        let carried = Arc::new(Carried::new(&grip));
        part.drag = Some(Drag {
            grip,
            start,
            pivot,
            middle,
            followers,
            carried,
            version: part.version,
            by: Placement::IDENTITY,
            has_moved: false,
            instant: None,
        });
        Ok(())
    }

    /// Lets what is held follow the pointer by this handle, without a pressed button.
    pub(crate) fn follow_pointer(&mut self, handle: Handle) {
        if let Some(drag) = self.part_mut().ok().and_then(|part| part.drag.as_mut()) {
            drag.instant = Some(handle);
        }
    }

    /// The handle by which something follows the pointer without a pressed button.
    pub fn instant(&self) -> Option<Handle> {
        self.part()?.drag.as_ref()?.instant
    }

    /// Whether something is held.
    pub fn is_dragging(&self) -> bool {
        self.part().is_some_and(|part| part.drag.is_some())
    }

    /// Puts what is held somewhere else, seen from where it was when it was grabbed. The pivot goes along.
    pub fn drag(&mut self, by: &Placement<Decimal>) -> Result<(), Problem> {
        let part = self.part_mut()?;
        let drag = part.drag.as_mut().ok_or(Problem::NothingMoves)?;
        let start = &drag.start;
        // The place before goes first, so that the grip can use its memory for the next one.
        part.history.adjust(start.document.clone(), BTreeMap::new());
        let (document, points) = if *by == Placement::IDENTITY {
            // Not even traces of rounding are gone then.
            (start.document.clone(), start.selection.points.clone())
        } else {
            // The grip was made from this document, so it always fits.
            let (edit, points) = drag.grip.moving(by);
            let Ok(applied) = start.document.apply(&edit) else { return Ok(()) };
            (applied.document, points)
        };
        drag.by = *by;
        drag.has_moved |= *by != Placement::IDENTITY;
        part.history.adjust(document, points);
        part.version += 1;
        part.middle.set(drag.middle.map(|middle| (part.version, (*by * middle).map(|value| value.tidy(Tidy::Usual)))));
        Ok(())
    }

    /// Lets go of what is held.
    pub fn release(&mut self) {
        if let Ok(part) = self.part_mut() {
            part.let_go();
        }
    }

    /// Puts what is held back to where it was, and lets go of it. Says whether something was held.
    pub fn put_back(&mut self) -> bool {
        let was_held = self.drag(&Placement::IDENTITY).is_ok();
        self.release();
        was_held
    }

    /// Moves what is selected in one step.
    pub fn transform(&mut self, by: &Placement<Decimal>, viewing: &Viewing) -> Result<(), Problem> {
        self.grab(viewing)?;
        let result = self.drag(by);
        self.release();
        result
    }

    /// Adds copies of what is selected that are moved, all in one step. Neighbours don't move from then on.
    pub fn transform_copy(&mut self, by: &Placement<Decimal>, viewing: &mut Viewing) -> Result<(), Problem> {
        let copies = self.selected_lines()?.moved(by, viewing.snap.tidy()).ok_or(Problem::NothingMoves)?;
        viewing.handling.takes_neighbours = false;
        self.insert(&copies, Kinds::ALL)?;
        let part = self.part_mut()?;
        part.pivot = part.pivot.map(|pivot| pivot::carried(&pivot, by));
        Ok(())
    }

    /// Where the handles are and which way they point: where they were put, or else in the middle of what is selected
    /// with the axes of the part.
    pub fn pivot_of(&self, part: &Part) -> Placement<Decimal> {
        // Only the part that is worked on has handles.
        if self.part().is_some_and(|active| active.id() == part.id()) { self.pivot() } else { Placement::IDENTITY }
    }

    /// The same for the part that is worked on.
    pub fn pivot(&self) -> Placement<Decimal> {
        let Some(part) = self.part() else { return Placement::IDENTITY };
        let held = part.drag.as_ref().map(Drag::pivot);
        held.or(part.pivot).unwrap_or_else(|| Placement::at(self.middle()))
    }

    /// Puts the handles somewhere. Without a pivot they follow what is selected.
    pub fn set_pivot(&mut self, pivot: Option<Placement<Decimal>>) -> Result<(), Problem> {
        self.part_mut()?.pivot = pivot;
        Ok(())
    }

    /// The middle of all different points that are selected, those of used files too. The origin if there are none.
    pub fn middle(&self) -> Point {
        let Some(part) = self.part() else { return Point::ZERO };
        part.known_middle().unwrap_or_else(|| {
            let shapes = self.selected_shapes(part);
            let drawn: BTreeSet<_> = shapes.iter().map(|placed| placed.line).collect();
            let points = shapes.iter().flat_map(|placed| placed.shape.points().iter().copied());
            // A file that isn't there or is empty is only at its place.
            let references = self.selected_references().into_iter().filter(|(line, _)| !drawn.contains(line));
            let points = points.chain(references.map(|(_, placement)| placement.offset));
            let middle = pivot::middle(points.chain(part.selection().points.values().copied())).unwrap_or(Point::ZERO);
            part.middle.set(Some((part.version, middle)));
            middle
        })
    }

    /// Puts the pivot on something near it.
    pub fn move_pivot(&mut self, spot: pivot::Spot) -> Result<(), Problem> {
        let part = self.shown()?;
        let shapes = self.shown_shapes(part);
        let around = pivot::Surroundings { shapes: &shapes, selection: part.selection() };
        let found = spot.find(&self.pivot(), &around);
        self.set_pivot(Some(found.ok_or(Problem::NothingNear)?))
    }

    /// Puts the pivot on a point of a surface: z like the surface and x along its shortest side.
    pub fn set_pivot_on(&mut self, line: LineId, inside: Option<u32>, at: Vector) -> Result<(), Problem> {
        let part = self.shown()?;
        let shapes = self.flattened(part, &[line].into());
        let surface = shapes.iter().find(|placed| placed.inside == inside);
        let pivot = surface.and_then(|surface| pivot::on_surface(surface, at.to()));
        self.set_pivot(Some(pivot.ok_or(Problem::NothingNear)?))
    }

    /// Puts the pivot where the first used file is that is selected.
    pub fn set_pivot_on_subpart(&mut self) -> Result<(), Problem> {
        let references = self.selected_references();
        let (_, placement) = references.first().ok_or(Problem::NothingSelected)?;
        self.set_pivot(Some(pivot::on_reference(placement).ok_or(Problem::NothingNear)?))
    }

    /// The surface that is seen first along a line, and where that is.
    pub(crate) fn first_surface(&self, through: Vector, along: Vector) -> Option<(LineId, Option<u32>, Vector)> {
        let part = self.part()?;
        pivot::first_surface(&self.shown_shapes(part), through, along)
            .map(|(placed, at)| (placed.line, placed.inside, at))
    }

    /// Everything that a part draws.
    pub(crate) fn shapes(&self, part: &Part) -> Vec<Placed> {
        flatten(part.document(), part.file(), self.library()).shapes
    }

    /// The same without what is hidden.
    pub(crate) fn shown_shapes(&self, part: &Part) -> Vec<Placed> {
        let mut shapes = self.shapes(part);
        shapes.retain(|placed| !part.hidden().holds(placed));
        shapes
    }

    /// The used files and solid bodies that are selected, in the order of the part.
    pub(crate) fn selected_references(&self) -> Vec<(LineId, Placement<Decimal>)> {
        let Some(part) = self.part() else { return Vec::new() };
        let selected = part.selection().lines.iter().filter_map(|id| part.document().line(*id));
        let references = selected.filter_map(|line| Some((line.id(), *Drawn::of(line.meaning())?.placement()?)));
        let mut references: Vec<_> = references.collect();
        references.sort_by_key(|(id, _)| part.document().position(*id));
        references
    }

    /// Puts a selected file on the pivot, with its axes on those of the pivot. The other selected files keep their
    /// places relative to it.
    pub fn put_on_pivot(&mut self, line: LineId, keeps_scale: bool) -> Result<(), Problem> {
        let references = self.selected_references();
        let placement = references.iter().find(|(id, _)| *id == line).map(|(_, placement)| *placement);
        let by = pivot::onto(&self.pivot(), &placement.ok_or(Problem::NothingSelected)?, keeps_scale);
        let by = by.ok_or(Problem::NothingMoves)?;
        let part = self.shown()?;
        let selection = Selection::of_lines(references.iter().map(|(id, _)| *id));
        let mut grip = Grip::new(part.document(), &selection, Tidy::Usual);
        if by == Placement::IDENTITY { Ok(()) } else { self.edit(&grip.moved(&by), Select::Same, Step::New) }
    }

    /// The shapes that some lines of a part draw.
    pub(crate) fn flattened(&self, part: &Part, wanted: &BTreeSet<LineId>) -> Vec<Placed> {
        if wanted.is_empty() {
            return Vec::new();
        }
        flatten_lines(part.document(), part.file(), self.library(), &|id| wanted.contains(&id)).shapes
    }

    /// The selected shapes, also those in used files.
    fn selected_shapes(&self, part: &Part) -> Vec<Placed> {
        let selection = part.selection();
        let mut shapes = self.flattened(part, &selection.touched().collect());
        shapes.retain(|placed| selection.holds(placed));
        shapes
    }
}
