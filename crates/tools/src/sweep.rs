use decimal::{Decimal, Tidy};
use ldraw::{Colour, Point, Shape, ShapeKind, swept};
use mesh::{Vector, VertexKey};

use crate::Selection;
use crate::settings::{Kind, Unit, settings};
use crate::sound::{PLACES, finished, rounded_point, sound};
use crate::tool::{Input, Operation, Output, Refusal};

const fn number(least: Decimal, most: i128, unit: Unit) -> Kind {
    Kind::Number { least, most: Decimal::new(most, 0), unit }
}

settings! {
    /// Leads a shape along two paths. The colours of the selected lines tell what they are, as
    /// [`swept`](ldraw::swept) says.
    pub struct Sweep {
        longest: Decimal = Decimal::new(100_000, 0), "Longest piece", number(Decimal::new(1, 4), 100_000, Unit::Length),
            "";
        changes: u32 = 1, "Changes of shape", Kind::Whole { least: 1, most: 1_000_000 },
            "How often the first shape turns into the second or back.";
        curve: Decimal = Decimal::new(10, 0), "Abruptness", number(Decimal::ONE, 100, Unit::None),
            "1 changes evenly, 10 like an S, 100 all at once.";
        centre: Decimal = Decimal::new(5, 1), "Middle of a change", number(Decimal::ZERO, 1, Unit::None), "";
        crease: Decimal = Decimal::new(180, 0), "Edges at bends over", number(Decimal::new(-1, 0), 180, Unit::Angle),
            "-1 makes an edge at every point of the path.";
        turn: Decimal = Decimal::ZERO, "Turn", number(Decimal::ZERO, 1_000_000, Unit::Angle),
            "By how much the shape turns from the start to the end.";
        widened: bool = false, "Keep width in bends", Kind::Switch, "";
        inverted: bool = false, "Swap front and back", Kind::Switch, "";
    }
}

impl Operation for Sweep {
    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let shapes: Vec<_> = input.selected_shapes().map(|(_, shape)| shape).collect();
        let has_lines = shapes.iter().any(|shape| shape.kind() == ShapeKind::Line);
        Refusal::unless_selected(has_lines, "the lines of two paths and of a shape")?;
        let Self { longest, changes, curve, centre, crease, turn, widened, inverted } = *self;
        let sweep = mesh::Sweep { longest, changes, curve, centre, turn, widened, inverted };
        let made = swept(shapes, &sweep).map_err(|why| Refusal::Impossible(why.into()))?;

        let across = made.places.into_iter().filter(|(bend, _)| *bend > crease.to_f64()).flat_map(|(_, shape)| shape);
        let edges = made.edges.into_iter().chain(across).map(|ends| Shape::line(Colour::EDGE, ends.map(exact)));
        let faces = made.faces.into_iter().filter_map(|corners| {
            let corners: Vec<_> = corners.into_iter().map(exact).collect();
            let kind = if corners.len() == 3 { ShapeKind::Triangle } else { ShapeKind::Quad };
            Shape::new(kind, Colour::MAIN, &corners)
        });
        let made: Vec<_> = edges.chain(faces).filter_map(sound).collect();
        let round = |point: Point| rounded_point(point, PLACES);
        // Lines that share a point with the result follow where rounding moves it, so that they still do.
        let points = made.iter().flat_map(Shape::points).copied();
        let shared = points.filter(|point| VertexKey::new(*point) != VertexKey::new(round(*point)));
        let shared = Selection::of_points(shared);
        let followed = Input { selection: &shared, ..*input }
            .grip(true, Tidy::Usual)
            .map_or_else(|_| Vec::new(), |mut grip| grip.changed(false, round, |whole| whole.placement).changes);

        let made: Vec<_> = made.into_iter().filter_map(finished).collect();
        let edges = made.iter().filter(|shape| shape.kind() == ShapeKind::Line).count();
        let mut output = Output::adding(input.place, &made);
        output.edit.changes.splice(..0, followed);
        Ok(output.count(made.len() - edges, "surface", "surfaces").count(edges, "edge", "edges"))
    }
}

fn exact(point: Vector) -> Vector<Decimal> {
    point.map(Decimal::from_f64)
}
