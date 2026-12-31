use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use decimal::{Decimal, Tidy};
use ldraw::{
    Change, Document, Drawn, Edit, FileKey, Library, Line, LineId, Meaning, Point, Reference, Shape, flatten_lines,
    is_flat, with_all_axes,
};
use mesh::{Matrix, Placement, VertexKey};

use crate::{Selection, keyed};

/// What moves when something is moved, turned or stretched. Made once, it answers for every new place at once, as
/// dragging needs it.
#[derive(Clone, Debug)]
pub struct Grip {
    /// Every different point that moves. Thousands of shapes share them, so each one is calculated only once.
    points: Vec<Point>,
    /// Which of the points in [`Grip::points`] are selected themselves.
    selected: Vec<usize>,
    shapes: Vec<Held>,
    wholes: Vec<Whole>,
}

/// A line that puts something as a whole somewhere, so that only its placement can change.
#[derive(Clone, Debug)]
pub struct Whole {
    line: Arc<Line>,
    /// Where it is.
    pub placement: Placement<Decimal>,
}

impl Whole {
    pub(crate) fn new(line: &Arc<Line>) -> Option<Self> {
        let placement = *Drawn::of(line.meaning())?.placement()?;
        Some(Self { line: line.clone(), placement })
    }

    /// The name of the file, unless it is a solid body.
    pub fn file(&self) -> Option<&str> {
        match Drawn::of(self.line.meaning()) {
            Some(Drawn::Reference(reference)) => Some(&reference.name),
            _ => None,
        }
    }

    /// The change that puts it somewhere else. What would become flat there keeps its size and direction.
    pub(crate) fn at(&self, Placement { matrix, offset }: Placement<Decimal>) -> Option<Change> {
        let placement = Placement { matrix: if is_flat(&matrix) { self.placement.matrix } else { matrix }, offset };
        let text = match Drawn::of(self.line.meaning())? {
            Drawn::Reference(reference) => self.line.with_drawn(Reference { placement, ..reference.clone() }),
            Drawn::Solid { solid, .. } => {
                let mut solid = solid.clone();
                *solid.placement_mut()? = placement;
                self.line.with_drawn(solid)
            }
            Drawn::Shape(_) => return None,
        };
        Some(Change::Replace(self.line.id(), text))
    }
}

/// A line with a shape that moves, at least with one of its points.
#[derive(Clone, Debug)]
struct Held {
    /// As it was put the last time. Moving writes all its corners that move anew, and into the same memory if nobody
    /// uses the last place anymore.
    line: Arc<Line>,
    /// Which of the points in [`Grip::points`] each corner is, if it moves.
    corners: [Option<usize>; 4],
}

/// Which corners of a shape are at one of these places.
fn corners_in(shape: &Shape, places: &HashSet<VertexKey>) -> [bool; 4] {
    let mut are_in = [false; 4];
    for (point, is_in) in shape.points().iter().zip(&mut are_in) {
        *is_in = places.contains(&VertexKey::new(*point));
    }
    are_in
}

impl Grip {
    /// Takes hold of what is selected: its lines, and the lines whose points are all selected. A selected point that none
    /// of these has is only a place, so everything goes with it that is there. `tidy` tells how thoroughly traces of
    /// rounding are removed from coordinates before they move.
    pub fn new(document: &Document, selection: &Selection, tidy: Tidy) -> Self {
        let shapes = document.lines().filter_map(|line| Some((line.id(), line.meaning().shape()?)));
        let whole = shapes.filter(|(id, shape)| selection.lines.contains(id) || selection.has_points(shape.points()));
        let taken: HashSet<_> =
            whole.flat_map(|(_, shape)| shape.points()).map(|point| VertexKey::new(*point)).collect();
        let single = selection.points.keys().filter(|point| !taken.contains(point)).copied().collect();
        Self::holding(document, selection, tidy, |shape| {
            if selection.has_points(shape.points()) { [true; 4] } else { corners_in(shape, &single) }
        })
    }

    /// Takes hold of what is selected and of every point in it, wherever else that is used. The points of selected
    /// files count too, which is why it needs to know where the part is and what it can use.
    pub fn with_neighbours(
        document: &Document,
        file: Option<&FileKey>,
        library: &Library,
        selection: &Selection,
        tidy: Tidy,
    ) -> Self {
        let mut held: HashSet<VertexKey> = selection.points.keys().copied().collect();
        let has_files = selection.lines.iter().filter_map(|id| document.line(*id));
        if has_files.into_iter().any(|line| matches!(line.meaning(), Meaning::Reference(_))) {
            let flattened = flatten_lines(document, file, library, &|id| selection.lines.contains(&id));
            let inner = flattened.shapes.iter().filter(|placed| placed.inside.is_some());
            held.extend(inner.flat_map(|placed| placed.shape.points()).map(|point| VertexKey::new(*point)));
        }
        for line in selection.lines.iter().filter_map(|id| document.line(*id)) {
            if let Some(shape) = line.meaning().shape() {
                held.extend(shape.ends().iter().map(|point| VertexKey::new(*point)));
            }
        }
        Self::holding(document, selection, tidy, |shape| corners_in(shape, &held))
    }

    /// Takes hold of the selected lines, and of the points that `along` picks in all others.
    fn holding(document: &Document, selection: &Selection, tidy: Tidy, along: impl Fn(&Shape) -> [bool; 4]) -> Self {
        let mut grip = Self { points: Vec::new(), selected: Vec::new(), shapes: Vec::new(), wholes: Vec::new() };
        let mut places: HashMap<Point, usize> = HashMap::new();
        let mut place = |point: &Point| {
            *places.entry(*point).or_insert_with(|| {
                grip.points.push(point.map(|value| value.tidy(tidy)));
                grip.points.len() - 1
            })
        };
        for line in document.lines() {
            let is_selected = selection.lines.contains(&line.id());
            if let Some(shape) = line.meaning().shape() {
                let moves = if is_selected { [true; 4] } else { along(shape) };
                let mut corners = [None; 4];
                for ((point, corner), _) in shape.points().iter().zip(&mut corners).zip(moves).filter(|(_, m)| *m) {
                    *corner = Some(place(point));
                }
                if corners != [None; 4] {
                    grip.shapes.push(Held { line: line.clone(), corners });
                }
            } else if is_selected {
                grip.wholes.extend(Whole::new(line));
            }
        }
        grip.selected = selection.points.values().map(place).collect();
        grip
    }

    /// The same without these lines, which stay wherever their points go.
    #[must_use]
    pub(crate) fn without(mut self, lines: &BTreeSet<LineId>) -> Self {
        self.shapes.retain(|held| !lines.contains(&held.line.id()));
        self.wholes.retain(|whole| !lines.contains(&whole.line.id()));
        self
    }

    /// The same without shapes that only some of their points move: what is copied is there as a whole.
    #[must_use]
    pub(crate) fn wholly(mut self) -> Self {
        self.shapes.retain(|held| {
            let corners = held.line.meaning().shape().map_or(0, |shape| shape.points().len());
            held.corners[..corners].iter().all(Option::is_some)
        });
        self
    }

    /// All shapes that move, at least with one of their points: their lines, and for each point the number that it has
    /// in this grip if it moves.
    pub fn shapes(&self) -> impl Iterator<Item = (LineId, &Shape, &[Option<usize>])> {
        self.shapes.iter().filter_map(|held| {
            let shape: &Shape = held.line.meaning().shape()?;
            Some((held.line.id(), shape, &held.corners[..shape.points().len()]))
        })
    }

    /// The lines of all files that move.
    pub fn references(&self) -> impl Iterator<Item = LineId> {
        self.wholes.iter().filter(|whole| whole.file().is_some()).map(|whole| whole.line.id())
    }

    /// How many lines move, at least with one of their points.
    pub fn len(&self) -> usize {
        self.shapes.len() + self.wholes.len()
    }

    /// Whether nothing would move.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The names of the files that move.
    pub(crate) fn files(&self) -> impl Iterator<Item = &str> {
        self.wholes.iter().filter_map(Whole::file)
    }

    /// The Edit that puts everything somewhere else, starting from where it was when the grip was made. Surfaces that
    /// are mirrored as a whole keep their front.
    pub fn moved(&mut self, by: &Placement<Decimal>) -> Edit {
        self.moved_with_points(by).0
    }

    /// Like [`Grip::moved`], together with where the selected points are then.
    pub fn moved_with_points(&mut self, by: &Placement<Decimal>) -> (Edit, BTreeMap<VertexKey, Point>) {
        self.turned(by, by.matrix.determinant().is_negative(), |old| by.matrix * old.placement.matrix)
    }

    /// The same while it still moves. It is quicker, but numbers can have traces of the calculation, which add up if
    /// something is turned again and again.
    pub fn moving(&mut self, by: &Placement<Decimal>) -> (Edit, BTreeMap<VertexKey, Point>) {
        self.put(by, by.matrix.determinant().is_negative(), |old| by.matrix * old.placement.matrix, |value| value)
    }

    /// The same as [`Grip::moved_with_points`], but files and solid bodies are turned and stretched in another way, as
    /// they must not become flat, and it is said whether it `mirrors`, which something flat can't tell.
    pub(crate) fn turned(
        &mut self,
        by: &Placement<Decimal>,
        mirrors: bool,
        wholes: impl Fn(&Whole) -> Matrix<Decimal>,
    ) -> (Edit, BTreeMap<VertexKey, Point>) {
        self.put(by, mirrors, wholes, Decimal::settled)
    }

    fn put(
        &mut self,
        by: &Placement<Decimal>,
        mirrors: bool,
        wholes: impl Fn(&Whole) -> Matrix<Decimal>,
        finish: fn(Decimal) -> Decimal,
    ) -> (Edit, BTreeMap<VertexKey, Point>) {
        let mut points = moved(by, &self.points);
        points.iter_mut().for_each(|point| *point = point.map(finish));
        let edit = self.placed(&points, mirrors, |old| {
            let offset = (*by * old.placement.offset).map(finish);
            with_all_axes(Placement { matrix: wholes(old).map(finish), offset })
        });
        (edit, keyed(self.selected.iter().map(|at| points[*at])))
    }

    /// The Edit that changes every point that is held with one function, and the place of every file and solid body with
    /// another.
    pub fn changed(
        &mut self,
        mirrors: bool,
        point: impl Fn(Point) -> Point,
        placement: impl Fn(&Whole) -> Placement<Decimal>,
    ) -> Edit {
        let points: Vec<_> = self.points.iter().map(|old| point(*old)).collect();
        self.placed(&points, mirrors, placement)
    }

    /// The Edit that gives every point its new place. Every shape stays, also one that is only a line or a point there:
    /// moving on brings it back.
    fn placed(&mut self, points: &[Point], mirrors: bool, placement: impl Fn(&Whole) -> Placement<Decimal>) -> Edit {
        let mut changes = Vec::with_capacity(self.len());
        let shapes = self.shapes.iter_mut().filter_map(|held| {
            let new = Arc::make_mut(&mut held.line).shape_mut()?;
            for (point, corner) in new.points_mut().iter_mut().zip(held.corners) {
                *point = corner.map_or(*point, |at| points[at]);
            }
            let is_whole = held.corners[..new.points().len()].iter().all(Option::is_some);
            if mirrors && is_whole {
                new.flip();
            }
            Some(Change::Reshape(held.line.clone()))
        });
        changes.extend(shapes.chain(self.wholes.iter().filter_map(|whole| whole.at(placement(whole)))));
        Edit { changes }
    }
}

/// `by * point` for many points. Terms that change nothing are left out, which in most movements are nearly all of them.
fn moved(by: &Placement<Decimal>, points: &[Point]) -> Vec<Point> {
    // Far finer than any file, but products still fit into the numbers a processor is quick with.
    const PLACES: i32 = 26;
    let shorter = |value: Decimal| if value.scale() > PLACES { value.round_places(PLACES) } else { value };
    let factors =
        by.matrix.map(shorter).0.map(|row| row.0.map(|factor| (!factor.is_zero(), factor == Decimal::ONE, factor)));
    let moved = |point: &Point| {
        let mut result = by.offset;
        for (row, sum) in factors.iter().zip(&mut result.0) {
            for ((_, is_one, factor), value) in row.iter().zip(point.0).filter(|((counts, ..), _)| *counts) {
                *sum = *sum + if *is_one { value } else { *factor * value };
            }
        }
        result
    };
    points.iter().map(moved).collect()
}
