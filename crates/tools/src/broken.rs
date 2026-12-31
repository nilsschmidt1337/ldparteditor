use ldraw::{Fault, Line, Meaning};

use crate::draft::Draft;
use crate::settings::settings;
use crate::tool::{Input, Operation, Output, Refusal, Select};

settings! {
    /// Removes shapes that are only a point or a line, and makes triangles of quads with a corner that isn't one.
    pub struct RemoveBroken {}
}

impl Operation for RemoveBroken {
    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let mut draft = Draft::new(input);
        // A line that was written with both ends at the same point isn't even read as a shape.
        let is_point = |line: &&_| matches!(Line::meaning(line), Meaning::Faulty(Fault::SameEnds));
        let points = input.document.lines().map(AsRef::as_ref).filter(is_point);
        points.for_each(|line| draft.remove_point(line.id()));
        let mended = draft.clean_all();
        Ok(draft.finish(Select::Same).count(mended, "shape mended", "shapes mended"))
    }
}
