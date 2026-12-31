//! `0 !LPE CSG_…`: solid bodies in the lines of a part, and what they look like.

mod compile;
mod sweep;

pub use compile::{Compiled, Detail, Origin, compile};
pub use mesh::Operation;
pub use sweep::swept;

use std::fmt;

use decimal::Decimal;
use mesh::{Placement, Sweep};

use crate::Colour;
use crate::meaning::Written;

/// `0 !LPE CSG_…`: one step in calculating with solid bodies. Names are known inside the file only.
#[derive(Clone, Debug, PartialEq)]
pub enum Solid {
    /// Makes a body.
    Body {
        /// What it looks like before it is placed.
        form: Form,
        /// What it is called from here on.
        name: String,
        /// Its colour. Nothing if the line names none, which counts as the main one.
        colour: Option<Colour>,
        /// Where it is put.
        placement: Placement<Decimal>,
    },
    /// Makes a moved copy of a body.
    Copy {
        /// The body to copy.
        source: String,
        /// What the copy is called.
        name: String,
        /// Replaces the main colour in the copy. Nothing if the line names none, which leaves it.
        colour: Option<Colour>,
        /// Where it is put. In the line, rows and columns of its matrix are swapped.
        placement: Placement<Decimal>,
    },
    /// Makes a body from two others.
    Combine {
        /// How.
        operation: Operation,
        /// The first and the second body.
        sources: [String; 2],
        /// What the result is called.
        name: String,
    },
    /// Shows a body.
    Compile(String),
    /// Changes how the following bodies are calculated.
    Setting(Setting),
}

/// What a body looks like before it is placed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// A box from -1 to 1 on all axes.
    Cuboid,
    /// A ball of radius 1 made of eight curved triangles.
    Ellipsoid,
    /// A ball of radius 1 made of rings.
    RingedEllipsoid,
    /// A flat square from -1 to 1.
    Quad,
    /// A closed tube of radius 1 from y = 0 to 1.
    Cylinder,
    /// A flat disc of radius 1.
    Circle,
    /// A cone with its tip at the origin and radius 1 at y = 1.
    Cone,
    /// The surfaces in the lines that follow.
    Mesh,
    /// The lines that follow, run through the path tool.
    Extrusion,
}

/// Something that applies to the bodies that follow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Setting {
    /// Segments of a full circle, 1 to 48.
    Quality(u8),
    /// How close to a plane a point counts as on it, in thousandths of a unit.
    PlaneDistance(f64),
    /// How close to an edge a vertex counts as on it, in thousandths of a unit.
    GapDistance(f64),
    /// How straight neighbouring edges must be to become one, as the cosine of the angle.
    Straightness(f64),
    /// How close vertices are joined, in thousandths of a unit.
    JoinDistance(f64),
    /// Leaves the triangles as they come from the calculation.
    Raw,
    /// How lines are extruded.
    Extrusion(Sweep<Decimal>),
}

impl Form {
    const ALL: [(Self, &'static str); 9] = [
        (Self::Cuboid, "CUBOID"),
        (Self::RingedEllipsoid, "ELLIPSOID2"),
        (Self::Ellipsoid, "ELLIPSOID"),
        (Self::Quad, "QUAD"),
        (Self::Cylinder, "CYLINDER"),
        (Self::Mesh, "MESH"),
        (Self::Cone, "CONE"),
        (Self::Circle, "CIRCLE"),
        (Self::Extrusion, "EXTRUDE"),
    ];

    fn word(self) -> &'static str {
        Self::ALL.iter().find(|(form, _)| *form == self).map_or("", |(_, word)| word)
    }
}

const OPERATIONS: [(Operation, &str); 3] =
    [(Operation::Union, "UNION"), (Operation::Difference, "DIFFERENCE"), (Operation::Intersection, "INTERSECTION")];

impl Solid {
    /// Every line that there is, with usual values, to begin with.
    pub fn usual() -> Vec<Self> {
        let [name, first, second] = ["name", "a", "b"].map(str::to_owned);
        let (colour, placement) = (Some(Colour::MAIN), Placement::default());
        let mut lines: Vec<_> =
            Form::ALL.into_iter().map(|(form, _)| Self::Body { form, name: name.clone(), colour, placement }).collect();
        lines.push(Self::Copy { source: first.clone(), name: name.clone(), colour, placement });
        lines.extend(OPERATIONS.map(|(operation, _)| Self::Combine {
            operation,
            sources: [first.clone(), second.clone()],
            name: name.clone(),
        }));
        lines.push(Self::Compile(name));
        lines.extend(Setting::usual().map(Self::Setting));
        lines
    }

    /// Where the line puts its body, to change it. Nothing for lines that don't put one anywhere.
    pub const fn placement_mut(&mut self) -> Option<&mut Placement<Decimal>> {
        match self {
            Self::Body { placement, .. } | Self::Copy { placement, .. } => Some(placement),
            _ => None,
        }
    }

    /// The body that a line makes.
    pub fn name(&self) -> Option<&str> {
        match self {
            Self::Body { name, .. } | Self::Copy { name, .. } | Self::Combine { name, .. } => Some(name),
            Self::Compile(_) | Self::Setting(_) => None,
        }
    }

    /// The bodies that a line works with, which lines before it have to make.
    pub fn sources(&self) -> Vec<&str> {
        match self {
            Self::Copy { source, .. } | Self::Compile(source) => vec![source],
            Self::Combine { sources, .. } => sources.iter().map(String::as_str).collect(),
            Self::Body { .. } | Self::Setting(_) => Vec::new(),
        }
    }

    /// Which word of a line with this command is its first number, if it has any. The colour stands in front of it.
    pub(crate) fn first_number(command: &str) -> Option<usize> {
        let begins = |word: &str| command.starts_with(word);
        match () {
            () if begins("COMPILE") || OPERATIONS.iter().any(|(_, word)| begins(word)) => None,
            () if Form::ALL.iter().any(|(_, word)| begins(word)) => Some(5),
            () if begins("TRANSFORM") => Some(6),
            () => Some(3),
        }
    }

    /// Reads the words after `0 !LPE CSG_`. Commands are known by their beginning; a wrong line says nothing.
    pub(crate) fn parse(words: &[&str], number: impl Fn(&str) -> Option<Decimal>) -> Option<Self> {
        let (command, rest) = words.split_first()?;
        let value = || number(rest.first().filter(|_| rest.len() == 1)?).map(Decimal::to_f64);
        let begins = |word: &str| command.starts_with(word);
        if let Some((operation, _)) = OPERATIONS.iter().find(|(_, word)| begins(word)) {
            let [a, b, name] = rest else { return None };
            let sources = [a, b].map(|name| (*name).to_owned());
            return Some(Self::Combine { operation: *operation, sources, name: (*name).to_owned() });
        }
        if let Some((form, _)) = Form::ALL.iter().find(|(_, word)| begins(word)) {
            let [name, colour, numbers @ ..] = rest else { return None };
            let (colour, placement) = placed(colour, numbers, &number)?;
            return Some(Self::Body { form: *form, name: (*name).to_owned(), colour, placement });
        }
        let setting = if begins("TRANSFORM") {
            let [source, name, colour, numbers @ ..] = rest else { return None };
            let (colour, mut placement) = placed(colour, numbers, &number)?;
            placement.matrix = placement.matrix.transposed();
            return Some(Self::Copy { source: (*source).to_owned(), name: (*name).to_owned(), colour, placement });
        } else if begins("COMPILE") {
            let [name] = rest else { return None };
            return Some(Self::Compile((*name).to_owned()));
        } else if begins("QUALITY") {
            let [text] = rest else { return None };
            Setting::Quality(text.parse().ok().filter(|quality| (1..=48).contains(quality)).unwrap_or(16))
        } else if begins("EPSILON") {
            let [_] = rest else { return None };
            Setting::PlaneDistance(value().filter(|value| *value > 0.0).unwrap_or(1e-6))
        } else if begins("TJUNCTION_EPSILON") {
            Setting::GapDistance(value().filter(|value| *value > 0.0)?)
        } else if begins("EDGE_COLLAPSE_EPSILON") {
            Setting::Straightness(value().filter(|value| *value > 0.0 && *value <= 1.0)?)
        } else if begins("UNIFY_EPSILON") {
            Setting::JoinDistance(value().filter(|value| (0.0..=10.0).contains(value))?)
        } else if begins("DONT_OPTIMIZE") || begins("DONT_OPTIMISE") {
            Setting::Raw
        } else if begins("EXT_CFG") {
            if rest.len() != 14 && rest != ["DEFAULT"] {
                return None;
            }
            Setting::Extrusion(extrusion(rest, &number).unwrap_or_default())
        } else {
            return None;
        };
        Some(Self::Setting(setting))
    }
}

fn placed(
    colour: &str,
    numbers: &[&str],
    number: &impl Fn(&str) -> Option<Decimal>,
) -> Option<(Option<Colour>, Placement<Decimal>)> {
    let placement = crate::parse::placement(numbers, number)?;
    let colour = Colour::parse(colour).or_else(|| Colour::parse(&spelled(colour, number)?));
    (!crate::is_flat(&placement.matrix)).then_some((colour, placement))
}

/// The number that a word stands for, as text: itself or what a constant with this name says.
fn spelled(word: &str, number: &impl Fn(&str) -> Option<Decimal>) -> Option<String> {
    if word.parse::<Decimal>().is_ok() { Some(word.to_owned()) } else { number(word).map(|value| value.to_string()) }
}

/// `seg_len= 100000 no_of_tr= 1 curve= 10 center= .5 rot= 0 comp= false invert= false`; only the values count.
fn extrusion(words: &[&str], number: &impl Fn(&str) -> Option<Decimal>) -> Option<Sweep<Decimal>> {
    let [_, longest, _, changes, _, curve, _, centre, _, turn, _, widened, _, inverted] = words else { return None };
    Some(Sweep {
        longest: number(longest)?,
        changes: spelled(changes, number)?.parse().ok()?,
        curve: number(curve)?,
        centre: number(centre)?,
        turn: number(turn)?,
        widened: widened.eq_ignore_ascii_case("true"),
        inverted: inverted.eq_ignore_ascii_case("true"),
    })
}

impl fmt::Display for Solid {
    /// The line that says this.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("0 !LPE CSG_")?;
        match self {
            Self::Body { form, name, colour, placement } => {
                let colour = colour.unwrap_or(Colour::MAIN);
                write!(f, "{} {name} {colour}{}", form.word(), Written(placement))
            }
            Self::Copy { source, name, colour, placement } => {
                let colour = colour.unwrap_or(Colour::MAIN);
                let written = Placement { matrix: placement.matrix.transposed(), ..*placement };
                write!(f, "TRANSFORM {source} {name} {colour}{}", Written(&written))
            }
            Self::Combine { operation, sources: [a, b], name } => {
                let word = OPERATIONS.iter().find(|(other, _)| other == operation).map_or("", |(_, word)| word);
                write!(f, "{word} {a} {b} {name}")
            }
            Self::Compile(name) => write!(f, "COMPILE {name}"),
            Self::Setting(setting) => setting.fmt(f),
        }
    }
}

impl fmt::Display for Setting {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Quality(value) => write!(f, "QUALITY {value}"),
            Self::PlaneDistance(value) => write!(f, "EPSILON {value}"),
            Self::GapDistance(value) => write!(f, "TJUNCTION_EPSILON {value}"),
            Self::Straightness(value) => write!(f, "EDGE_COLLAPSE_EPSILON {value}"),
            Self::JoinDistance(value) => write!(f, "UNIFY_EPSILON {value}"),
            Self::Raw => f.write_str("DONT_OPTIMISE"),
            Self::Extrusion(Sweep { longest, changes, curve, centre, turn, widened, inverted }) => write!(
                f,
                "EXT_CFG seg_len= {longest} no_of_tr= {changes} curve= {curve} center= {centre} rot= {turn} \
                 comp= {widened} invert= {inverted}"
            ),
        }
    }
}
