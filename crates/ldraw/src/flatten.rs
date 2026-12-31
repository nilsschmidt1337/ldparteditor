use std::collections::BTreeSet;
use std::sync::Arc;

use decimal::Decimal;
use mesh::Placement;

use crate::library::{FileKey, Found, Library};
use crate::meaning::{Reference, Shape, ShapeKind, is_in_reach};
use crate::outline::{Audience, Drawn, Item, Outline};
use crate::{Colour, Document, LineId};

/// References inside references are followed this deep.
pub const DEEPEST: usize = 16;

/// A shape of a part or of one of its files, put where it is seen.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    /// The line of the part that draws it: its own line, or the reference it comes with.
    pub line: LineId,
    /// If it comes with a reference: which one of the shapes behind that reference it is, counted from 0.
    pub inside: Option<u32>,
    /// The shape in the coordinates of the part. The main colour is replaced by the one of the reference.
    pub shape: Shape,
    /// Whether corners go clockwise around the front. Nothing if that is not known.
    pub clockwise: Option<bool>,
    /// Whether the back may be left out.
    pub clipped: bool,
}

/// A part with the content of all its files.
#[derive(Clone, Debug, Default)]
pub struct Flattened {
    /// All shapes, in the order of the lines.
    pub shapes: Vec<Placed>,
    /// Files whose content has to be loaded first. What they draw is missing.
    pub not_loaded: BTreeSet<FileKey>,
}

/// Puts everything a part draws into one list, as seen by programs that don't show pictures on surfaces.
///
/// `file` is where the part itself is in the library, so that it can't draw itself.
pub fn flatten(document: &Document, file: Option<&FileKey>, library: &Library) -> Flattened {
    flatten_lines(document, file, library, &|_| true)
}

/// Like [`flatten`], but only for some lines.
pub fn flatten_lines(
    document: &Document,
    file: Option<&FileKey>,
    library: &Library,
    wanted: &dyn Fn(LineId) -> bool,
) -> Flattened {
    let mut result = Flattened::default();
    let mut path = file.iter().map(|file| file.path.clone()).collect();
    let outline = Outline::new(document);
    walk(
        document,
        &mut outline.items.iter().filter(|item| wanted(item.line)),
        library,
        &Context::OUTERMOST,
        None,
        &mut path,
        &mut result,
    );
    result
}

/// What the references above a file say about it.
pub(crate) struct Context {
    pub placement: Placement<Decimal>,
    pub colour: Colour,
    /// Whether what goes around clockwise in the file goes around the other way here.
    pub inverted: bool,
    pub clipped: bool,
}

impl Context {
    /// Nothing is above the part itself.
    pub const OUTERMOST: Self =
        Self { placement: Placement::IDENTITY, colour: Colour::MAIN, inverted: false, clipped: true };

    pub fn below(&self, reference: &Reference, inverted: bool, clipped: bool) -> Self {
        Self {
            placement: self.placement * reference.placement,
            colour: self.colour_of(reference.colour),
            inverted: self.inverted ^ inverted ^ reference.placement.matrix.determinant().is_negative(),
            clipped: self.clipped && clipped,
        }
    }

    pub fn colour_of(&self, colour: Colour) -> Colour {
        if colour == Colour::MAIN { self.colour } else { colour }
    }
}

fn walk(
    document: &Document,
    items: &mut dyn Iterator<Item = &Item>,
    library: &Library,
    context: &Context,
    source: Option<(LineId, usize)>,
    path: &mut Vec<Arc<str>>,
    result: &mut Flattened,
) {
    for item in items {
        if item.audience == Audience::WithTextures {
            continue;
        }
        // The first line on the way here, and how many shapes there were before it.
        let (line, start) = source.unwrap_or((item.line, result.shapes.len()));
        match document.line_at(item.position).and_then(|line| Drawn::of(line.meaning())) {
            Some(Drawn::Shape(shape)) => {
                // Measuring lines only show in the file they are in.
                if source.is_some() && matches!(shape.kind(), ShapeKind::Distance | ShapeKind::Protractor) {
                    continue;
                }
                let mut placed = shape.clone();
                if source.is_some() {
                    placed = placed.map(|point| context.placement * point);
                    placed.colour = context.colour_of(placed.colour);
                }
                result.shapes.push(Placed {
                    line,
                    inside: source.map(|_| (result.shapes.len() - start) as u32),
                    shape: placed,
                    clockwise: item.clockwise.map(|clockwise| clockwise ^ context.inverted),
                    clipped: item.clipped && context.clipped,
                });
            }
            Some(Drawn::Reference(reference)) if path.len() < DEEPEST => match library.find(&reference.name) {
                Found::Here(file, definition) if !path.contains(&file.path) => {
                    let below = context.below(reference, item.inverted.is_some(), item.clipped);
                    if !is_in_reach(&below.placement) {
                        continue;
                    }
                    path.push(file.path);
                    let items = &mut definition.outline().items.iter();
                    walk(definition.document(), items, library, &below, Some((line, start)), path, result);
                    path.pop();
                }
                Found::NotLoaded(file) => {
                    result.not_loaded.insert(file);
                }
                _ => {}
            },
            _ => {}
        }
    }
}
