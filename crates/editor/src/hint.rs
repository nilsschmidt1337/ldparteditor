//! Showing what a press would select before it happens.

use std::collections::BTreeMap;

use ldraw::{Drawn, LineId, ShapeKind};
use mesh::{Bounds, Placement, Vector};
use tools::Selection;
use viewport::Frame;

use crate::{Editor, PartId, Role, Sketch};

/// Outlines of what a press would select.
#[derive(Clone, Debug, PartialEq)]
pub struct Hint {
    /// What that is.
    pub picked: Selection,
    /// Lines through some points of the part, or single points.
    outlines: Vec<Vec<Vector>>,
}

/// More outlines than this only hide the part.
const MOST: usize = 64;

impl Hint {
    /// Shapes of one of the open parts are shown by their lines, and used files by a box around them.
    pub fn new(editor: &Editor, part: PartId, picked: Selection) -> Self {
        let mut outlines: Vec<_> = picked.points.values().map(|point| vec![point.real()]).collect();
        if let Some(part) = editor.get(part) {
            let mut boxes: BTreeMap<LineId, Vec<Vector>> = BTreeMap::new();
            for placed in editor.flattened(part, &picked.touched().collect()) {
                let points = placed.shape.points().iter().map(|point| point.real());
                if placed.inside.is_some() && picked.lines.contains(&placed.line) {
                    boxes.entry(placed.line).or_default().extend(points);
                } else if picked.holds(&placed) {
                    outlines.push(outline(placed.shape.kind(), points.collect()));
                }
            }
            for (line, points) in boxes {
                let placement = part.document().line(line).and_then(|line| Drawn::of(line.meaning())?.placement());
                outlines.extend(around(&placement.map_or(Placement::IDENTITY, |placement| placement.to()), &points));
            }
        }
        outlines.truncate(MOST);
        Self { picked, outlines }
    }

    /// The outlines in a view.
    pub fn sketches(&self, frame: &Frame) -> Vec<Sketch> {
        let sketch = |points: &Vec<Vector>| match points[..] {
            [point] => Sketch::dot(frame.place(point), 5.0, Role::Held),
            _ => Sketch::line(points.iter().map(|point| frame.place(*point)).collect(), 2.0, Role::Held),
        };
        self.outlines.iter().map(sketch).collect()
    }
}

/// What stands for a shape. Surfaces are closed.
fn outline(kind: ShapeKind, mut points: Vec<Vector>) -> Vec<Vector> {
    if kind == ShapeKind::Conditional {
        points.truncate(2);
    } else if kind.is_face() {
        points.extend(points.first().copied());
    }
    points
}

/// The edges of the box around some points, along the axes of a placement.
fn around(placement: &Placement, points: &[Vector]) -> Vec<Vec<Vector>> {
    let (to, from) = placement.inverse().map_or((Placement::IDENTITY, Placement::IDENTITY), |back| (*placement, back));
    let bounds = Bounds::around(points.iter().map(|point| from * *point));
    let edges = bounds.into_iter().flat_map(Bounds::edges);
    edges.map(|edge| edge.map(|corner| to * corner).to_vec()).collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "a test may stop")]
mod tests {
    use ldraw::Document;

    use super::*;

    #[test]
    fn a_shape_is_shown_by_its_lines() {
        let mut editor = Editor::default();
        let document = Document::read(b"3 16 0 0 0 10 0 0 10 10 0\n5 24 0 0 0 1 0 0 2 0 0 3 0 0");
        let all = Selection::of_lines(document.lines().map(|line| line.id()));
        let part = editor.open("a.dat", None, document);
        editor.open("b.dat", None, Document::default());
        let hint = Hint::new(&editor, part, all);
        assert_eq!(hint.outlines.iter().map(Vec::len).collect::<Vec<_>>(), [4, 2]);
    }

    #[test]
    fn a_box_follows_the_axes_of_its_file() {
        let turned = Placement { matrix: mesh::Matrix::rotation(Vector([0.0, 0.0, 1.0]), 45.0), offset: Vector::ZERO };
        let corners = [[0.0; 3], [2.0, 0.0, 0.0], [2.0, 1.0, 0.0]].map(|point| turned * Vector(point));
        let edges = around(&turned, &corners);
        assert_eq!(edges.len(), 12);
        let longest = edges.iter().map(|edge| (edge[0] - edge[1]).length()).fold(0.0, f64::max);
        assert!((longest - 2.0).abs() < 1e-9, "{longest}");
    }
}
