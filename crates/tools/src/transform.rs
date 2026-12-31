use std::collections::BTreeMap;

use decimal::{Decimal, Tidy};
use ldraw::{Change, Edit, Point};
use mesh::{Matrix, Placement, Scalar, Vector};

use crate::Selection;
use crate::files::Flatness;
use crate::settings::{Axes, Kind, Meant, Start, Unit, choice, settings};
use crate::tool::{Count, Input, Operation, Output, Refusal, Select};

type Frame = Placement<Decimal>;

const TURN: Kind =
    Kind::Number { least: Decimal::new(-1_000_000, 0), most: Decimal::new(1_000_000, 0), unit: Unit::Angle };
/// More lines than this don't become copies at once.
const MOST_LINES: usize = 200_000;

choice! {
    /// One of the three axes.
    pub enum Axis {
        /// To the right.
        X = "x", "X";
        /// Down.
        Y = "y", "Y";
        /// Away.
        Z = "z", "Z";
    }
}

choice! {
    /// Two of the three axes.
    pub enum AxisPair {
        /// X and Y.
        XY = "xy", "X and Y";
        /// X and Z.
        XZ = "xz", "X and Z";
        /// Y and Z.
        YZ = "yz", "Y and Z";
    }
}

/// Makes a tool that puts what is selected somewhere else: its own settings, those that all of these tools have, and what
/// it does, seen from the frame. The names are those of the settings for the frame and for copies. With `times`, it can be done several times at once.
macro_rules! placing {
    (
        $(#[$doc:meta])*
        $tool:ident = $frame:literal, $copy:literal $(, $times:ident)?;
        { $($own:tt)* }
        |$this:ident| $by:expr
    ) => {
        settings! {
            $(#[$doc])*
            pub struct $tool {
                $($own)*
                /// Where the origin is, and whose axes count.
                frame: Frame = Frame::IDENTITY, $frame, Kind::Frame,
                    "The origin and the axes that count: those of the part or of the handle.";
                $(
                    /// How often.
                    $times: u32 = 1, "Times", Kind::Whole { least: 1, most: 1000 }, "";
                )?
                /// Whether the original stays.
                copy: bool = false, $copy, Kind::Switch, "What is selected stays, a copy changes.";
                /// Whether shapes with common points follow.
                neighbours: bool = false, "Move neighbours too", Kind::Switch,
                    "Shapes that share a point follow with it.", when "copy" = ["false"], start Start::Neighbours;
            }
        }

        impl Operation for $tool {
            fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
                let $this = self;
                let times = 1 $(* self.$times)?;
                let placing = Placing { frame: self.frame, times, copy: self.copy, neighbours: self.neighbours };
                placing.run(input, $by)
            }
        }
    };
}

placing! {
    /// Moves what is selected by an exact distance.
    Move = "Along", "Make copies", times;
    {
        /// How far along each axis.
        by: Point = Point::ZERO, "Distance", Kind::Point(Meant::Distance), "";
    }
    |tool| Placement::at(tool.by)
}

placing! {
    /// Turns what is selected by an exact angle.
    Rotate = "Centre", "Make copies", times;
    {
        /// How far.
        angle: Decimal = Decimal::ZERO, "Angle", TURN, "";
        /// Around what.
        axis: Axis = Axis::X, "Around", Axis::KIND, "";
    }
    |tool| {
        let (sin, cos) = turn(tool.angle);
        Placement { matrix: Matrix::turning(Vector::AXES[tool.axis as usize], sin, cos), offset: Point::ZERO }
    }
}

placing! {
    /// Makes what is selected larger or smaller, or mirrors it.
    Scale = "Centre", "Make a copy";
    {
        /// How much along each axis.
        by: Point = Vector([Decimal::ONE; 3]), "Factor", Kind::Point(Meant::Factor), "A negative factor mirrors.";
    }
    |tool| Placement { matrix: Matrix::scale(tool.by), offset: Point::ZERO }
}

placing! {
    /// Gives everything that is selected the same coordinates.
    SetCoordinates = "Along", "Make a copy";
    {
        /// The coordinates.
        to: Point = Point::ZERO, "To", Kind::Point(Meant::PlaceIn { frame: "frame", axes: "axes" }), "", start Start::LastPoint;
        /// Which of them change.
        axes: Axes = Axes([false; 3]), "Change", Kind::Axes, "Coordinates on other axes stay.";
        onto: Option<[Point; 2]> = None, "Onto a line", Kind::Segment,
            "Takes the coordinates from the line instead, where the ones that stay are the same.";
    }
    |tool| match tool.onto {
        Some(line) => tool.onto_line(line)?,
        None => Placement {
            matrix: Matrix::scale(tool.axes.choose(Point::ZERO, Vector([Decimal::ONE; 3]))),
            offset: tool.axes.choose(tool.to, Point::ZERO),
        },
    }
}

placing! {
    /// Exchanges two coordinates of everything that is selected.
    SwapAxes = "Centre", "Make a copy";
    {
        /// Which ones.
        axes: AxisPair = AxisPair::XY, "Swap", AxisPair::KIND, "";
    }
    |tool| {
        let [x, y, z] = Vector::AXES;
        let rows = match tool.axes {
            AxisPair::XY => [y, x, z],
            AxisPair::XZ => [z, y, x],
            AxisPair::YZ => [x, z, y],
        };
        Placement { matrix: Matrix(rows), offset: Point::ZERO }
    }
}

/// How something is put somewhere else.
struct Placing {
    frame: Frame,
    times: u32,
    copy: bool,
    neighbours: bool,
}

impl Placing {
    /// Does it, seen from the frame.
    fn run(self, input: &Input<'_>, by: Frame) -> Result<Output, Refusal> {
        // Cleaning up would undo the very smallest steps.
        let is_tiny = |value: &Decimal| !value.is_zero() && value.abs() < Decimal::new(1, 3);
        let tidy = if by.offset.0.iter().any(is_tiny) { Tidy::Fine } else { Tidy::Usual };
        let mut grip = input.grip(self.neighbours && !self.copy, tidy)?;
        if self.copy {
            grip = grip.wholly();
            Refusal::unless(!grip.is_empty(), "Points go with their shapes. Select the shapes")?;
        }
        let is_possible = !self.copy || grip.len() * self.times as usize <= MOST_LINES;
        Refusal::unless(is_possible, "These would be too many copies")?;
        // Files must not become flat, so they keep their size along an axis on which everything else gets one value.
        let mut files = by.matrix;
        for (axis, row) in files.0.iter_mut().enumerate().filter(|(_, row)| **row == Point::ZERO) {
            row[axis] = Decimal::ONE;
        }
        // A frame that flattens isn't a valid setting, so there always is a way back.
        let back = self.frame.inverse().unwrap_or_default();
        let by = self.frame * by * back;
        let files = self.frame.matrix * files * back.matrix;
        let steps = std::iter::successors(Some((by, files)), |(now, turned)| Some((by * *now, files * *turned)));
        let steps = steps.take(self.times as usize);
        let mut flatness = Flatness::new(input.library);
        let flat = grip.files().filter_map(|name| Some((name.to_owned(), flatness.axis(name)?)));
        let flat: BTreeMap<String, _> = flat.collect();
        let mut put = |by: &Frame, files: Matrix<Decimal>| {
            grip.turned(by, files.determinant().is_negative(), |whole| {
                let (old, mut columns) = (whole.placement.matrix.columns(), files * whole.placement.matrix);
                // Files without thickness are never stretched in that direction.
                let Some(axis) = whole.file().and_then(|name| flat.get(name)) else { return columns };
                let mut now = columns.columns();
                if let Some(factor) = old[*axis].length().over(now[*axis].length())
                    && factor != Decimal::ONE
                {
                    now[*axis] = now[*axis] * factor;
                    columns = Matrix::from_columns(now);
                }
                columns
            })
        };
        if self.copy {
            let texts: Vec<_> = steps.flat_map(|(by, files)| copied(input, put(&by, files).0)).collect();
            let counts = vec![Count::new(texts.len(), "new line", "new lines")];
            let edit = Edit { changes: vec![Change::Insert(input.place, texts)] };
            return Ok(Output { edit, select: Select::Added, counts, ..Output::default() });
        }
        let (by, files) = steps.last().unwrap_or_default();
        let (edit, points) = put(&by, files);
        let edit = if by == Frame::IDENTITY { Edit::default() } else { edit };
        let changed = Output::changing(input, edit, "changed line", "changed lines");
        Ok(Output { select: Select::These(Selection { points, ..input.selection.clone() }), ..changed })
    }
}

/// The lines that an Edit makes out of others, as new ones. They take along what only says something about them.
fn copied(input: &Input<'_>, edit: Edit) -> Vec<String> {
    let mut lines = Vec::new();
    for change in edit.changes {
        let (line, text) = match change {
            Change::Replace(line, text) => (line, text),
            Change::Reshape(line) => (line.id(), line.text().to_owned()),
            _ => continue,
        };
        lines.extend(input.document.statements_for(line).map(|line| line.text().to_owned()));
        lines.push(text);
    }
    lines
}

/// Sine and cosine of an angle in degrees; quarter turns are exact.
pub fn turn(degrees: Decimal) -> (Decimal, Decimal) {
    let (one, zero) = (Decimal::ONE, Decimal::ZERO);
    let rest = degrees.checked_rem(Decimal::new(360, 0)).unwrap_or_default();
    let rest = if rest.is_negative() { rest + Decimal::new(360, 0) } else { rest };
    for (at, exact) in [(zero, one), (one, zero), (zero, -one), (-one, zero)].into_iter().enumerate() {
        if rest == Decimal::new(90 * at as i128, 0) {
            return exact;
        }
    }
    let radians = degrees.checked_div(Decimal::new(180, 0)).unwrap_or_default() * Decimal::PI;
    (radians.sin(), radians.cos())
}

impl SetCoordinates {
    /// Leads points to a line along the axes that change. The first of the others on which the line has a slope says
    /// where on it they go.
    fn onto_line(&self, line: [Point; 2]) -> Result<Frame, Refusal> {
        let into = self.frame.inverse();
        let [start, end] = line.map(|end| into.map_or(end, |into| into * end));
        let along = end - start;
        let known = (0..3).find(|axis| !self.axes.0[*axis] && !along[*axis].is_zero());
        let Some(known) = known.filter(|_| self.axes.0.contains(&true)) else {
            return Err(Refusal::Impossible("The line needs a slope on an axis that stays".into()));
        };
        let slope = Vector([0, 1, 2].map(|axis| along[axis].checked_div(along[known]).unwrap_or_default()));
        let rows = [0, 1, 2]
            .map(|axis| if self.axes.0[axis] { Vector::AXES[known] * slope[axis] } else { Vector::AXES[axis] });
        let offset = self.axes.choose(start - slope * start[known], Point::ZERO);
        Ok(Placement { matrix: Matrix(rows), offset })
    }
}
