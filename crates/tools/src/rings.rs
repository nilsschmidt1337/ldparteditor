mod stack;

use decimal::Decimal;
use ldraw::primitive::{Band, Form, Primitive};
use ldraw::{Colour, Document, Found, Meaning, Reference, Shape};
use mesh::{Matrix, Placement, Vector};

use crate::primitive::{Part, made, too_many_edges};
use crate::settings::{Kind, Unit, choice, settings};
use crate::tool::{Count, Input, Operation, Output, Refusal};
use stack::{PLACES, Stack, stack};

choice! {
    /// What fills the space between two radii.
    pub enum Slope {
        Ring = "ring", "Rings";
        Cone = "cone", "Cones";
    }
}

choice! {
    /// Which primitives may be used.
    pub enum Allowed {
        Existing = "existing", "The ones in the library";
        Any = "any", "All sizes";
    }
}

choice! {
    /// What happens if no primitives fit.
    pub enum Otherwise {
        Surfaces = "surfaces", "Make the shape from surfaces";
        Nothing = "nothing", "Do nothing";
    }
}

const RADIUS: Kind = Kind::Number { least: Decimal::ZERO, most: Decimal::new(10000, 0), unit: Unit::Length };
const HEIGHT: Kind = Kind::Number { least: Decimal::new(1, 4), most: Decimal::new(10000, 0), unit: Unit::Length };
/// The sizes that names of primitives have room for. Discs and full cones have none, which counts as 0.
const SIZES: std::ops::RangeInclusive<u32> = 1..=99;

settings! {
    /// Fills the space between two radii with as few primitives as possible.
    pub struct RingsAndCones {
        slope: Slope = Slope::Ring, "Fill with", Slope::KIND, "";
        radius1: Decimal = Decimal::ONE, "First radius", RADIUS, "With 0 there is no hole.";
        radius2: Decimal = Decimal::new(10, 0), "Second radius", RADIUS, "";
        height: Decimal = Decimal::ONE, "Height", HEIGHT, "", when "slope" = ["cone"];
        fine: bool = false, "High resolution", Kind::Switch, "A circle has 48 edges instead of 16.";
        part: Part = Part::Whole, "Part of the circle", Part::KIND, "";
        segments: u32 = 4, "Edges of this part", Kind::Whole { least: 1, most: 48 }, "", when "part" = ["own"];
        allowed: Allowed = Allowed::Existing, "Use", Allowed::KIND, "";
        otherwise: Otherwise = Otherwise::Surfaces, "If nothing fits", Otherwise::KIND, "";
    }
}

impl RingsAndCones {
    fn primitive(&self, size: Decimal, width: Decimal) -> Result<Primitive, Refusal> {
        let form = match self.slope {
            Slope::Ring if size.is_zero() => Form::Disc,
            Slope::Ring => Form::Ring(Band { size, width }),
            Slope::Cone => Form::Cone(Band { size, width }),
        };
        let divisions = if self.fine { 48 } else { 16 };
        let segments = self.part.edges(divisions, self.segments)?;
        Primitive::new(form, divisions, segments, false).ok_or_else(|| Refusal::Impossible(too_many_edges(divisions)))
    }

    /// Where a primitive goes that reaches from one height to another. Cones are upside down, as they get narrower with
    /// their height. Rings are turned over like in the original, and discs like the rings around them.
    fn placement(&self, form: &Form, scale: Decimal, [start, end]: [Decimal; 2]) -> Placement<Decimal> {
        let (height, end) = match form {
            Form::Cone(_) => (start - end, end),
            _ => (-Decimal::ONE, Decimal::ZERO),
        };
        Placement {
            matrix: Matrix::scale(Vector([scale, height, scale])),
            offset: Vector([Decimal::ZERO, end, Decimal::ZERO]),
        }
    }

    /// The lines that fill the space with primitives, and how much too large they are. Nothing if none fit.
    fn primitives(&self, input: &Input<'_>, from: Decimal, to: Decimal) -> Result<Option<(Vec<String>, f64)>, Refusal> {
        let sized = |size: u32| self.primitive(Decimal::new(size.into(), 0), Decimal::ONE);
        let (from, to) = (from.to_f64(), to.to_f64());
        let mut sizes = Vec::new();
        for size in if from > 0.0 { SIZES } else { 0..=0 } {
            let can_be_made = self.allowed == Allowed::Any && size > 0;
            if can_be_made || !matches!(input.library.find(&sized(size)?.name()), Found::Missing) {
                sizes.push(size);
            }
        }
        let found = match sizes[..] {
            [0] => Some(Stack { pieces: vec![(0, to)], deviation: 0.0 }),
            _ => stack(&sizes, from, to),
        };
        let Some(Stack { pieces, deviation }) = found else { return Ok(None) };
        let mut start = Decimal::ZERO;
        let mut lines = Vec::new();
        for (size, scale) in pieces {
            let primitive = sized(size)?;
            let reached = (scale * f64::from(size + 1) - from) / (to + deviation - from);
            let end = (Decimal::from_f64(reached) * self.height).round_places(PLACES);
            let scale = Decimal::from_f64(scale).round_places(PLACES);
            let placement = self.placement(primitive.form(), scale, [start, end]);
            lines.push(Reference { colour: Colour::MAIN, placement, name: primitive.name() }.to_string());
            start = end;
        }
        // A line has no room for the scale or the height of a primitive that is far too thin.
        let written = Document::parse(&lines.join("\n"));
        let fits = written.lines().all(|line| matches!(line.meaning(), Meaning::Reference(_)));
        Ok(fits.then_some((lines, deviation)))
    }

    /// The same shape from surfaces. They are where the primitives would be and face the same way.
    fn surfaces(&self, from: Decimal, to: Decimal) -> Result<Vec<Shape>, Refusal> {
        let primitive = self.primitive(from, to - from)?;
        let scale = if *primitive.form() == Form::Disc { to } else { Decimal::ONE };
        let placement = self.placement(primitive.form(), scale, [Decimal::ZERO, self.height]);
        let is_mirrored = placement.matrix.determinant().is_negative();
        let place = |shape: Shape| {
            let shape = shape.map(|point| placement * point);
            if is_mirrored { shape.flipped() } else { shape }
        };
        Ok(primitive.exact_shapes().into_iter().map(place).collect())
    }
}

impl Operation for RingsAndCones {
    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let [a, b] = [self.radius1, self.radius2].map(|radius| radius.round_places(PLACES));
        let (from, to) = (a.min(b), a.max(b));
        Refusal::unless(from != to, "Both radii are the same")?;
        let Some((lines, deviation)) = self.primitives(input, from, to)? else {
            let why = "Found no primitives that fit between these radii";
            Refusal::unless(self.otherwise == Otherwise::Surfaces, why)?;
            return Ok(made(input.place, Vec::new(), &self.surfaces(from, to)?));
        };
        let words = ["primitive", "primitives"].map(|word| match format!("{deviation:.4}") {
            deviation if deviation == "0.0000" => word.into(),
            deviation => format!("{word} with {deviation} deviation").into(),
        });
        let counts = vec![Count { number: lines.len(), words }];
        Ok(Output { counts, ..Output::adding(input.place, lines) })
    }
}
