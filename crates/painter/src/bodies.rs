//! The surfaces of solid bodies, which no line of a file has.

use std::collections::HashMap;
use std::sync::Arc;

use ldraw::{Colour, Document, Form, Line, LineId, Meaning, Solid, SolidDetail, compile};
use mesh::Vector;

/// Triangles that belong to a line, each with its colour.
pub type Body = Arc<[(Colour, [Vector<f32>; 3])]>;

/// The bodies of the part that is shown, until something that they are made of changes.
#[derive(Default)]
pub struct Bodies {
    /// The lines they are made of, and how exactly.
    source: (Vec<Arc<Line>>, Option<SolidDetail>),
    /// By the line that puts them somewhere.
    pub by_line: HashMap<LineId, Body>,
}

impl Bodies {
    /// Calculates them again if they aren't those of this document.
    pub fn refresh(&mut self, document: &Document, detail: SolidDetail) {
        let source = (source(document), Some(detail));
        let is_same = |(a, b): (&Arc<Line>, &Arc<Line>)| Arc::ptr_eq(a, b);
        if source.1 == self.source.1
            && source.0.len() == self.source.0.len()
            && source.0.iter().zip(&self.source.0).all(is_same)
        {
            return;
        }
        *self = Self { source, by_line: bodies(document, detail) };
    }
}

/// All lines on which the solid bodies of a file depend.
fn source(document: &Document) -> Vec<Arc<Line>> {
    let solids = || document.lines().filter(|line| matches!(line.meaning(), Meaning::Solid(_)));
    let takes_others = |line: &Arc<Line>| match line.meaning() {
        Meaning::Solid(solid) => matches!(**solid, Solid::Body { form: Form::Mesh | Form::Extrusion, .. }),
        _ => false,
    };
    if solids().any(takes_others) { document.lines().cloned().collect() } else { solids().cloned().collect() }
}

/// What the bodies that a file shows look like.
pub fn bodies(document: &Document, detail: SolidDetail) -> HashMap<LineId, Body> {
    let mut found: HashMap<LineId, Vec<_>> = HashMap::new();
    for body in compile(document, detail) {
        for (corners, origin) in body.triangles() {
            found.entry(origin.line).or_default().push((origin.colour, corners.map(Vector::to)));
        }
    }
    found.into_iter().map(|(line, triangles)| (line, triangles.into())).collect()
}
