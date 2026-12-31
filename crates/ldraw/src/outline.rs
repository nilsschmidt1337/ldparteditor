use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use decimal::Decimal;
use mesh::Placement;

use crate::meaning::{Facing, Meaning, Reference, Shape};
use crate::texture::{Projection, TextureLine};
use crate::{Colour, Document, LineId, Solid};

/// What the lines of one file draw, each with what the lines before it say about it.
///
/// It depends on the file alone. What the use of a file adds (place, colour, turning inside out) is the business of
/// [`flatten`](crate::flatten()) and of whoever draws.
#[derive(Clone, Debug, Default)]
pub struct Outline {
    /// Everything that is drawn, in the order of the lines.
    pub items: Vec<Item>,
    /// The pictures on surfaces, named by [`Item::texture`].
    pub textures: Vec<Arc<Projection>>,
    /// Pictures that are part of the file, by name: the text of their lines put together.
    pub pictures: HashMap<Box<str>, String>,
}

/// One thing that is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item {
    /// The position of its line.
    pub position: usize,
    /// The name of its line.
    pub line: LineId,
    /// Whether corners go clockwise around the front. Nothing if the file doesn't say.
    pub clockwise: Option<bool>,
    /// Whether the back may be left out.
    pub clipped: bool,
    /// The line before it that turns this reference inside out, if one does.
    pub inverted: Option<LineId>,
    /// The picture on it.
    pub texture: Option<usize>,
    /// Which programs should draw it.
    pub audience: Audience,
    /// How many steps of the building instructions end before it.
    pub step: usize,
}

/// Which programs a line is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Audience {
    /// All.
    Everyone,
    /// Those that show pictures on surfaces.
    WithTextures,
    /// Those that don't.
    WithoutTextures,
}

/// What a line that draws something is.
#[derive(Clone, Copy, Debug)]
pub enum Drawn<'a> {
    /// A shape.
    Shape(&'a Shape),
    /// Another file.
    Reference(&'a Reference),
    /// A solid body, in the line that puts it somewhere. It is seen if a later line shows it.
    Solid {
        /// The line.
        solid: &'a Solid,
        /// The colour it gives the body.
        colour: Colour,
        /// Where it puts it.
        placement: &'a Placement<Decimal>,
    },
}

impl<'a> Drawn<'a> {
    /// What this line draws, if anything.
    pub fn of(meaning: &'a Meaning) -> Option<Self> {
        match meaning {
            Meaning::Shape(shape) => Some(Self::Shape(shape)),
            Meaning::Reference(reference) => Some(Self::Reference(reference)),
            Meaning::Solid(solid) => match &**solid {
                Solid::Body { colour, placement, .. } | Solid::Copy { colour, placement, .. } => {
                    Some(Self::Solid { solid, colour: colour.unwrap_or(Colour::MAIN), placement })
                }
                _ => None,
            },
            Meaning::Textured(inner) => Self::of(inner),
            _ => None,
        }
    }

    /// The colour that the line says.
    pub fn colour(self) -> Colour {
        match self {
            Self::Shape(shape) => shape.colour,
            Self::Reference(reference) => reference.colour,
            Self::Solid { colour, .. } => colour,
        }
    }

    /// Where the line puts something that has a place as a whole.
    pub const fn placement(self) -> Option<&'a Placement<Decimal>> {
        match self {
            Self::Shape(_) => None,
            Self::Reference(reference) => Some(&reference.placement),
            Self::Solid { placement, .. } => Some(placement),
        }
    }
}

impl fmt::Display for Drawn<'_> {
    /// The line that says this.
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Shape(shape) => shape.fmt(out),
            Self::Reference(reference) => reference.fmt(out),
            Self::Solid { solid, .. } => solid.fmt(out),
        }
    }
}

impl Document {
    /// Every use of another file.
    pub fn references(&self) -> impl Iterator<Item = &Reference> {
        self.lines().filter_map(|line| match Drawn::of(line.meaning())? {
            Drawn::Reference(reference) => Some(reference),
            Drawn::Shape(_) | Drawn::Solid { .. } => None,
        })
    }
}

/// How far a texture command reaches.
#[derive(Clone, Copy)]
enum Reach {
    Nothing,
    Next(usize),
    Block { texture: usize, fallback: bool },
}

impl Outline {
    /// Goes through a file once.
    pub fn new(document: &Document) -> Self {
        let mut outline = Self::default();
        let mut facing = Facing { certified: None, clipped: Some(true), clockwise: None };
        let (mut inverted, mut reach, mut step) = (None, Reach::Nothing, 0);
        let mut picture: Option<&str> = None;
        for (position, line) in document.lines().enumerate() {
            let meaning = line.meaning();
            if let (Some(name), Meaning::Textured(_)) = (picture, meaning) {
                let data = line.text().split_once("!:").map_or("", |(_, data)| data).trim();
                outline.pictures.entry(name.into()).or_default().push_str(data);
                continue;
            }
            match meaning {
                Meaning::Blank => continue,
                Meaning::Facing(new) => {
                    facing.clockwise = new.clockwise_after(facing.clockwise);
                    facing.clipped = new.clipped.or(facing.clipped);
                }
                Meaning::Texture(command) => reach = outline.reach(command, reach),
                Meaning::Step => (reach, step) = (Reach::Nothing, step + 1),
                Meaning::PictureData(name) => {
                    outline.pictures.insert(name.clone(), String::new());
                }
                _ => {}
            }
            if Drawn::of(meaning).is_some() {
                let textured = matches!(meaning, Meaning::Textured(_));
                let (texture, audience) = match reach {
                    Reach::Nothing if textured => (None, Audience::WithTextures),
                    Reach::Nothing => (None, Audience::Everyone),
                    Reach::Block { fallback: true, .. } => (None, Audience::WithoutTextures),
                    Reach::Next(texture) | Reach::Block { texture, .. } if textured => {
                        (Some(texture), Audience::WithTextures)
                    }
                    Reach::Next(texture) | Reach::Block { texture, .. } => (Some(texture), Audience::Everyone),
                };
                outline.items.push(Item {
                    position,
                    line: line.id(),
                    clockwise: facing.clockwise,
                    clipped: facing.clipped == Some(true),
                    inverted: inverted.filter(|_| matches!(meaning, Meaning::Reference(_))),
                    texture,
                    audience,
                    step,
                });
            }
            let statement = matches!(meaning, Meaning::Facing(_) | Meaning::InvertNext | Meaning::Texture(_));
            if matches!(reach, Reach::Next(_)) && !statement {
                reach = Reach::Nothing;
            }
            inverted = matches!(meaning, Meaning::InvertNext).then(|| line.id());
            picture = if let Meaning::PictureData(name) = meaning { Some(name) } else { None };
        }
        outline
    }

    /// What a texture command does to the reach of the one before. Blocks don't nest.
    fn reach(&mut self, command: &TextureLine, reach: Reach) -> Reach {
        match (command, reach) {
            (TextureLine::Fallback, Reach::Block { texture, .. }) => Reach::Block { texture, fallback: true },
            (TextureLine::Start(_) | TextureLine::Next(_), Reach::Block { .. }) => reach,
            (TextureLine::End | TextureLine::Fallback, _) => Reach::Nothing,
            (TextureLine::Start(projection), _) => Reach::Block { texture: self.texture(projection), fallback: false },
            (TextureLine::Next(projection), _) => Reach::Next(self.texture(projection)),
        }
    }

    fn texture(&mut self, projection: &Projection) -> usize {
        self.textures.push(Arc::new(projection.clone()));
        self.textures.len() - 1
    }
}
