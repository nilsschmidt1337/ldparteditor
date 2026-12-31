use std::borrow::Cow;
use std::collections::HashSet;

use decimal::Decimal;
use ldraw::primitive::{Band, Form, Primitive, Side, Torus};
use ldraw::{Document, Drawn, Place, Shape, ShapeKind};

use crate::settings::{Kind, Unit, choice, settings};
use crate::tool::{Input, NewFile, Operation, Output, Refusal};

choice! {
    /// What a primitive looks like.
    pub enum Look {
        Circle = "circle", "Circle";
        /// Between two circles in a plane.
        Ring = "ring", "Ring";
        /// Between two circles at different heights.
        Cone = "cone", "Cone";
        /// A ring with a round cross section.
        Torus = "torus", "Torus";
        Cylinder = "cylinder", "Cylinder";
        PlainCylinder = "plain-cylinder", "Cylinder without conditional lines";
        /// A tube cut by a slope.
        SlopedCylinder = "sloped-cylinder", "Cylinder, sloped";
        /// The piece that the slope cuts off.
        ConvexSlopedCylinder = "convex-sloped-cylinder", "Cylinder, sloped the other way";
        /// A tube that gets higher all around.
        HelicalCylinder = "helical-cylinder", "Cylinder, helical";
        HelicalEdge = "helical-edge", "Edge of a helical cylinder";
        Disc = "disc", "Disc";
        /// The square around a disc without the disc.
        NegativeDisc = "negative-disc", "Disc negative";
        /// The same, cut off at the end of the disc.
        TruncatedNegativeDisc = "truncated-negative-disc", "Disc negative, truncated";
        /// A disc cut by a line.
        Chord = "chord", "Chord";
        /// A polygon with 16 sides around a disc without the disc.
        Tangent = "tangent", "Disc negative, tangent";
        Sphere = "sphere", "Eighth of a sphere";
    }
}

choice! {
    /// How many edges a full circle has.
    pub enum Detail {
        /// 8, for studs seen from far away.
        Low = "8", "8, low";
        Normal = "16", "16, normal";
        /// 48, for large and transparent parts.
        High = "48", "48, high";
        Own = "own", "Other";
    }
}

choice! {
    /// How much of the circle is made.
    pub enum Part {
        Quarter = "1-4", "A quarter";
        Half = "2-4", "A half";
        ThreeQuarters = "3-4", "Three quarters";
        Whole = "4-4", "All of it";
        Own = "own", "Other";
    }
}

impl Part {
    /// How many edges it has, of a circle with so many. The last number is for any other part.
    pub(crate) fn edges(self, divisions: u32, own: u32) -> Result<u32, Refusal> {
        let (times, pieces, name) = match self {
            Self::Quarter => (1, 4, "quarters"),
            Self::Half => (1, 2, "halves"),
            Self::ThreeQuarters => (3, 4, "quarters"),
            Self::Whole => (1, 1, ""),
            Self::Own => return Ok(own),
        };
        if divisions.is_multiple_of(pieces) {
            Ok(divisions / pieces * times)
        } else {
            Err(Refusal::Impossible(format!("A circle with {divisions} edges can't be divided into {name}").into()))
        }
    }
}

choice! {
    /// Which part of a torus is made.
    pub enum TorusSide {
        Inside = "inside", "Inside";
        Outside = "outside", "Outside";
        Tube = "tube", "Whole tube";
    }
}

const EDGES: Kind = Kind::Whole { least: 3, most: 360 };
const RADIUS: Kind = Kind::Number { least: Decimal::new(1, 4), most: Decimal::new(1000, 0), unit: Unit::Length };

settings! {
    /// Makes a round primitive: circles, discs, rings, cones, cylinders, tori.
    pub struct MakePrimitive {
        look: Look = Look::Circle, "Shape", Look::KIND, "";
        detail: Detail = Detail::Normal, "Edges of a full circle", Detail::KIND, "";
        divisions: u32 = 16, "Number of edges", EDGES, "", when "detail" = ["own"];
        part: Part = Part::Quarter, "Part of the circle", Part::KIND, "", when "look" != ["sphere"];
        segments: u32 = 4, "Edges of this part", Kind::Whole { least: 1, most: 360 }, "", when "part" = ["own"];
        size: Decimal = Decimal::ONE, "Inner radius", RADIUS, "", when "look" = ["ring", "cone"];
        width: Decimal = Decimal::ONE, "Width", RADIUS, "", when "look" = ["ring", "cone"];
        side: TorusSide = TorusSide::Outside, "Part of the tube", TorusSide::KIND, "", when "look" = ["torus"];
        major: Decimal = Decimal::TWO, "Radius", RADIUS, "From the middle to the middle of the tube.",
            when "look" = ["torus"];
        minor: Decimal = Decimal::ONE, "Radius of the tube", RADIUS, "", when "look" = ["torus"];
        mixed: bool = false, "Other number of edges for the tube", Kind::Switch, "", when "look" = ["torus"];
        across: u32 = 16, "Edges around the tube", EDGES, "", when "mixed" = ["true"];
        clockwise: bool = false, "Clockwise", Kind::Switch, "For parts whose corners go clockwise around the front.";
    }
}

impl MakePrimitive {
    /// The primitive with these settings. Its name, title, file and whether it follows the official rules come with
    /// it.
    pub fn primitive(&self) -> Result<Primitive, Refusal> {
        let divisions = match self.detail {
            Detail::Low => 8,
            Detail::Normal => 16,
            Detail::High => 48,
            Detail::Own => self.divisions,
        };
        let segments = if self.look == Look::Sphere { 1 } else { self.part.edges(divisions, self.segments)? };
        // Names and files have 4 places.
        let [size, width, major, minor] =
            [self.size, self.width, self.major, self.minor].map(|size| size.round_places(4));
        let band = Band { size, width };
        let form = match self.look {
            Look::Circle => Form::Circle,
            Look::Ring => Form::Ring(band),
            Look::Cone => Form::Cone(band),
            Look::Torus => Form::Torus(Torus {
                side: match self.side {
                    TorusSide::Inside => Side::Inside,
                    TorusSide::Outside => Side::Outside,
                    TorusSide::Tube => Side::Tube,
                },
                across: if self.mixed { self.across } else { divisions },
                major,
                minor,
            }),
            Look::Cylinder => Form::Cylinder,
            Look::PlainCylinder => Form::PlainCylinder,
            Look::SlopedCylinder => Form::SlopedCylinder,
            Look::ConvexSlopedCylinder => Form::ConvexSlopedCylinder,
            Look::HelicalCylinder => Form::HelicalCylinder,
            Look::HelicalEdge => Form::HelicalEdge,
            Look::Disc => Form::Disc,
            Look::NegativeDisc => Form::NegativeDisc,
            Look::TruncatedNegativeDisc => Form::TruncatedNegativeDisc,
            Look::Chord => Form::Chord,
            Look::Tangent => Form::Tangent,
            Look::Sphere => Form::Sphere,
        };
        Primitive::new(form, divisions, segments, self.clockwise).ok_or_else(|| {
            Refusal::Impossible(match self.look {
                _ if segments > divisions => too_many_edges(divisions),
                Look::Sphere => "The number of edges of a sphere has to be a multiple of 4".into(),
                _ => "The tube is too thin for a torus with this radius".into(),
            })
        })
    }
}

impl Operation for MakePrimitive {
    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let is_closed = self.look == Look::Torus && self.side == TorusSide::Inside && self.major <= self.minor;
        Refusal::unless(!is_closed, "The inside of a torus needs a radius larger than that of its tube")?;
        let primitive = self.primitive()?;
        let file = NewFile {
            path: format!("p/{}", primitive.name().replace('\\', "/")),
            text: primitive.file(None),
            is_official: primitive.is_official(),
        };
        Ok(Output { file: Some(file), ..made(input.place, Vec::new(), &primitive.shapes()) })
    }
}

/// Why a part of a circle can't have more edges than the whole.
pub(crate) fn too_many_edges(divisions: u32) -> Cow<'static, str> {
    format!("The whole circle has only {divisions} edges").into()
}

/// What a tool answers that adds these shapes, below lines that say something about them.
pub(crate) fn made(place: Place, about: Vec<String>, shapes: &[Shape]) -> Output {
    let count = |kinds: &[ShapeKind]| shapes.iter().filter(|shape| kinds.contains(&shape.kind())).count();
    Output::adding(place, about.into_iter().chain(shapes.iter().map(ToString::to_string)))
        .count(count(&[ShapeKind::Triangle, ShapeKind::Quad]), "surface", "surfaces")
        .count(count(&[ShapeKind::Line]), "edge", "edges")
        .count(count(&[ShapeKind::Conditional]), "conditional line", "conditional lines")
}

/// How much of a sample a text has.
#[derive(Clone, Debug, PartialEq)]
pub struct Coverage {
    /// Hundredths of the sample's lines that the text has too.
    pub percent: f64,
    /// The first line of the text that the sample doesn't have: its number from 1 and what it says.
    pub first_other: Option<(usize, String)>,
}

/// Compares the text of a primitive with a sample, both without comments and conditional lines. Nothing if the sample
/// has no other lines. How numbers are written makes no difference.
pub fn coverage(text: &Document, sample: &Document) -> Option<Coverage> {
    fn drawn(document: &Document) -> impl Iterator<Item = (usize, String)> {
        document.lines().enumerate().filter_map(|(at, line)| match Drawn::of(line.meaning())? {
            Drawn::Shape(shape) if shape.kind() == ShapeKind::Conditional => None,
            Drawn::Shape(shape) => Some((at, shape.to_string())),
            Drawn::Reference(reference) => Some((at, reference.to_string())),
            Drawn::Solid { solid, .. } => Some((at, solid.to_string())),
        })
    }
    let wanted: HashSet<String> = drawn(sample).map(|(_, line)| line).collect();
    let (same, others): (Vec<_>, Vec<_>) = drawn(text).partition(|(_, line)| wanted.contains(line));
    let found: HashSet<String> = same.into_iter().map(|(_, line)| line).collect();
    let first_other = others.first().and_then(|(at, _)| Some((at + 1, text.line_at(*at)?.text().to_owned())));
    let percent = 100.0 * found.len() as f64 / wanted.len() as f64;
    (!wanted.is_empty()).then_some(Coverage { percent, first_other })
}
