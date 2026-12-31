use std::collections::{BTreeMap, BTreeSet};

use ldraw::{Document, Drawn, Line, LineId, Meaning, ShapeKind};

/// What a part is made of. [`Part::contents`](crate::Part::contents) keeps it up to date, so that everything that shows
/// some of it doesn't go through the lines of a large part.
#[derive(Clone, Debug, Default)]
pub struct Contents {
    /// How many lines there are of each of [`KINDS`].
    kinds: [usize; KINDS.len()],
    /// How often other files are used, by the names in the lines. Capital letters make no difference.
    pub files: BTreeMap<String, usize>,
    /// The lines that measure something.
    pub(crate) measures: BTreeSet<LineId>,
}

/// What a line can draw, those with the most work in them first.
const KINDS: [&str; 9] = [
    shape_name(ShapeKind::Quad),
    shape_name(ShapeKind::Triangle),
    shape_name(ShapeKind::Line),
    shape_name(ShapeKind::Conditional),
    SUBPART,
    SOLID,
    shape_name(ShapeKind::Vertex),
    shape_name(ShapeKind::Distance),
    shape_name(ShapeKind::Protractor),
];

impl Contents {
    /// The kinds that the part has, with how many lines there are of each.
    pub fn kinds(&self) -> impl Iterator<Item = (&'static str, usize)> {
        KINDS.into_iter().zip(self.kinds).filter(|(_, number)| *number > 0)
    }

    /// Follows a part from what it was to what it is now.
    pub(crate) fn follow(&mut self, before: &Document, now: &Document) {
        let (old, new) = now.changed_span(before);
        for line in old.filter_map(|at| before.line_at(at)) {
            self.count(line, false);
        }
        for line in new.filter_map(|at| now.line_at(at)) {
            self.count(line, true);
        }
        self.files.retain(|_, number| *number > 0);
    }

    fn count(&mut self, line: &Line, comes: bool) {
        let change = |number: &mut usize| if comes { *number += 1 } else { *number -= 1 };
        let Some(drawn) = Drawn::of(line.meaning()) else { return };
        let name = match drawn {
            Drawn::Reference(reference) => {
                change(self.files.entry(reference.name.to_lowercase()).or_default());
                SUBPART
            }
            Drawn::Solid { .. } => SOLID,
            Drawn::Shape(shape) => {
                if matches!(shape.kind(), ShapeKind::Distance | ShapeKind::Protractor) {
                    if comes {
                        self.measures.insert(line.id())
                    } else {
                        self.measures.remove(&line.id())
                    };
                }
                shape_name(shape.kind())
            }
        };
        let kinds = KINDS.iter().zip(&mut self.kinds);
        kinds.filter(|(kind, _)| **kind == name).for_each(|(_, number)| change(number));
    }
}

const SUBPART: &str = "Subpart";
const SOLID: &str = "Solid";

const fn shape_name(kind: ShapeKind) -> &'static str {
    match kind {
        ShapeKind::Line => "Line",
        ShapeKind::Triangle => "Triangle",
        ShapeKind::Quad => "Quad",
        ShapeKind::Conditional => "Conditional line",
        ShapeKind::Vertex => "Point",
        ShapeKind::Distance => "Distance",
        ShapeKind::Protractor => "Angle",
    }
}

/// What a line of a part is called.
pub fn kind_name(meaning: &Meaning) -> &'static str {
    match (Drawn::of(meaning), meaning) {
        (Some(Drawn::Shape(shape)), _) => shape_name(shape.kind()),
        (Some(Drawn::Reference(_)), _) => SUBPART,
        (Some(Drawn::Solid { .. }), _) => SOLID,
        (None, Meaning::Backdrop(_)) => "Picture",
        _ => "Text",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_counted_by_what_they_draw_also_behind_pictures() {
        let count = |texts: &[&str]| {
            let mut contents = Contents::default();
            let documents: Vec<_> = texts.iter().map(|text| Document::parse(text)).collect();
            let mut before = Document::default();
            for now in documents {
                contents.follow(&before, &now);
                before = now;
            }
            (
                contents.kinds().collect::<Vec<_>>(),
                contents.files.into_iter().collect::<Vec<_>>(),
                contents.measures.len(),
            )
        };
        let text = "0 Name\n2 24 0 0 0 1 0 0\n0 !: 4 16 0 0 0 1 0 0 1 1 0 0 1 0\n4 16 0 0 0 1 0 0 1 1 0 0 1 0\n\
                    1 16 0 0 0 1 0 0 0 1 0 0 0 1 b.dat\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 a.dat\n1 7 0 0 0 1 0 0 0 1 0 0 0 1 B.dat";
        let wanted =
            (vec![("Quad", 2), ("Line", 1), ("Subpart", 3)], vec![("a.dat".into(), 1), ("b.dat".into(), 2)], 0);
        assert_eq!(count(&[text]), wanted);
        assert_eq!(count(&["1 16 0 0 0 1 0 0 0 1 0 0 0 1 c.dat\n0 !LPE DISTANCE 0 0 0 0 1 0 0", text]), wanted);
    }
}
