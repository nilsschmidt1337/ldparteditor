use decimal::{Decimal, Tidy};
use ldraw::{Colour, Edit, Point, Reference, Shape};
use mesh::{Matrix, Placement, Vector};

use crate::grip::Whole;
use crate::settings::{Kind, Start, settings};
use crate::tool::{Input, Operation, Output, Refusal};

type Segment = Option<[Point; 2]>;

const AXIS_HELP: &str = "The ends of the line that shows this axis. Two axes are enough.";

settings! {
    /// Puts what is selected onto axes that are shown by two or three lines, however slanted they are.
    pub struct Slant {
        x: Segment = None, "X axis (red line)", Kind::Segment, AXIS_HELP, start Start::Line(4);
        y: Segment = None, "Y axis (green line)", Kind::Segment, AXIS_HELP, start Start::Line(2);
        z: Segment = None, "Z axis (blue line)", Kind::Segment, AXIS_HELP, start Start::Line(1);
        centre: bool = true, "Origin in the middle", Kind::Switch,
            "Puts the origin between the first two axes and not where they meet, as rectangles need it.";
        reset: bool = true, "Straighten subparts first", Kind::Switch, "Subparts forget how they were turned before.";
        neighbours: bool = false, "Move neighbours too", Kind::Switch, "Shapes that share a point follow with it.",
            start Start::Neighbours;
    }
}

/// Two lines from the place where they come closest, the first one's end there.
fn from_corner([a, b]: [Point; 2], [c, d]: [Point; 2]) -> (Point, Point, Point) {
    let ways = [(a, b, c, d), (a, b, d, c), (b, a, c, d), (b, a, d, c)];
    let distance = |(near, _, other, _): &(Point, Point, Point, Point)| (*near - *other).dot(*near - *other);
    let nearest = ways[1..].iter().fold(ways[0], |best, way| if distance(way) < distance(&best) { *way } else { best });
    (nearest.0, nearest.1 - nearest.0, nearest.3 - nearest.2)
}

impl Slant {
    /// Where the axes put the origin and the units of x, y and z; nothing with fewer than two axes.
    fn frame(&self) -> Option<Placement<Decimal>> {
        let half = if self.centre { Decimal::new(5, 1) } else { Decimal::ONE };
        let given = [self.x, self.y, self.z];
        let missing = given.iter().position(Option::is_none);
        let mut columns = [Point::ZERO; 3];
        let corner;
        if let Some(missing) = missing {
            // Without a third line its axis is at right angles to the others and has length 1.
            let (first, second) = if missing == 0 { (1, 2) } else { (0, 3 - missing) };
            let ends;
            (ends, columns[first], columns[second]) = from_corner(given[first]?, given[second]?);
            let upright = columns[first].unit()?.cross(columns[second].unit()?).unit()?;
            columns[missing] = if missing == 1 { -upright } else { upright };
            (columns[first], columns[second]) = (columns[first] * half, columns[second] * half);
            corner = if self.centre { ends + columns[first] + columns[second] } else { ends };
        } else {
            let [x, y, z] = [given[0]?, given[1]?, given[2]?];
            let ends;
            (ends, columns[0], columns[1]) = from_corner(x, y);
            let [near, far] = if (ends - z[0]).length() <= (ends - z[1]).length() { z } else { [z[1], z[0]] };
            columns[2] = far - near;
            (columns[0], columns[2]) = (columns[0] * half, columns[2] * half);
            corner = if self.centre { ends + columns[0] + columns[2] } else { ends };
        }
        Some(Placement { matrix: Matrix::from_columns(columns), offset: corner })
    }
}

impl Operation for Slant {
    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let frame = self.frame().filter(|frame| !frame.matrix.determinant().is_zero());
        let what = "a red, a green or a blue line for two or three axes";
        let frame = frame.ok_or(Refusal::NeedsSelection(what.into()))?;
        // The lines that show the axes stay, or the tool couldn't be used again.
        let axes: Vec<[Point; 2]> = [self.x, self.y, self.z].into_iter().flatten().collect();
        let shows_axis = |shape: &Shape| axes.iter().any(|ends| shape.points() == ends);
        let shown = input.selected_shapes().filter(|(_, shape)| shows_axis(shape)).map(|(line, _)| line).collect();
        let turned = |whole: &Whole| if self.reset { Matrix::IDENTITY } else { whole.placement.matrix };
        let start = |whole: &Whole| if self.reset { Vector::ZERO } else { whole.placement.offset };
        // The line for a file is worth something even if nothing is to be changed.
        let edit = input.grip(self.neighbours, Tidy::Usual).map_or_else(
            |_| Edit::default(),
            |grip| {
                grip.without(&shown).changed(
                    frame.matrix.determinant().is_negative(),
                    |point| frame * point,
                    |whole| Placement { matrix: frame.matrix * turned(whole), offset: frame * start(whole) },
                )
            },
        );
        let line = Reference { colour: Colour::MAIN, placement: frame, name: String::new() };
        let changed = Output::changing(input, edit, "changed line", "changed lines");
        Ok(Output { text: Some(line.to_string()), ..changed })
    }
}
