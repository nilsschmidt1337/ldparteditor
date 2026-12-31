use std::collections::BTreeSet;
use std::sync::Arc;

use decimal::Decimal;
use mesh::Placement;

use crate::flatten::{Context, DEEPEST};
use crate::library::Found;
use crate::meaning::{Meaning, Reference, ShapeKind, tidy};
use crate::outline::{Audience, Drawn, Item, Outline};
use crate::parse;
use crate::solid::{Form, Solid};
use crate::texture::{BLOCK_END, TextureLine, beginning_block};
use crate::words::with_words;
use crate::{Change, Colour, Definition, Document, Edit, FileKey, Library, LineId};

/// How the content of a file replaces a reference to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Inlining {
    /// Between two remarks that name the file, with the remarks of the file.
    WithRemarks,
    /// Only what is drawn.
    Plain,
    /// Only what is drawn, and the files in the file too, down to the last.
    Deep,
    /// Between commands that keep the reference, so that [`restore`](crate::restore) can bring it back and
    /// [`spread`](crate::spread) can bring changes into the file.
    Linked,
}

/// Begins the block of a linked file, in front of the reference.
pub(crate) const LINK: &str = "0 !LPE INLINE ";
/// Ends it.
pub(crate) const LINK_END: &str = "0 !LPE INLINE_END";
pub(crate) const INVERSION: &str = "0 BFC INVERTNEXT";
/// Stands in front of what counts for something else than it does here: lines of the file about the file, and what was
/// only for the reference.
pub(crate) const ASIDE: &str = "0 // ";
/// Ends the name of a body that only has another colour than the one with the rest of the name.
pub(crate) const COLOURED: &str = "-coloured";

/// The Edit that puts the content of files where some lines refer to them. It looks the same afterwards. References to
/// files that are missing or not loaded stay.
pub fn inline(
    document: &Document,
    file: Option<&FileKey>,
    library: &Library,
    lines: &BTreeSet<LineId>,
    how: Inlining,
) -> Edit {
    let mut writer = Writer::new(library, how, free_number(document));
    writer.path.extend(file.map(|file| file.path.clone()));
    let mut edit = Edit::default();
    let outline = Outline::new(document);
    for item in outline.items.iter().filter(|item| lines.contains(&item.line)) {
        let Some(line) = document.line_at(item.position) else { continue };
        let Meaning::Reference(reference) = line.meaning() else { continue };
        let Some(definition) = writer.enter(reference) else { continue };
        let outside = Outside::of(item, reference);
        let link = line.text().split_ascii_whitespace().collect::<Vec<_>>().join(" ");
        let around = match how {
            Inlining::WithRemarks => {
                Some([format!("0 // Inlined: {link}"), format!("0 // Inlined end: {}", reference.name)])
            }
            Inlining::Linked => Some([format!("{LINK}{link}"), LINK_END.to_owned()]),
            Inlining::Plain | Inlining::Deep => None,
        };
        let (start, end) = around.map(|[start, end]| (start, end)).unzip();
        writer.texts.extend(start);
        // What was only for the reference has done its work, and a picture for one line is now for a block of them.
        let mut has_block = false;
        for before in document.statements_for(item.line) {
            if let Meaning::Texture(command) = before.meaning() {
                let TextureLine::Next(projection) = &**command else { continue };
                // Inside a block, only the picture of the block counts.
                if item.texture.is_none_or(|at| *outline.textures[at] != *projection) {
                    continue;
                }
                has_block = true;
                writer.push(beginning_block(before.text()));
            }
            edit.changes.push(match how {
                Inlining::Linked => Change::Replace(before.id(), format!("{ASIDE}{}", before.text().trim())),
                _ => Change::Remove(before.id()),
            });
        }
        writer.content(&definition, &outside);
        writer.texts.extend(has_block.then(|| BLOCK_END.to_owned()));
        writer.texts.extend(end);
        let texts = std::mem::take(&mut writer.texts);
        let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
        edit.changes.extend(document.splice(item.position..item.position + 1, &texts).changes);
    }
    edit
}

/// A number that no name of a solid in the part ends with.
fn free_number(document: &Document) -> usize {
    let names = document.lines().filter_map(|line| match line.meaning() {
        Meaning::Solid(solid) => solid.name().and_then(|name| name.rsplit_once('-')?.1.parse::<usize>().ok()),
        _ => None,
    });
    names.max().map_or(1, |number| number.saturating_add(1))
}

/// What the part says about the place where a file goes.
pub(crate) struct Outside {
    pub context: Context,
    /// Whether a line turns the file inside out. A mirroring matrix doesn't count.
    pub is_inverted: bool,
    /// Which way corners go around the front there.
    clockwise: Option<bool>,
    has_texture: bool,
}

impl Outside {
    /// Where a reference in a part puts its file.
    pub fn of(item: &Item, reference: &Reference) -> Self {
        Self {
            context: Context::OUTERMOST.below(reference, item.inverted.is_some(), item.clipped),
            is_inverted: item.inverted.is_some(),
            clockwise: item.clockwise,
            has_texture: item.texture.is_some(),
        }
    }
}

pub(crate) struct Writer<'a> {
    library: &'a Library,
    how: Inlining,
    /// Marks the solids of the next file.
    free: usize,
    path: Vec<Arc<str>>,
    /// What is written so far.
    pub texts: Vec<String>,
    /// The position of the line in the outermost file that each of the texts says. Those without one only keep it
    /// looking the same.
    pub origins: Vec<Option<usize>>,
    origin: Option<usize>,
    /// Whether the back of what comes next may be left out.
    is_clipped: bool,
}

impl<'a> Writer<'a> {
    /// Marks the solids of the next file with a number that must be free.
    pub fn new(library: &'a Library, how: Inlining, free: usize) -> Self {
        let (path, texts, origins) = <_>::default();
        Self { library, how, free, path, texts, origins, origin: None, is_clipped: true }
    }

    fn push(&mut self, text: String) {
        self.texts.push(text);
        self.origins.push(self.origin);
    }

    /// Finds a file to inline, for [`Self::write`].
    pub fn enter(&mut self, reference: &Reference) -> Option<Arc<Definition>> {
        let Found::Here(file, definition) = self.library.find(&reference.name) else { return None };
        if self.path.contains(&file.path) || self.path.len() >= DEEPEST {
            return None;
        }
        self.path.push(file.path);
        Some(definition)
    }

    /// Writes the lines of a file that was entered for a line of the part.
    pub fn content(&mut self, definition: &Definition, outside: &Outside) {
        self.is_clipped = outside.context.clipped;
        self.write(definition, outside);
    }

    /// Writes the lines of a file that was entered as they are seen from outside, and leaves it.
    fn write(&mut self, definition: &Definition, outside: &Outside) {
        let mut items = definition.outline().items.iter().peekable();
        let with_remarks = matches!(self.how, Inlining::WithRemarks | Inlining::Linked);
        let number = self.free;
        self.free += 1;
        for (position, line) in definition.document().lines().enumerate() {
            self.origin = Some(position);
            let item = items.next_if(|item| item.position == position);
            match line.meaning() {
                Meaning::Solid(solid) => self.solid(solid, number, outside),
                meaning if let Some(item) = item => self.draw(meaning, item, outside),
                Meaning::Texture(_) | Meaning::Step if outside.has_texture => {}
                Meaning::Texture(command) => self.push(moved_texture(command, line.text(), &outside.context.placement)),
                Meaning::Step | Meaning::PictureData(_) | Meaning::Textured(_) => {
                    self.push(line.text().to_owned());
                }
                Meaning::Blank if with_remarks => self.push(String::new()),
                Meaning::Comment | Meaning::Facing(_) | Meaning::Faulty(_) if with_remarks => {
                    let words = line.text().trim();
                    let is_remark = words.split_ascii_whitespace().nth(1) == Some("//");
                    self.push(if is_remark { words.to_owned() } else { format!("{ASIDE}{words}") });
                }
                // Values stand for constants already, and pictures to draw over don't belong to the content.
                _ => {}
            }
        }
        self.origin = None;
        self.clip(outside.context.clipped, outside);
        self.path.pop();
    }

    /// Says whether backs may be left out from here on, if that is new and matters.
    fn clip(&mut self, is_clipped: bool, outside: &Outside) {
        if outside.clockwise.is_some() && self.is_clipped != is_clipped {
            self.is_clipped = is_clipped;
            let origin = self.origin.take();
            self.push(if is_clipped { "0 BFC CLIP" } else { "0 BFC NOCLIP" }.to_owned());
            self.origin = origin;
        }
    }

    fn draw(&mut self, meaning: &Meaning, item: &Item, outside: &Outside) {
        let is_textured = matches!(meaning, Meaning::Textured(_));
        if is_textured && outside.has_texture {
            return;
        }
        // Lines for programs with pictures say so.
        let prefix = if is_textured && item.audience == Audience::WithTextures { "0 !: " } else { "" };
        let context = &outside.context;
        match Drawn::of(meaning) {
            Some(Drawn::Shape(shape)) if !matches!(shape.kind(), ShapeKind::Distance | ShapeKind::Protractor) => {
                let mut moved = shape.clone().map(|point| (context.placement * point).map(tidy));
                moved.colour = context.colour_of(shape.colour);
                if shape.kind().is_face() {
                    self.clip(item.clipped && item.clockwise.is_some() && context.clipped, outside);
                    let is_clockwise = item.clockwise.map(|clockwise| clockwise ^ context.inverted);
                    if is_clockwise.is_some_and(|is| is != outside.clockwise.unwrap_or_default()) {
                        moved = moved.flipped();
                    }
                }
                self.push(format!("{prefix}{moved}"));
            }
            Some(Drawn::Reference(reference)) => {
                self.clip(item.clipped && context.clipped, outside);
                let is_inverted = outside.is_inverted ^ item.inverted.is_some();
                if self.how == Inlining::Deep
                    && !is_textured
                    && let Some(definition) = self.enter(reference)
                {
                    let inside = Outside {
                        context: context.below(reference, item.inverted.is_some(), item.clipped),
                        is_inverted,
                        clockwise: outside.clockwise,
                        has_texture: outside.has_texture || item.texture.is_some(),
                    };
                    return self.write(&definition, &inside);
                }
                if is_inverted {
                    self.push(INVERSION.to_owned());
                }
                let mut placement = context.placement * reference.placement;
                placement.offset = placement.offset.map(tidy);
                let colour = context.colour_of(reference.colour);
                let reference = Reference { colour, placement, name: reference.name.clone() };
                self.push(format!("{prefix}{reference}"));
            }
            _ => {}
        }
    }

    /// Bodies get names of their own, and their place.
    fn solid(&mut self, solid: &Solid, number: usize, outside: &Outside) {
        let place = outside.context.placement;
        let mut solid = solid.clone();
        names(&mut solid).into_iter().for_each(|name| name.push_str(&format!("-{number}")));
        match &mut solid {
            // The lines that these are made of are moved themselves.
            Solid::Body { form, placement, .. } if !matches!(form, Form::Mesh | Form::Extrusion) => {
                *placement = place * *placement;
            }
            // Around something that is placed already.
            Solid::Body { placement, .. } | Solid::Copy { placement, .. } => {
                *placement = place.inverse().map_or(*placement, |back| place * *placement * back);
            }
            Solid::Compile(name) if outside.context.colour != Colour::MAIN => {
                let coloured = format!("{name}{COLOURED}");
                let copy = Solid::Copy {
                    source: std::mem::replace(name, coloured.clone()),
                    name: coloured,
                    colour: Some(outside.context.colour),
                    placement: Placement::IDENTITY,
                };
                self.push(copy.to_string());
            }
            _ => {}
        }
        self.push(solid.to_string());
    }
}

/// The names of bodies in a line.
pub(crate) fn names(solid: &mut Solid) -> Vec<&mut String> {
    match solid {
        Solid::Body { name, .. } | Solid::Compile(name) => vec![name],
        Solid::Copy { source, name, .. } => vec![source, name],
        Solid::Combine { sources: [a, b], name, .. } => vec![a, b, name],
        Solid::Setting(_) => Vec::new(),
    }
}

/// A texture command with its three points moved.
pub(crate) fn moved_texture(command: &TextureLine, line: &str, by: &Placement<Decimal>) -> String {
    const POINTS: std::ops::Range<usize> = 4..13;
    let words: Vec<&str> = line.split_ascii_whitespace().collect();
    let points = words.get(POINTS).and_then(|words| parse::points(words, |word| word.parse().ok()));
    let (TextureLine::Start(_) | TextureLine::Next(_), Some(points)) = (command, points) else {
        return line.to_owned();
    };
    let moved = points.into_iter().flat_map(|point| (*by * point).map(tidy).0);
    let moved: Vec<Decimal> = moved.collect();
    with_words(line, |at, _| Some(moved.get(at.checked_sub(POINTS.start)?)?.to_string()))
}
