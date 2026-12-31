mod data;
mod picture;

use std::fmt;

use decimal::Decimal;
use mesh::{Matrix, Placement, Vector};

use crate::Point;
use crate::meaning::write_point;
use crate::words::with_words;

pub use data::{DataLimit, read_data, write_data};
pub(crate) use picture::picture_files;
pub use picture::{FoundPicture, Picture, Pictures};

/// Pictures with a side shorter than this have no direction.
const SHORTEST: f64 = 0.001;

/// Ends a picture for several surfaces.
pub(crate) const BLOCK_END: &str = "0 !TEXMAP END";

/// The line that begins a picture for several surfaces, from one for a single surface.
pub(crate) fn beginning_block(next: &str) -> String {
    with_words(next, |at, _| (at == 2).then(|| "START".to_owned()))
}

/// `0 !TEXMAP …`
#[derive(Clone, Debug, PartialEq)]
pub enum TextureLine {
    /// The picture is on everything up to the end.
    Start(Projection),
    /// The picture is on the next element only.
    Next(Projection),
    /// What follows is for programs that can't show the picture.
    Fallback,
    /// Without picture again.
    End,
}

/// How a picture is put on surfaces.
#[derive(Clone, Debug, PartialEq)]
pub struct Projection {
    /// From which shape it is projected.
    pub method: Method,
    /// Three points that place it. Their meaning depends on the method.
    pub points: [Point; 3],
    /// The file name of the picture.
    pub picture: String,
    /// The file name of a picture that says where the surface shines.
    pub gloss: Option<String>,
}

/// The shape a picture is projected from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Method {
    /// From a flat sheet: the points are its origin, the end of its width and the end of its height.
    Planar,
    /// From a tube: the points are the middle of its bottom and of its top, and the direction of the picture's middle.
    Cylindrical {
        /// How much of the way around the picture covers, in degrees.
        angle: Decimal,
    },
    /// From a ball: the points are its centre, the direction of the picture's middle, and one in the upright plane.
    Spherical {
        /// How much of the way around the picture covers, in degrees.
        across: Decimal,
        /// How much of the way from top to bottom it covers, in degrees.
        along: Decimal,
    },
}

impl TextureLine {
    /// Reads the words after `0 !TEXMAP`. `line` is the whole line.
    pub(crate) fn parse(words: &[&str], line: &str) -> Option<Self> {
        let (make, rest): (fn(Projection) -> Self, _) = match words {
            ["END"] => return Some(Self::End),
            ["FALLBACK"] => return Some(Self::Fallback),
            ["START", rest @ ..] => (Self::Start, rest),
            ["NEXT", rest @ ..] => (Self::Next, rest),
            _ => return None,
        };
        let number = |at: usize| rest.get(at)?.parse::<Decimal>().ok();
        let angle = |at| number(at).filter(|angle| *angle > Decimal::ZERO && *angle <= Decimal::from(720));
        let (method, count) = match *rest.first()? {
            "PLANAR" => (Method::Planar, 10),
            "CYLINDRICAL" => (Method::Cylindrical { angle: angle(10)? }, 11),
            "SPHERICAL" => (Method::Spherical { across: angle(10)?, along: angle(11)? }, 12),
            _ => return None,
        };
        let point = |at| Some(Vector::new(number(at)?, number(at + 1)?, number(at + 2)?));
        let points = [point(1)?, point(4)?, point(7)?];
        let names = after_words(line, 3 + count)?;
        let (picture, rest) = name(names)?;
        let gloss = rest.trim_start().strip_prefix("GLOSSMAP").and_then(name).map(|(gloss, _)| gloss.to_owned());
        Some(make(Projection { method, points, picture: picture.to_owned(), gloss }))
    }
}

impl Projection {
    /// From the coordinates of the file to those of the picture, or nothing if the points leave them open.
    ///
    /// - Planar: x from 0 on the left to 1 on the right, y from 0 at the top to 1 at the bottom.
    /// - Cylindrical: y along the axis from 0 at the bottom to 1 at the top, z to the middle of the picture, x to its
    ///   right.
    /// - Spherical: from the centre, z to the middle of the picture, y to its top, x to its right.
    pub fn placement(&self) -> Option<Placement> {
        let [origin, second, third] = self.points.map(Vector::real);
        let (first_way, second_way) = (second - origin, third - origin);
        // What a direction has beside another one.
        let beside = |way: Vector, along: Vector| (way - along * way.dot(along)).unit();
        let matrix = match self.method {
            Method::Planar => {
                let (width, height) = (first_way.length(), second_way.length());
                if width.min(height) < SHORTEST {
                    // Everything gets the first pixel.
                    Matrix([Vector::ZERO; 3])
                } else {
                    Matrix([first_way * (1.0 / width.powi(2)), second_way * (1.0 / height.powi(2)), Vector::ZERO])
                }
            }
            Method::Cylindrical { .. } => {
                let axis = first_way.unit()?;
                let middle = beside(second_way, axis)?;
                Matrix([axis.cross(middle), axis * (1.0 / first_way.length()), middle])
            }
            Method::Spherical { .. } => {
                let middle = first_way.unit()?;
                let top = beside(second_way, middle)?;
                Matrix([top.cross(middle), top, middle])
            }
        };
        Some(Placement { matrix, offset: -(matrix * origin) })
    }
}

impl fmt::Display for TextureLine {
    /// The line that says this.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (word, projection) = match self {
            Self::Start(projection) => ("START", projection),
            Self::Next(projection) => ("NEXT", projection),
            Self::Fallback => return f.write_str("0 !TEXMAP FALLBACK"),
            Self::End => return f.write_str(BLOCK_END),
        };
        let method = match projection.method {
            Method::Planar => "PLANAR",
            Method::Cylindrical { .. } => "CYLINDRICAL",
            Method::Spherical { .. } => "SPHERICAL",
        };
        write!(f, "0 !TEXMAP {word} {method}")?;
        projection.points.iter().try_for_each(|point| write_point(f, point))?;
        match projection.method {
            Method::Planar => {}
            Method::Cylindrical { angle } => write!(f, " {angle}")?,
            Method::Spherical { across, along } => write!(f, " {across} {along}")?,
        }
        write!(f, " {}", Quoted(&projection.picture))?;
        projection.gloss.as_ref().map_or(Ok(()), |gloss| write!(f, " GLOSSMAP {}", Quoted(gloss)))
    }
}

/// A file name, in quotes if it would fall apart without them.
struct Quoted<'a>(&'a str);

impl fmt::Display for Quoted<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let quote = if self.0.contains(char::is_whitespace) { "\"" } else { "" };
        write!(f, "{quote}{}{quote}", self.0)
    }
}

/// The line that draws another line only where pictures are shown.
pub fn textured(line: &str) -> String {
    format!("0 !: {}", line.trim())
}

/// What is left of a line behind this many words.
fn after_words(line: &str, count: usize) -> Option<&str> {
    let mut rest = line.trim_start();
    for _ in 0..count {
        rest = rest[rest.find(|c: char| c.is_ascii_whitespace())?..].trim_start();
    }
    Some(rest)
}

/// Splits off a name, which has quotes around it if it contains spaces.
fn name(text: &str) -> Option<(&str, &str)> {
    let text = text.trim_start();
    let (name, rest) = match text.strip_prefix('"') {
        Some(quoted) => quoted.split_once('"').unwrap_or((quoted, "")),
        None => text.split_once(|c: char| c.is_ascii_whitespace()).unwrap_or((text, "")),
    };
    (!name.is_empty()).then_some((name, rest))
}
