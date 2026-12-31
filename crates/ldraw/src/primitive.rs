//! Round primitives: circles, discs, rings, cones, cylinders, tori and spheres with any number of edges.

use std::ops::{Range, RangeInclusive};

use decimal::Decimal;
use mesh::{Scalar, Vector};
use serde::{Deserialize, Serialize};

use crate::{Colour, Document, Point, Shape, ShapeKind};

/// What a round primitive is. All of them have the radius 1 unless they say something else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// Edges around a circle.
    Circle,
    /// A full circle or a sector of it.
    Disc,
    /// What a disc leaves of the square around it.
    NegativeDisc,
    /// The same, but cut off where the circle ends.
    TruncatedNegativeDisc,
    /// What a disc leaves of a polygon with 16 sides around it.
    Tangent,
    /// The piece of a disc that a straight line cuts off.
    Chord,
    /// A flat surface between two circles.
    Ring(Band),
    /// A surface between two circles, the inner one a unit lower.
    Cone(Band),
    /// A tube with a height of 1.
    Cylinder,
    /// The same without conditional lines.
    PlainCylinder,
    /// A tube cut by a slope that starts at the bottom.
    SlopedCylinder,
    /// The part that such a slope cuts off.
    ConvexSlopedCylinder,
    /// A tube that gets one unit higher with every quarter.
    HelicalCylinder,
    /// Its upper edge.
    HelicalEdge,
    /// A ring with a round cross section.
    Torus(Torus),
    /// An eighth of a ball.
    Sphere,
}

/// The forms without sizes with the word for them in names of files, and their title with `#` for the part of the circle.
const PLAIN: [(Form, &str, &str); 13] = [
    (Form::Circle, "edge", "Circle #"),
    (Form::Disc, "disc", "Disc #"),
    (Form::NegativeDisc, "ndis", "Disc Negative #"),
    (Form::TruncatedNegativeDisc, "tndis", "Disc Negative Truncated #"),
    (Form::Tangent, "tang", "Disc Negative Tangent #"),
    (Form::Chord, "chrd", "Chord #"),
    (Form::Cylinder, "cyli", "Cylinder #"),
    (Form::PlainCylinder, "cyli2", "Cylinder #  without Conditional Lines"),
    (Form::SlopedCylinder, "cyls", "Cylinder Sloped #"),
    (Form::ConvexSlopedCylinder, "cyls2", "Cylinder Sloped # Convex"),
    (Form::HelicalCylinder, "cylh", "Cylinder Helical #"),
    (Form::HelicalEdge, "edgh", "Cylinder Helical Edge #"),
    (Form::Sphere, "sphe", "Sphere #"),
];

/// The two circles of a ring or a cone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Band {
    /// The inner radius.
    pub size: Decimal,
    /// How much larger the outer radius is.
    pub width: Decimal,
}

/// The sizes of a torus. It is written so that the larger circle has the radius 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Torus {
    /// Which part of the cross section it has.
    pub side: Side,
    /// The edges of a full cross section.
    pub across: u32,
    /// The radius of the circle that the tube follows.
    pub major: Decimal,
    /// The radius of the tube.
    pub minor: Decimal,
}

/// A part of the cross section of a torus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// The quarter that faces the middle.
    Inside,
    /// The quarter that faces outwards.
    Outside,
    /// All of it.
    Tube,
}

impl Side {
    /// The letter for it in names of files, and the word in titles.
    const fn words(self) -> (char, &'static str) {
        match self {
            Self::Inside => ('i', "Inside"),
            Self::Outside => ('o', "Outside"),
            Self::Tube => ('q', "Tube"),
        }
    }
}

/// How many edges a circle has at most when primitives are shown with finer curves: a multiple of 8 from 8 to 96.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "u32", into = "u32")]
pub struct Quality(u32);

impl From<u32> for Quality {
    fn from(typed: u32) -> Self {
        Self::new(typed)
    }
}

impl From<Quality> for u32 {
    fn from(quality: Quality) -> Self {
        quality.edges()
    }
}

impl Quality {
    /// The lowest and the highest one.
    pub const RANGE: [u32; 2] = [8, 96];
    /// How far it is from one to the next.
    pub const STEP: u32 = 8;

    /// The nearest possible quality that isn't above the typed one.
    pub fn new(typed: u32) -> Self {
        let [least, most] = Self::RANGE;
        Self((typed - typed % Self::STEP).clamp(least, most))
    }

    /// The number of edges.
    pub const fn edges(self) -> u32 {
        self.0
    }
}

impl Default for Quality {
    fn default() -> Self {
        Self(56)
    }
}

/// A round primitive with a number of edges. Every value can be made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Primitive {
    form: Form,
    divisions: u32,
    segments: u32,
    clockwise: bool,
}

impl Primitive {
    /// How many edges a full circle can have.
    pub const DIVISIONS: RangeInclusive<u32> = 3..=360;

    /// A primitive with `segments` edges out of `divisions` that a full circle has. Nothing if a circle has a number of
    /// edges outside of [`Primitive::DIVISIONS`], if there are more segments than divisions, a size that isn't above 0,
    /// a torus whose tube is too thin for 4 places, or a sphere whose divisions 4 doesn't divide.
    pub fn new(form: Form, divisions: u32, segments: u32, clockwise: bool) -> Option<Self> {
        let sizes = match form {
            Form::Ring(band) | Form::Cone(band) => !band.size.is_negative() && band.width > Decimal::ZERO,
            Form::Torus(torus) => Self::DIVISIONS.contains(&torus.across) && torus.ratio() > Decimal::ZERO,
            Form::Sphere => divisions.is_multiple_of(4),
            _ => true,
        };
        let is_possible = sizes && Self::DIVISIONS.contains(&divisions) && (1..=divisions).contains(&segments);
        is_possible.then_some(Self { form, divisions, segments, clockwise })
    }

    /// The primitive that shows a file of the library with more or fewer edges, if the file is a primitive that has
    /// such a form. The name of the file says that, and for a torus the comments in it.
    pub fn finer(name: &str, file: &Document, quality: Quality) -> Option<Self> {
        let name = name.to_lowercase().replace('\\', "/");
        let name = name.strip_suffix(".dat")?;
        let name = match name.split_once('/') {
            None => name,
            Some(("48", name)) if quality.edges() > 48 => name,
            Some(_) => return None,
        };
        let (form, fraction) = named(name).or_else(|| torus_in(name, file, quality))?;
        let [segments, divisions] = reduced(fraction);
        let times = quality.edges().checked_div(divisions)?.max(1);
        Self::new(form, divisions * times, segments * times, false)
    }

    /// What it looks like.
    pub const fn form(&self) -> &Form {
        &self.form
    }

    /// Its lines, triangles and quads, then its conditional lines.
    pub fn shapes(&self) -> Vec<Shape> {
        // Coordinates that several files share must be the same in all of them, so everything is rounded alike.
        self.build(|value| match self.form {
            Form::Sphere => value.round_places(7),
            _ => value.round_places(8).round_places(4),
        })
    }

    /// The same without rounding, for sizes that fit to scaled primitives: the points of the circle have 4 places, as
    /// everywhere, and are only multiplied.
    pub fn exact_shapes(&self) -> Vec<Shape> {
        self.build(|value| value)
    }

    fn build(&self, finish: impl Fn(Decimal) -> Decimal) -> Vec<Shape> {
        let one = Decimal::ONE;
        let height = |step: i64| number(4 * step).over(number(self.divisions)).unwrap_or_default();
        let edge = |ends| Shape::line(Colour::EDGE, ends);
        let triangle = |corners| Shape::triangle(Colour::MAIN, corners);
        let shapes = match self.form {
            Form::Circle => self.steps(|a, b| edge([self.at(a), self.at(b)])),
            Form::HelicalEdge => self.steps(|a, b| edge([a, b].map(|step| raised(self.at(step), one, height(step))))),
            Form::Disc => self.steps(|a, b| triangle([Point::ZERO, self.at(a), self.at(b)])),
            Form::Chord => self.steps(|a, b| triangle([self.at(0), self.at(a), self.at(b)])),
            Form::NegativeDisc => self.around(4, None),
            Form::TruncatedNegativeDisc => self.around(4, Some(self.at(self.segments.into())[2])),
            Form::Tangent => self.around(16, None),
            Form::Ring(Band { size, width }) => {
                self.wall(None, |point, _| [size + width, size].map(|radius| raised(point, radius, Decimal::ZERO)))
            }
            // At the tip of a full cone all points of the upper circle are the same one.
            Form::Cone(Band { size, width }) => self
                .wall(Some(if size.is_zero() { LOWER } else { UPPER }), |point, _| {
                    [raised(point, size, one), raised(point, size + width, Decimal::ZERO)]
                }),
            Form::Cylinder => self.wall(Some(UPPER), |point, _| [raised(point, one, one), point]),
            Form::PlainCylinder => self.wall(None, |point, _| [raised(point, one, one), point]),
            Form::SlopedCylinder => {
                self.wall(Some(UPPER), |point, step| [raised(point, one, one - self.at(step)[0]), point])
            }
            Form::ConvexSlopedCylinder => {
                // It is highest at the opposite side, and begins a quarter before, where its height is 0.
                self.wall(Some(LOWER), |Vector([x, y, z]), _| [Vector([-z, z, x]), Vector([-z, y, x])])
            }
            Form::HelicalCylinder => self.wall(Some(LOWER), |point, step| [raised(point, one, height(step)), point]),
            Form::Torus(torus) => self.torus(&torus),
            Form::Sphere => self.sphere(),
        };
        // Corners can be at the same place, such as those at the tip of a cone. With many edges and few places, some of
        // the surfaces have no area anymore or are bent, and others are flat together.
        let rounded = shapes.into_iter().map(|shape| shape.map(|point| point.map(&finish)));
        let whole = rounded.filter_map(Shape::without_same_corners).flat_map(|shape| shape.mended(&|_| false));
        let seen = whole.flat_map(Shape::evened).filter(|shape| !shape.is_never_seen());
        seen.map(|shape| if self.clockwise { shape.flipped() } else { shape }).collect()
    }

    /// The point of the circle after so many edges, with 4 places like in every primitive.
    fn at(&self, step: i64) -> Point {
        on_circle(step, self.divisions)
    }

    const fn is_closed(&self) -> bool {
        self.segments == self.divisions
    }

    fn steps(&self, make: impl Fn(i64, i64) -> Shape) -> Vec<Shape> {
        (0..self.segments.into()).map(|step| make(step, step + 1)).collect()
    }

    /// Where the circle would go on in a straight line behind its first or its last point.
    fn beyond(&self, step: i64, direction: f64) -> Point {
        let edge = std::f64::consts::TAU / f64::from(self.divisions);
        // With 4 edges or fewer, that line never meets the direction of the next point.
        let length = direction * if self.divisions > 4 { edge.tan() } else { 1.0 };
        let (sin, cos) = (edge * step as f64).sin_cos();
        Vector([cos - sin * length, 0.0, sin + cos * length]).map(rounded)
    }

    /// Quads between two curves, which both follow the circle. `ends` gives the points of the upper and the lower one
    /// from a point of the circle and the number of the line there. Lines between the quads bend by the neighbours on
    /// the curve that `bends` chooses.
    fn wall(&self, bends: Option<fn([Point; 2]) -> Point>, ends: impl Fn(Point, i64) -> [Point; 2]) -> Vec<Shape> {
        let mut shapes = self.steps(|a, b| {
            let ([above, below], [next_above, next_below]) = (ends(self.at(a), a), ends(self.at(b), b));
            Shape::quad(Colour::MAIN, [next_below, below, above, next_above])
        });
        if let Some(chosen) = bends {
            let last = i64::from(self.segments);
            shapes.extend((0..=last - i64::from(self.is_closed())).map(|step| {
                let is_open = |end| !self.is_closed() && step == end;
                let before = if is_open(0) { self.beyond(step, -1.0) } else { self.at(step - 1) };
                let after = if is_open(last) { self.beyond(step, 1.0) } else { self.at(step + 1) };
                let controls = [before, after].map(|point| chosen(ends(point, step)));
                Shape::conditional(Colour::EDGE, ends(self.at(step), step), controls)
            }));
        }
        shapes
    }

    /// Triangles between the circle and a regular polygon around it, whose sides touch the circle at whole multiples
    /// of its angle. `cut` is where the first corner of a square ends instead.
    fn around(&self, sides: i64, cut: Option<Decimal>) -> Vec<Shape> {
        let half = std::f64::consts::PI / sides as f64;
        let corner = |number: i64| {
            let (sin, cos) = (half * (2 * number + 1) as f64).sin_cos();
            let corner = Vector([cos, 0.0, sin]).map(|value| rounded(value / half.cos()));
            Vector([corner[0], corner[1], cut.filter(|_| number == 0).unwrap_or(corner[2])])
        };
        // Places on the circle count in parts of half an edge, so that all of these are whole numbers.
        let side = 2 * i64::from(self.divisions);
        // The polygon turns where one of its sides touches the circle, which can be in the middle of an edge. Then the
        // nearer end of the edge fills the turn.
        let turns = |places: Range<i64>, step| {
            let turned = (0..sides).filter(move |number| places.contains(&((number + 1) * side)));
            turned.map(move |number| [corner(number), corner(number + 1), self.at(step)])
        };
        let triangles = (0..i64::from(self.segments)).flat_map(|step| {
            let [start, middle, end] = [0, 1, 2].map(|half| (2 * step + half) * sides);
            let along = [corner((middle - 1) / side), self.at(step + 1), self.at(step)];
            turns(start + 1..middle, step).chain([along]).chain(turns(middle..end, step + 1))
        });
        triangles.map(|corners| Shape::triangle(Colour::MAIN, corners)).collect()
    }

    fn torus(&self, torus: &Torus) -> Vec<Shape> {
        let of_major = |value: Decimal| value.over(torus.major).unwrap_or_default();
        // The point after so many edges around the torus and so many across it.
        let at = |step: i64, row: i64| {
            let across = on_circle(row, torus.across);
            let radius = of_major(torus.major + across[2] * torus.minor);
            raised(self.at(step), radius, of_major(across[0] * torus.minor))
        };
        let quarters = |count: i64| (i64::from(torus.across) * count + 2) / 4;
        let (first, last) = match torus.side {
            Side::Inside => (quarters(3), quarters(4)),
            Side::Outside => (0, quarters(1)),
            Side::Tube => (0, quarters(4)),
        };
        let (steps, rows) = (0..i64::from(self.segments), first..last);
        let cells = steps.clone().flat_map(|step| rows.clone().map(move |row| (step, row)));
        let quad = |(a, row)| [at(a, row), at(a + 1, row), at(a + 1, row + 1), at(a, row + 1)];
        let mut shapes: Vec<Shape> = cells.map(|cell| Shape::quad(Colour::MAIN, quad(cell))).collect();

        // Lines around the torus. Where the surface ends, a control point goes on straight up or straight outwards.
        let level = |point: Point, height: Point| Vector([point[0], height[1], point[2]]);
        for step in steps.clone() {
            for row in first + i64::from(torus.side == Side::Tube)..=last {
                let (here, before, after) = (at(step + 1, row), at(step + 1, row - 1), at(step + 1, row + 1));
                let controls = match torus.side {
                    Side::Inside if row == first => [level(here, before), after],
                    Side::Inside if row == last => [before, level(after, here)],
                    Side::Outside if row == first => [level(before, here), after],
                    Side::Outside if row == last => [before, level(here, after)],
                    _ => [before, after],
                };
                shapes.push(Shape::conditional(Colour::EDGE, [here, at(step, row)], controls));
            }
        }
        // Lines across it.
        for step in i64::from(self.is_closed())..=steps.end {
            for row in rows.clone() {
                // Where the tube touches the axis, there is nothing beside the line.
                let beside = if at(step, row) == at(step + 1, row) { row + 1 } else { row };
                let (here, mut before, mut after) = (at(step, beside), at(step - 1, beside), at(step + 1, beside));
                if !self.is_closed() && step == 0 {
                    before = Vector([here[0], here[1], -after[2]]);
                } else if !self.is_closed() && step == steps.end {
                    after = here + Vector([-here[2], Decimal::ZERO, here[0]]);
                }
                shapes.push(Shape::conditional(Colour::EDGE, [at(step, row), at(step, row + 1)], [before, after]));
            }
        }
        shapes
    }

    /// An eighth of a ball, divided like a triangle whose sides have as many edges as a quarter of the circle.
    fn sphere(&self) -> Vec<Shape> {
        let edges = self.divisions as usize / 4;
        let side = |edge: usize| 1.0 / ((std::f64::consts::TAU / f64::from(self.divisions) * edge as f64).tan() + 1.0);
        let y = |edge| Vector([side(edge), 0.0, 1.0 - side(edge)]);
        let z = |edge| Vector([1.0 - side(edge), side(edge), 0.0]);
        let x = |edge| Vector([0.0, 1.0 - side(edge), side(edge)]);
        let at = |i: usize, j: usize| {
            let along = y(i) + x(edges - i) + z(edges - j) + x(j) + y(i + j) + z(edges - i - j);
            Vector::to((along - x(0) - y(0) - z(0)).unit().unwrap_or_default())
        };
        let mut shapes = Vec::new();
        let mut lines = Vec::new();
        let [ax, ay, az]: [Point; 3] = Vector::AXES;
        for j in 0..edges {
            for i in 0..edges - j {
                let (a, b, c) = (at(i, j), at(i, j + 1), at(i + 1, j));
                let is_last = i + j + 1 == edges;
                shapes.push(Shape::triangle(Colour::MAIN, [a, b, c]));
                if !is_last {
                    shapes.push(Shape::triangle(Colour::MAIN, [b, at(i + 1, j + 1), c]));
                }
                let before = if i > 0 { at(i - 1, j + 1) } else { a - az };
                let beside = if is_last { b - ax } else { at(i + 1, j + 1) };
                let below = if j > 0 { at(i + 1, j - 1) } else { a - ay };
                let sides = [([a, b], [before, c]), ([b, c], [a, beside]), ([a, c], [b, below])];
                lines.extend(sides.map(|(ends, controls)| Shape::conditional(Colour::EDGE, ends, controls)));
            }
        }
        shapes.extend(lines);
        shapes
    }

    /// The edges it has and those of a full circle, as short as names of files have them.
    fn fraction(&self) -> [u32; 2] {
        let fraction = if self.form == Form::Sphere { [1, 8] } else { [self.segments, self.divisions] };
        match reduced(fraction) {
            [_, 1] => [4, 4],
            [1, 2] => [2, 4],
            fraction => fraction,
        }
    }

    /// How much of a circle it has.
    fn part(&self) -> Decimal {
        let [upper, lower] = self.fraction().map(number);
        upper.over(lower).unwrap_or_default()
    }

    /// The name of its file without folder and ending, and its title without its detail.
    fn words(&self) -> [String; 2] {
        let [upper, lower] = self.fraction();
        let part = with_place(self.part());
        let band = |word: &str, title: &str, Band { size, width }: Band| {
            let (size, width) = (short(size), short(width));
            let widths =
                if width == "1" { Default::default() } else { [format!("w{width}"), format!(" Width {width}")] };
            [format!("{upper}-{lower}{word}{size}{}", widths[0]), format!("{title} {size:>2} x {part}{}", widths[1])]
        };
        match self.form {
            Form::Ring(sizes) => band("ring", "Ring", sizes),
            Form::Cone(sizes) => band("con", "Cone", sizes),
            Form::Torus(torus) => {
                let (letter, side) = torus.side.words();
                let first = if torus.minor < torus.major { "t" } else { "r" };
                let (mixed, part) = if self.is_mixed() { ("m", long(self.part())) } else { ("", part) };
                let sweep = match [upper, lower] {
                    [4, 4] => "01".to_owned(),
                    [2, 4] => "02".to_owned(),
                    [1, lower] if lower < 100 => format!("{lower:02}"),
                    [upper, lower] => format!("{upper}-{lower}"),
                };
                let ratio = long(torus.ratio());
                let digits = ratio.trim_start_matches('0').chars().filter(char::is_ascii_digit);
                let digits: String = digits.take(4).collect();
                [format!("{first}{mixed}{sweep}{letter}{digits}"), format!("Torus {side}  1 x {ratio} x {part}")]
            }
            form => {
                let plain = PLAIN.iter().find(|(plain, ..)| *plain == form);
                let words = plain.map(|(_, word, title)| [format!("{upper}-{lower}{word}"), title.replace('#', &part)]);
                words.unwrap_or_default()
            }
        }
    }

    /// The name other files refer to it by, with the folder for all numbers of edges but 16.
    pub fn name(&self) -> String {
        let folder = if self.divisions == 16 { String::new() } else { format!("{}\\", self.divisions) };
        let [name, _] = self.words();
        format!("{folder}{name}.dat")
    }

    /// Whether the cross section of a torus is finer or coarser than the torus.
    fn is_mixed(&self) -> bool {
        matches!(self.form, Form::Torus(torus) if torus.across != self.divisions)
    }

    /// The first line of its file.
    pub fn title(&self) -> String {
        let detail = match self.divisions {
            _ if self.is_mixed() => "Mixed-Mode ",
            ..16 => "Lo-Res ",
            16 => "",
            _ => "Hi-Res ",
        };
        let [_, title] = self.words();
        format!("{detail}{title}")
    }

    /// Whether the official library takes primitives like this one.
    pub fn is_official(&self) -> bool {
        let fits = match self.form {
            Form::Ring(band) | Form::Cone(band) => band.width == Decimal::ONE && band.size.round_places(0) == band.size,
            Form::Torus(_) => self.divisions.is_multiple_of(self.segments),
            Form::TruncatedNegativeDisc => self.divisions >= 4 * self.segments,
            _ => true,
        };
        fits && !self.clockwise && matches!(self.divisions, 16 | 48)
    }

    /// The text of its file. Without an author it names the generator.
    pub fn file(&self, author: Option<&str>) -> String {
        let kind = if self.divisions == 16 { String::new() } else { format!("{}_", self.divisions) };
        let mut lines = vec![
            format!("0 {}", self.title()),
            format!("0 Name: {}", self.name()),
            format!("0 Author: {}", author.unwrap_or("Primitive Generator 2")),
            format!("0 !LDRAW_ORG Unofficial_{kind}Primitive"),
            "0 !LICENSE Licensed under CC BY 4.0 : see CAreadme.txt".to_owned(),
            String::new(),
            format!("0 BFC CERTIFY {}", if self.clockwise { "CW" } else { "CCW" }),
            String::new(),
        ];
        if let Form::Torus(torus) = &self.form {
            let ratio = long(torus.ratio());
            let part = if self.is_closed() { "1.00".to_owned() } else { short(self.part()) };
            lines.extend([
                format!("{MAJOR}{}", with_place(torus.major)),
                format!("{MINOR}{}", with_place(torus.minor)),
                format!("{SWEEP}{}/{} = {part}", self.segments, self.divisions),
                "0 // 1 9 0 0 0 1 0 0 0 1 0 0 0 1 4-4edge.dat".to_owned(),
                format!("0 // 1 12 1 0 0 {ratio} 0 0 0 0 {ratio} 0 1 0 4-4edge.dat"),
                String::new(),
            ]);
        }
        let shapes = self.shapes();
        let bend = shapes.iter().position(|shape| shape.kind() == ShapeKind::Conditional);
        let bend = bend.filter(|_| self.form != Form::Sphere).map(|at| lines.len() + at);
        lines.extend(shapes.iter().map(ToString::to_string));
        if let Some(at) = bend {
            lines.insert(at, "0 // conditional lines".to_owned());
        }
        lines.push("0 // Build by LDPartEditor (PrimGen 2.X)".to_owned());
        lines.join("\n")
    }
}

impl Torus {
    /// How much smaller the tube is than the circle it follows, with 4 places. It is 0 if a size isn't above 0.
    fn ratio(&self) -> Decimal {
        let is_possible = self.major > Decimal::ZERO && self.minor > Decimal::ZERO;
        self.minor.over(self.major).filter(|_| is_possible).unwrap_or_default().round_places(4)
    }
}

/// Which curve of a wall has the control points of its lines.
const UPPER: fn([Point; 2]) -> Point = |[above, _]| above;
const LOWER: fn([Point; 2]) -> Point = |[_, below]| below;

/// The comments that hold the sizes of a torus.
const MAJOR: &str = "0 // Major Radius: ";
const MINOR: &str = "0 // Tube(Minor) Radius: ";
const SWEEP: &str = "0 // Segments(Sweep): ";

/// The point after so many of the edges of a full circle with radius 1, from x to z. All primitives take its
/// coordinates with 4 places and multiply them with their radius, so that they fit together.
fn on_circle(step: i64, edges: u32) -> Point {
    let (sin, cos) = (std::f64::consts::TAU / f64::from(edges) * step as f64).sin_cos();
    Vector([cos, 0.0, sin]).map(rounded)
}

fn number(value: impl Into<i128>) -> Decimal {
    Decimal::new(value.into(), 0)
}

fn rounded(value: f64) -> Decimal {
    Decimal::from_f64(value).round_places(4)
}

/// A point of the circle with radius 1 at another radius and height.
fn raised(point: Point, radius: Decimal, height: Decimal) -> Point {
    Vector([point[0] * radius, height, point[2] * radius])
}

/// A number with exactly 4 places.
fn long(value: Decimal) -> String {
    format!("{:.4}", value.round_places(4).to_f64())
}

/// A number with 4 places without zeros at its end.
fn short(value: Decimal) -> String {
    value.round_places(4).to_f64().to_string()
}

/// The same, but with at least one place.
fn with_place(value: Decimal) -> String {
    format!("{:?}", value.round_places(4).to_f64())
}

/// A part of a circle with the smallest numbers. It isn't more than the whole circle.
fn reduced([upper, lower]: [u32; 2]) -> [u32; 2] {
    let upper = upper.min(lower);
    let (mut common, mut rest) = (lower, upper);
    while rest > 0 {
        (common, rest) = (rest, common % rest);
    }
    [upper, lower].map(|number| number / common.max(1))
}

/// The digits at the beginning of a text, and what follows.
fn digits(text: &str) -> (&str, &str) {
    text.split_at(text.find(|character: char| !character.is_ascii_digit()).unwrap_or(text.len()))
}

/// The form and the part of the circle that the name of a file says, without folder and ending.
fn named(name: &str) -> Option<(Form, [u32; 2])> {
    let (upper, rest) = digits(name);
    let (lower, kind) = digits(rest.strip_prefix('-')?);
    let fraction = [upper.parse().ok()?, lower.parse().ok()?];
    let number = |text: &str| -> Option<Decimal> {
        text.chars().all(|character| character.is_ascii_digit() || character == '.').then(|| text.parse().ok())?
    };
    let band = |sizes: &str| {
        let (size, width) = sizes.split_once('w').unwrap_or((sizes, "1"));
        Some(Band { size: number(size)?, width: number(width)? })
    };
    let form = if let Some((form, ..)) = PLAIN.iter().find(|(_, word, _)| *word == kind) {
        (*form != Form::Sphere || reduced(fraction) == [1, 8]).then_some(*form)?
    } else if let Some(sizes) = kind.strip_prefix("con") {
        Form::Cone(band(sizes)?)
    } else {
        // Old names are shorter, as they had to have 8 characters.
        Form::Ring(["ring", "rin", "ri"].iter().find_map(|word| band(kind.strip_prefix(word)?))?)
    };
    Some((form, fraction))
}

/// The torus that a file holds, by its name and the comments with its sizes.
fn torus_in(name: &str, file: &Document, quality: Quality) -> Option<(Form, [u32; 2])> {
    let rest = name.strip_prefix(['t', 'r'])?;
    let rest = rest.strip_prefix('m').unwrap_or(rest);
    let rest = rest.trim_start_matches(|character: char| character.is_ascii_digit() || character == '-');
    let mut sides = [Side::Inside, Side::Outside, Side::Tube].into_iter();
    let (side, ratio) = sides.find_map(|side| Some((side, rest.strip_prefix(side.words().0)?)))?;
    if ratio != "unit" && (ratio.len() != 4 || digits(ratio).0 != ratio) {
        return None;
    }
    let comment = |start: &str| Some(file.lines().find_map(|line| line.text().strip_prefix(start))?.trim());
    let (segments, divisions) = comment(SWEEP)?.split('=').next()?.split_once('/')?;
    let [major, minor] = [comment(MAJOR)?.parse().ok()?, comment(MINOR)?.parse().ok()?];
    let torus = Torus { side, across: quality.edges(), major, minor };
    Some((Form::Torus(torus), [segments.trim().parse().ok()?, divisions.trim().parse().ok()?]))
}
