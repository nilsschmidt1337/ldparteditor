use ldraw::{Meaning, Outline, Quad, Shape, ShapeKind, is_line};

use crate::adding::uncrossed;
use crate::draft::{Draft, Extent, ShapeId};
use crate::rectangles::RECTANGLES;
use crate::settings::{Kind, settings};
use crate::tool::{Input, Operation, Output, Refusal, Select};

settings! {
    /// Splits every quad into two triangles.
    pub struct SplitTriangles {
        quads: bool = true, "Split quads", Kind::Switch, "";
        primitives: bool = false, "Take rect primitives apart", Kind::Switch,
            "rect.dat and its variants are replaced by the quad and the lines in them.";
        scope: Extent = Extent::Selection, "Work on", Extent::KIND, "";
    }
}

/// The two triangles of a quad, side by side even if it is crossed or has a dent. A quad that is only a line has none.
fn halves(quad: &Shape) -> Option<[Shape; 2]> {
    let corners = <[_; 4]>::try_from(quad.points()).ok().filter(|_| quad.kind() == ShapeKind::Quad)?;
    let mut outline = uncrossed(corners);
    // The line from the dent to the opposite corner is inside.
    let dent = Quad::new(&outline).inward_corner().unwrap_or_default();
    outline.rotate_left(dent % 2);
    let [a, b, c, d] = outline;
    (!is_line(&corners)).then(|| [[a, b, c], [c, d, a]].map(|corners| Shape::triangle(quad.colour, corners)))
}

/// Splits those of these surfaces that are quads. Tells what there is then.
pub(crate) fn split_quads(draft: &mut Draft, faces: Vec<ShapeId>) -> Vec<ShapeId> {
    let split = |id| match draft.get(id).and_then(|piece| halves(&piece.shape)) {
        Some(halves) => draft.swap(id, halves),
        None => vec![id],
    };
    faces.into_iter().flat_map(split).collect()
}

impl Operation for SplitTriangles {
    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let mut draft = Draft::new(input);
        let mut primitives = 0;
        if self.primitives {
            let is_wanted = |line| self.scope == Extent::Part || input.selection.lines.contains(&line);
            let is_rectangle = |line| match input.document.line(line).map(|line| line.meaning()) {
                Some(Meaning::Reference(reference)) => {
                    RECTANGLES.iter().any(|(name, _)| reference.name.trim().eq_ignore_ascii_case(name))
                }
                _ => false,
            };
            let items = Outline::new(input.document).items.into_iter();
            let wanted = items.filter(|item| is_wanted(item.line) && is_rectangle(item.line));
            let files = wanted.map(|item| (item.line, item.clockwise)).collect();
            primitives = draft.take_apart(&files);
        }
        let faces = self.scope.shapes(&draft, |piece| self.quads && piece.is_face());
        let before = faces.len();
        let quads = split_quads(&mut draft, faces).len() - before;
        let is_enough = quads + primitives > 0 || self.scope == Extent::Part;
        Refusal::unless_selected(is_enough, if self.quads { "quads" } else { "rect primitives" })?;
        let output = draft.finish(Select::Added).count(quads, "quad split", "quads split");
        Ok(output.count(primitives, "rect primitive taken apart", "rect primitives taken apart"))
    }
}
