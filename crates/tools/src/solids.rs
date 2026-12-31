use std::collections::HashMap;

use decimal::{Decimal, Tidy};
use ldraw::{Change, Compiled, Edit, LineId, Meaning, Place, Shape, Solid, SolidDetail, compile};
use mesh::Vector;

use crate::settings::{choice, settings};
use crate::tool::{Input, Operation, Output, Refusal, Select};

choice! {
    /// Which bodies are written as triangles.
    pub enum Bodies {
        All = "all", "All";
        /// Those that something selected is a part of.
        Selected = "selected", "Selected";
    }
}

settings! {
    /// Writes solid bodies as triangles, in the place of the lines that show them.
    pub struct CombineSolids {
        bodies: Bodies = Bodies::All, "Bodies", Bodies::KIND, "";
    }
}

impl Operation for CombineSolids {
    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let is_shown =
            |meaning: &Meaning| matches!(meaning, Meaning::Solid(solid) if matches!(**solid, Solid::Compile(_)));
        let mut shown: Vec<_> = input.document.lines().filter(|line| is_shown(line.meaning())).collect();
        Refusal::unless(!shown.is_empty(), "The part has no line that shows a solid body")?;
        let bodies = compile(input.document, SolidDetail::Full);
        let bodies: HashMap<LineId, Compiled> = bodies.into_iter().map(|body| (body.line, body)).collect();
        if self.bodies == Bodies::Selected {
            let is_selected = |line| input.selection.lines.contains(&line);
            shown.retain(|line| {
                let mut body = bodies.get(&line.id()).into_iter().flat_map(Compiled::triangles);
                is_selected(line.id()) || body.any(|(_, origin)| is_selected(origin.line))
            });
            Refusal::unless_selected(!shown.is_empty(), "a solid body")?;
        }
        let (mut changes, mut triangles, mut unknown) = (Vec::new(), 0, 0);
        for line in shown {
            let Some(body) = bodies.get(&line.id()) else {
                unknown += 1;
                continue;
            };
            let shapes = body.reduced().into_iter().map(|(corners, colour)| (corners.map(written), colour));
            // Bodies may be thinner than other shapes in a part, so only what is nothing at all goes.
            let shapes = shapes.filter(|([a, b, c], _)| (*b - *a).cross(*c - *a) != Vector::ZERO);
            let mut texts: Vec<_> =
                shapes.map(|(corners, colour)| Shape::triangle(colour, corners).to_string()).collect();
            triangles += texts.len();
            texts.push(format!("0 // Inlined end: {}", line.text()));
            changes.push(Change::Replace(line.id(), format!("0 // Inlined: {}", line.text())));
            changes.push(Change::Insert(Place::After(line.id()), texts));
        }
        let output = Output::new(Edit { changes }, Select::Added).count(triangles, "triangle", "triangles");
        Ok(output.count(unknown, "line without a body", "lines without a body"))
    }
}

/// A calculated point as it stands in the file: the shortest numbers that mean the same 32-bit floats.
fn written(point: Vector) -> Vector<Decimal> {
    point.map(|value| (value as f32).to_string().parse::<Decimal>().unwrap_or_default().tidy(Tidy::Usual))
}
