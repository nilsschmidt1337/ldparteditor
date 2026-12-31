use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use mesh::{Matrix, Placement, Vector};

use crate::library::{Definition, FileKey, Found, Library};
use crate::outline::{Audience, Drawn, Item};

/// Points closer to a plane than this lie in it.
const FLAT: f64 = 0.001;

/// Files in more files than this count as part of themselves.
const DEEPEST: usize = 200;

/// Files that are used in more different places than this don't count as flat.
const MOST_PLACES: usize = 10_000;

/// What matters to the lines that refer to a file.
#[derive(Clone, Debug)]
pub(crate) struct Facts {
    /// Along which axes it has no size. All three mean that it draws nothing.
    pub flat: [bool; 3],
    /// Whether it only says where its content is now.
    pub moved: bool,
    /// Whether it, or a file in it, is part of itself or of the part that is checked.
    pub circular: bool,
    /// A file that it, or a file in it, needs and nobody has.
    pub lacks: Option<Arc<str>>,
}

/// What is known about files, so that each is looked at once.
#[derive(Clone, Debug, Default)]
pub(crate) struct KnownFiles(HashMap<FileKey, Facts>);

impl KnownFiles {
    /// Looks at the file that a reference names, if it is there. `path` has the files that are open already, from the
    /// part inwards.
    pub fn facts(&mut self, name: &str, library: &Library, path: &mut Vec<FileKey>) -> Option<Facts> {
        let Found::Here(file, definition) = library.find(name) else { return None };
        let circular = path.len() > DEEPEST || path.contains(&file);
        let mut facts = Facts { flat: [true; 3], moved: false, circular, lacks: None };
        if facts.circular {
            return Some(facts);
        }
        if let Some(known) = self.0.get(&file) {
            return Some(known.clone());
        }
        facts.moved = is_moved(&definition);
        path.push(file.clone());
        let names = drawn(&definition).filter_map(|(_, drawn)| match drawn {
            Drawn::Reference(reference) => Some(&*reference.name),
            Drawn::Shape(_) | Drawn::Solid { .. } => None,
        });
        let names: BTreeSet<&str> = names.collect();
        for name in names {
            if let Some(inner) = self.facts(name, library, path) {
                facts.circular |= inner.circular;
                facts.lacks = facts.lacks.or(inner.lacks);
            } else if matches!(library.find(name), Found::Missing) {
                facts.lacks = Some(name.into());
            }
        }
        path.pop();
        if !facts.circular {
            facts.flat = [0, 1, 2].map(|axis| is_flat(&definition, library, axis));
        }
        self.0.insert(file, facts.clone());
        Some(facts)
    }
}

/// Whether the first line only says where the content is now.
pub(crate) fn is_moved(definition: &Definition) -> bool {
    definition.document().line_at(0).is_some_and(|line| line.text().trim_start().starts_with("0 ~Moved to"))
}

/// Everything that a file draws itself.
fn drawn(definition: &Definition) -> impl Iterator<Item = (&Item, Drawn<'_>)> {
    let items = definition.outline().items.iter();
    items.filter_map(|item| Some((item, Drawn::of(definition.document().line_at(item.position)?.meaning())?)))
}

/// Whether all points of a file have 0 on an axis.
fn is_flat(definition: &Arc<Definition>, library: &Library, axis: usize) -> bool {
    // On this axis a point stands where `row * point + offset` is. Files that are used there again are known.
    let mut open = vec![(definition.clone(), Matrix::<f64>::IDENTITY[axis], 0.0)];
    let mut known = HashSet::new();
    while let Some((definition, row, offset)) = open.pop() {
        for (item, drawn) in drawn(&definition) {
            match drawn {
                _ if item.audience == Audience::WithTextures => {}
                Drawn::Shape(shape) => {
                    if !shape.points().iter().all(|point| (row.dot(point.real()) + offset).abs() <= FLAT) {
                        return false;
                    }
                }
                Drawn::Solid { .. } => return false,
                Drawn::Reference(reference) => {
                    let Found::Here(file, inner) = library.find(&reference.name) else { continue };
                    let Placement { matrix, offset: place } = reference.placement.to();
                    let (row, offset) =
                        (Vector(matrix.columns().map(|column| row.dot(column))), row.dot(place) + offset);
                    if known.insert((file, row.0.map(f64::to_bits), offset.to_bits())) {
                        open.push((inner, row, offset));
                    }
                }
            }
        }
        if known.len() > MOST_PLACES {
            return false;
        }
    }
    true
}
