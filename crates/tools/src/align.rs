use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use decimal::{Decimal, Tidy};
use ldraw::{Change, Line, LineId, Point};
use mesh::{Matrix, Placement, VertexKey, groups};

use crate::grip::Whole;
use crate::settings::{Axes, Kind, Start, Unit, choice, settings};
use crate::tool::{Input, Operation, Output, Refusal};

const VIEW_HELP: &str = "Left, right, top and bottom are meant as seen from here.";
const TOGETHER_HELP: &str = "Selected shapes that share a point move as one, and others that share a point follow.";

choice! {
    /// The side of things that is lined up.
    pub enum Side {
        Left = "left", "Left edges";
        Centre = "centre", "Centres, left to right";
        Right = "right", "Right edges";
        Top = "top", "Top edges";
        Middle = "middle", "Middles, top to bottom";
        Bottom = "bottom", "Bottom edges";
    }
}

choice! {
    /// What gets the same distance.
    pub enum Spacing {
        Left = "left", "Left edges";
        Centre = "centre", "Centres, left to right";
        Right = "right", "Right edges";
        Across = "across", "Gaps, left to right";
        Top = "top", "Top edges";
        Middle = "middle", "Middles, top to bottom";
        Bottom = "bottom", "Bottom edges";
        Down = "down", "Gaps, top to bottom";
    }
}

settings! {
    /// Moves things so that one side of them is on one line.
    pub struct Align {
        side: Side = Side::Left, "Line up", Side::KIND, "";
        view: Matrix<Decimal> = Matrix::IDENTITY, "Seen from", Kind::View, VIEW_HELP, start Start::View;
        neighbours: bool = false, "Keep connected shapes together", Kind::Switch, TOGETHER_HELP,
            start Start::Neighbours;
    }
}

settings! {
    /// Moves things so that they are the same distance apart. The outer two stay.
    pub struct SpaceEvenly {
        spacing: Spacing = Spacing::Across, "Same distance between", Spacing::KIND, "";
        view: Matrix<Decimal> = Matrix::IDENTITY, "Seen from", Kind::View, VIEW_HELP, start Start::View;
        neighbours: bool = false, "Keep connected shapes together", Kind::Switch, TOGETHER_HELP,
            start Start::Neighbours;
    }
}

settings! {
    /// Moves points to the nearest lines of a grid.
    pub struct SnapToGrid {
        size: Decimal = Decimal::ONE, "Grid",
            Kind::Number { least: Decimal::new(1, 6), most: Decimal::new(1_000_000, 0), unit: Unit::Length }, "",
            start Start::Grid;
        axes: Axes = Axes::ALL, "Change", Kind::Axes, "";
        neighbours: bool = false, "Move neighbours too", Kind::Switch, "Shapes that share a point follow with it.",
            start Start::Neighbours;
    }
}

/// One thing that moves as a whole: where it begins, where its middle is and where it ends in the direction that counts,
/// and how far it moves there.
#[derive(Clone, Copy)]
struct Thing {
    places: [Decimal; 3],
    by: Decimal,
}

/// The selected lines, divided into things.
struct Things {
    /// The number of the thing that each selected line belongs to.
    lines: BTreeMap<LineId, usize>,
    /// The number of the thing that has a point, if connected shapes stay together.
    points: BTreeMap<VertexKey, usize>,
    all: Vec<Thing>,
}

impl Things {
    fn new(input: &Input<'_>, direction: Point, together: bool) -> Self {
        let mut files: HashMap<LineId, Vec<Point>> = HashMap::new();
        for placed in input.flattened().shapes.iter().filter(|placed| placed.inside.is_some()) {
            files.entry(placed.line).or_default().extend(placed.shape.ends());
        }
        let lines = input.document.lines().filter(|line| input.selection.lines.contains(&line.id()));
        let points = |line: &Arc<Line>| match line.meaning().shape() {
            Some(shape) => Some((line.id(), shape.ends().to_vec())),
            None => files.remove_entry(&line.id()),
        };
        let lines: Vec<_> = lines.filter_map(points).collect();
        let ends = |at: &usize| &lines[*at].1;
        let mut users: BTreeMap<VertexKey, BTreeSet<usize>> = BTreeMap::new();
        for at in (0..lines.len()).filter(|_| together) {
            ends(&at).iter().for_each(|point| _ = users.entry(VertexKey::new(*point)).or_default().insert(at));
        }
        let beside = |at: usize| {
            let users = ends(&at).iter().filter_map(|point| users.get(&VertexKey::new(*point)));
            users.flatten().copied().collect::<Vec<_>>()
        };
        let mut things = Self { lines: BTreeMap::new(), points: BTreeMap::new(), all: Vec::new() };
        for (number, group) in groups(lines.len(), beside).into_iter().enumerate() {
            let places = || group.iter().flat_map(ends).map(|point| direction.dot(*point));
            let (from, to) = (places().min().unwrap_or_default(), places().max().unwrap_or_default());
            things.all.push(Thing { places: [from, (from + to) * Decimal::new(5, 1), to], by: Decimal::ZERO });
            things.lines.extend(group.iter().map(|at| (lines[*at].0, number)));
            let points = group.iter().flat_map(ends).filter(|_| together);
            things.points.extend(points.map(|point| (VertexKey::new(*point), number)));
        }
        things
    }

    /// Moves every thing as far as it says.
    fn moved(&self, input: &Input<'_>, direction: Point) -> Output {
        let by = |thing: &usize| Some(direction * self.all[*thing].by).filter(|by| *by != Point::ZERO);
        let changes = input.document.lines().filter_map(|line| {
            let own = self.lines.get(&line.id());
            if let Some(whole) = Whole::new(line) {
                return whole.at(Placement { offset: whole.placement.offset + by(own?)?, ..whole.placement });
            }
            let mut line = line.clone();
            for point in Arc::make_mut(&mut line).shape_mut()?.points_mut() {
                let thing = own.or_else(|| self.points.get(&VertexKey::new(*point)));
                *point = *point + thing.and_then(by).unwrap_or_default();
            }
            Some(Change::Reshape(line))
        });
        let count = self.all.iter().filter(|thing| !thing.by.is_zero()).count();
        Output::changed(input, changes.collect()).count(count, "moved thing", "moved things")
    }
}

fn whole(number: usize) -> Decimal {
    Decimal::new(number as i128, 0)
}

impl Operation for Align {
    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        // The sides are in the order of the directions of a view and of the places of a thing.
        let (axis, place) = (self.side as usize / 3, self.side as usize % 3);
        let direction = self.view.columns()[axis];
        let mut things = Things::new(input, direction, self.neighbours);
        let places = things.all.iter().map(|thing| thing.places[place]);
        let goal = match place {
            0 => places.min(),
            2 => places.max(),
            _ => places.fold(Decimal::ZERO, |sum, place| sum + place).checked_div(whole(things.all.len())),
        };
        let goal = goal.filter(|_| things.all.len() > 1);
        let goal = goal.ok_or(Refusal::NeedsSelection("two or more things".into()))?;
        things.all.iter_mut().for_each(|thing| thing.by = goal - thing.places[place]);
        Ok(things.moved(input, direction))
    }
}

impl Operation for SpaceEvenly {
    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        // As above, but behind the places of a thing there are the gaps.
        let (axis, place) = (self.spacing as usize / 4, self.spacing as usize % 4);
        let direction = self.view.columns()[axis];
        let mut things = Things::new(input, direction, self.neighbours);
        // The room that a thing takes: none if only one of its places counts.
        let room = |thing: &Thing| thing.places.get(place).map_or([thing.places[0], thing.places[2]], |at| [*at; 2]);
        let mut order: Vec<usize> = (0..things.all.len()).collect();
        order.sort_by_key(|at| room(&things.all[*at])[0]);
        let ([first, inner @ .., last], true) = (&order[..], order.len() > 2) else {
            return Err(Refusal::NeedsSelection("three or more things".into()));
        };
        let ([start, mut end], [_, last]) = (room(&things.all[*first]), room(&things.all[*last]));
        let filled = things.all.iter().map(room).fold(Decimal::ZERO, |sum, [from, to]| sum + (to - from));
        let gap = (last - start - filled).checked_div(whole(order.len() - 1)).unwrap_or_default();
        for at in inner {
            let [from, to] = room(&things.all[*at]);
            let by = end + gap - from;
            (things.all[*at].by, end) = (by, to + by);
        }
        Ok(things.moved(input, direction))
    }
}

impl Operation for SnapToGrid {
    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let mut grip = input.grip(self.neighbours, Tidy::Usual)?;
        let snapped = |point: Point| self.axes.choose(point.map(|value| self.nearest(value)), point);
        let edit = grip
            .changed(false, snapped, |whole| Placement { offset: snapped(whole.placement.offset), ..whole.placement });
        Ok(Output::moving(input, edit, snapped, "snapped line", "snapped lines"))
    }
}

impl SnapToGrid {
    /// The nearest multiple of the grid; from the middle it goes towards 0.
    fn nearest(&self, value: Decimal) -> Decimal {
        let steps = value.abs().checked_div(self.size).unwrap_or_default();
        let rest = steps.checked_rem(Decimal::ONE).unwrap_or_default();
        let up = if rest > Decimal::new(5, 1) { Decimal::ONE } else { Decimal::ZERO };
        let snapped = (steps - rest + up) * self.size;
        if value.is_negative() { -snapped } else { snapped }
    }
}
