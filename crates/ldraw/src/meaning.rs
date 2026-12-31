use std::fmt::{self, Write as _};
use std::sync::Arc;

use decimal::{Decimal, Tidy};
use mesh::{Matrix, Placement, Scalar, Vector};
use serde::{Deserialize, Serialize};

use crate::{Colour, solid::Solid, texture::TextureLine};

/// An exact point of a part.
pub type Point = Vector<Decimal>;

/// Nothing is farther from the middle than this, and nothing is stretched more. Larger numbers can't be drawn, and what
/// is calculated with them is wrong.
pub const REACH: f64 = 1e6;

/// Whether all numbers of a placement are within [`REACH`].
pub fn is_in_reach<S: Scalar>(placement: &Placement<S>) -> bool {
    let Placement { matrix: Matrix([x, y, z]), offset } = placement;
    [x, y, z, offset].into_iter().all(is_near)
}

fn is_near<S: Scalar>(point: &Vector<S>) -> bool {
    point.0.iter().all(|number| number.real().abs() <= REACH)
}

/// What a line says.
#[derive(Clone, Debug, PartialEq)]
pub enum Meaning {
    /// Nothing but white space.
    Blank,
    /// Text for people, and every command this program doesn't know.
    Comment,
    /// `0 STEP`
    Step,
    /// Another file is put here (type 1).
    Reference(Box<Reference>),
    /// Something made of points (types 2 to 5, and this program's own measuring lines).
    Shape(Arc<Shape>),
    /// Which side of the following surfaces is the front, and whether that is known (`0 BFC`).
    Facing(Facing),
    /// The next reference is turned inside out.
    InvertNext,
    /// A picture is put on the following surfaces.
    Texture(Box<TextureLine>),
    /// A line for programs that show pictures (`0 !: …`). Inside picture data it holds a piece of that.
    Textured(Box<Meaning>),
    /// The following `0 !:` lines hold the picture with this name.
    PictureData(Box<str>),
    /// A picture behind the part to draw over.
    Backdrop(Box<Backdrop>),
    /// A name for a number, for use in the lines that follow.
    Constant(Box<Constant>),
    /// One step in calculating with solid bodies.
    Solid(Box<Solid>),
    /// The line can't be used.
    Faulty(Fault),
}

impl Meaning {
    /// The shape that is drawn, also by a `0 !:` line.
    pub fn shape(&self) -> Option<&Arc<Shape>> {
        match self {
            Self::Shape(shape) => Some(shape),
            Self::Textured(inner) => inner.shape(),
            _ => None,
        }
    }

    /// Whether it only says something about the next line, which it can't be parted from.
    pub fn is_for_next(&self) -> bool {
        match self {
            Self::InvertNext => true,
            Self::Texture(command) => matches!(**command, TextureLine::Next(_)),
            Self::Textured(inner) => inner.is_for_next(),
            _ => false,
        }
    }

    /// Whether it has only numbers within [`REACH`].
    pub(crate) fn is_in_reach(&self) -> bool {
        match self {
            Self::Shape(shape) => shape.points().iter().all(is_near),
            Self::Reference(reference) => is_in_reach(&reference.placement),
            Self::Solid(solid) => match &**solid {
                Solid::Body { placement, .. } | Solid::Copy { placement, .. } => is_in_reach(placement),
                _ => true,
            },
            Self::Backdrop(picture) => {
                is_near(&picture.origin) && picture.scale.iter().all(|size| size.real().abs() <= REACH)
            }
            Self::Textured(inner) => inner.is_in_reach(),
            _ => true,
        }
    }

    pub(crate) fn shape_mut(&mut self) -> Option<&mut Arc<Shape>> {
        match self {
            Self::Shape(shape) => Some(shape),
            Self::Textured(inner) => inner.shape_mut(),
            _ => None,
        }
    }

    /// What a line with this [`shape`](Self::shape) says.
    pub(crate) fn drawing(&self) -> String {
        match self {
            Self::Shape(shape) => shape.to_string(),
            Self::Textured(inner) => format!("0 !: {}", inner.drawing()),
            _ => String::new(),
        }
    }
}

/// Why a line can't be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// It doesn't start with a line type.
    NoType,
    /// There is no such line type.
    UnknownType(u8),
    /// It has too few or too many words.
    WordCount {
        /// How many there are.
        found: usize,
        /// How many there must be.
        needed: usize,
    },
    /// The colour is neither a number nor `0x2RRGGBB`.
    Colour,
    /// Something is not a number.
    Number,
    /// A number is beyond [`REACH`].
    TooFar,
    /// Both ends are the same point.
    SameEnds,
    /// The matrix flattens the file.
    Flattened,
    /// The file name has a `/`.
    Slash,
    /// The texture command has a mistake.
    Texture,
    /// A command of this program or its original has a mistake.
    Command,
    /// The picture has no name.
    Unnamed,
}

/// A line of type 1.
#[derive(Clone, Debug, PartialEq)]
pub struct Reference {
    /// Replaces the main colour in the file.
    pub colour: Colour,
    /// Where the file is put.
    pub placement: Placement<Decimal>,
    /// The file name as written.
    pub name: String,
}

impl Reference {
    /// The same file after a movement.
    pub fn moved(&self, by: &Placement<Decimal>) -> Self {
        Self { placement: with_all_axes(*by * self.placement), ..self.clone() }
    }
}

/// The place of a file so that nothing gets lost: an axis that has no length once it is written gets the length of one,
/// as the file would be flat otherwise.
pub fn with_all_axes(mut placement: Placement<Decimal>) -> Placement<Decimal> {
    for (axis, _) in lost_axes(&placement.matrix).into_iter().enumerate().filter(|(_, is_lost)| *is_lost) {
        placement.matrix.0[axis].0[axis] = Decimal::ONE;
    }
    placement
}

/// Which axes a matrix leaves nothing of once it is written.
pub(crate) fn lost_axes(matrix: &Matrix<Decimal>) -> [bool; 3] {
    let least = Decimal::new(1, 5);
    let is_empty = |vector: Vector<Decimal>| vector.0.iter().all(|value| tidy(*value).abs() < least);
    let columns = matrix.columns();
    [0, 1, 2].map(|axis| is_empty(matrix[axis]) || tidy(matrix[axis][axis]).abs() < least && is_empty(columns[axis]))
}

/// What the points of a [`Shape`] make.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ShapeKind {
    /// An edge between two points (type 2).
    Line,
    /// A surface with three corners (type 3).
    Triangle,
    /// A surface with four corners (type 4).
    Quad,
    /// An edge that shows only while the two other points are on the same side of it (type 5).
    Conditional,
    /// A single point.
    Vertex,
    /// Shows how far two points are apart.
    Distance,
    /// Shows the angle at the first point between the directions to the two others.
    Protractor,
}

impl ShapeKind {
    /// How many points it has.
    pub const fn count(self) -> usize {
        match self {
            Self::Vertex => 1,
            Self::Line | Self::Distance => 2,
            Self::Triangle | Self::Protractor => 3,
            Self::Quad | Self::Conditional => 4,
        }
    }

    /// Whether it is a surface.
    pub const fn is_face(self) -> bool {
        matches!(self, Self::Triangle | Self::Quad)
    }

    const fn words(self) -> &'static str {
        match self {
            Self::Line => "2",
            Self::Triangle => "3",
            Self::Quad => "4",
            Self::Conditional => "5",
            Self::Vertex => "0 !LPE VERTEX",
            Self::Distance => "0 !LPE DISTANCE",
            Self::Protractor => "0 !LPE PROTRACTOR",
        }
    }
}

/// Something made of one to four points.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shape {
    kind: ShapeKind,
    /// Its colour. A single vertex has none and keeps the main colour here.
    pub colour: Colour,
    points: [Point; 4],
}

impl Shape {
    /// A shape of these points, or nothing if there are too few or too many for this kind.
    pub fn new(kind: ShapeKind, colour: Colour, points: &[Point]) -> Option<Self> {
        if points.len() != kind.count() {
            return None;
        }
        let mut all = [Point::ZERO; 4];
        all[..points.len()].copy_from_slice(points);
        Some(Self { kind, colour, points: all })
    }

    /// An edge.
    pub const fn line(colour: Colour, [a, b]: [Point; 2]) -> Self {
        Self { kind: ShapeKind::Line, colour, points: [a, b, Point::ZERO, Point::ZERO] }
    }

    /// A surface with three corners.
    pub const fn triangle(colour: Colour, [a, b, c]: [Point; 3]) -> Self {
        Self { kind: ShapeKind::Triangle, colour, points: [a, b, c, Point::ZERO] }
    }

    /// A surface with four corners.
    pub const fn quad(colour: Colour, points: [Point; 4]) -> Self {
        Self { kind: ShapeKind::Quad, colour, points }
    }

    /// An edge with its two control points.
    pub const fn conditional(colour: Colour, [a, b]: [Point; 2], [c, d]: [Point; 2]) -> Self {
        Self { kind: ShapeKind::Conditional, colour, points: [a, b, c, d] }
    }

    /// What it is.
    pub const fn kind(&self) -> ShapeKind {
        self.kind
    }

    /// Its points in the order of the line.
    pub fn points(&self) -> &[Point] {
        &self.points[..self.kind.count()]
    }

    /// Its points, to change them.
    pub fn points_mut(&mut self) -> &mut [Point] {
        &mut self.points[..self.kind.count()]
    }

    /// The same with every point changed in the same way.
    pub fn map(mut self, change: impl FnMut(Point) -> Point) -> Self {
        let mut change = change;
        self.points_mut().iter_mut().for_each(|point| *point = change(*point));
        self
    }

    /// Its points without the controls of a conditional line, which only tell when it is seen.
    pub fn ends(&self) -> &[Point] {
        if self.kind == ShapeKind::Conditional { &self.points[..2] } else { self.points() }
    }

    /// The edges around it, or the edge it is.
    pub fn sides(&self) -> impl Iterator<Item = [Point; 2]> {
        let ends = self.ends();
        let count = if ends.len() > 2 { ends.len() } else { ends.len() - 1 };
        (0..count).map(|at| [ends[at], ends[(at + 1) % ends.len()]])
    }

    /// The same surface seen from the other side. Everything else stays.
    pub fn flipped(&self) -> Self {
        let mut other = self.clone();
        other.flip();
        other
    }

    /// Turns the front of a surface to the other side.
    pub fn flip(&mut self) {
        match self.kind {
            ShapeKind::Triangle => self.points.swap(0, 1),
            ShapeKind::Quad => self.points.swap(1, 3),
            _ => {}
        }
    }
}

/// `0 BFC …`: what is stated about the front sides of the following surfaces. Parts left open stay as they were.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Facing {
    /// Whether the file promises correct front sides.
    pub certified: Option<bool>,
    /// Whether back sides may be left out.
    pub clipped: Option<bool>,
    /// Whether corners go clockwise around the front instead of counter-clockwise.
    pub clockwise: Option<bool>,
}

impl Facing {
    /// Whether corners go clockwise around the front from here on. Nothing if that is not known.
    pub(crate) fn clockwise_after(self, before: Option<bool>) -> Option<bool> {
        if self.certified == Some(false) { None } else { self.clockwise.or(before) }
    }
}

/// `0 !LPE PNG …`: a picture to draw over.
#[derive(Clone, Debug, PartialEq)]
pub struct Backdrop {
    /// The middle of the picture, measured along its own axes, see [`Backdrop::placement`].
    pub origin: Point,
    /// Turned in degrees around y, then around x, then around z.
    pub angles: Vector<Decimal>,
    /// Half its width and half its height.
    pub scale: [Decimal; 2],
    /// Its file.
    pub path: String,
}

impl Backdrop {
    /// Where the picture is in the part: x points to its right, y down, and z away from who looks at its front. Its
    /// size is left out.
    pub fn placement(&self) -> Placement<f64> {
        let [a, b, c] = self.angles.real().0;
        let [x, y, z] = Vector::AXES;
        let matrix = Matrix::rotation(z, c) * Matrix::rotation(x, b) * Matrix::rotation(y, a);
        Placement { matrix, offset: matrix * self.origin.real() }
    }
}

/// `0 !LPE CONST name = value`
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Constant {
    /// What it is called.
    pub name: String,
    /// What was calculated, as text. It may be something else than a number, such as a colour.
    pub value: String,
}

/// Writes a number the way the original program does: without traces of rounding, as short as possible.
pub(crate) fn tidy(value: Decimal) -> Decimal {
    value.tidy(Tidy::Usual)
}

pub(crate) fn write_point(text: &mut impl fmt::Write, point: &Vector<Decimal>) -> fmt::Result {
    point.0.iter().try_for_each(|value| {
        text.write_str(" ")?;
        value.write_to(text)
    })
}

impl fmt::Display for Shape {
    /// The line that says this.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Most lines fit, so the text rarely has to grow. Thousands may be written at once.
        let mut text = String::with_capacity(128);
        text.push_str(self.kind.words());
        if self.kind != ShapeKind::Vertex {
            write!(text, " {}", self.colour)?;
        }
        self.points().iter().try_for_each(|point| write_point(&mut text, point))?;
        f.write_str(&text)
    }
}

/// The twelve numbers of a placement, matrix values without traces of rounding.
pub(crate) struct Written<'a>(pub &'a Placement<Decimal>);

impl fmt::Display for Written<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_point(f, &self.0.offset)?;
        self.0.matrix.map(tidy).0.iter().try_for_each(|row| write_point(f, row))
    }
}

impl fmt::Display for Reference {
    /// The line that says this.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "1 {}{} {}", self.colour, Written(&self.placement), self.name)
    }
}

impl fmt::Display for Backdrop {
    /// The line that says this.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("0 !LPE PNG")?;
        write_point(f, &self.origin)?;
        write_point(f, &self.angles)?;
        write!(f, " {} {} {}", self.scale[0], self.scale[1], self.path)
    }
}
