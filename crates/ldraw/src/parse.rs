use std::collections::HashMap;
use std::sync::Arc;

use decimal::{Decimal, Tidy, evaluate};
use mesh::{Matrix, Placement, Vector};

use crate::meaning::{Backdrop, Constant, Facing, Fault, Meaning, Point, Reference, Shape, ShapeKind};
use crate::{Colour, solid::Solid, texture::TextureLine};

/// Two ends of a line closer than 0.0001 are the same point.
const SAME_POINT_SQUARED: Decimal = Decimal::new(1, 8);
/// Words that can't be names of constants, because they already mean something in part files.
const RESERVED: &str = "AUTHOR BFC CCW CERTIFY CLIP CW INVERTNEXT NOCERTIFY NOCLIP COLOUR ALPHA CHROME CODE EDGE \
    GLITTER FRACTION LUMINANCE MATERIAL MATTE_METALLIC MAXSIZE METAL MINSIZE PEARLESCENT RUBBER SIZE SPECKLE VALUE \
    TEXMAP START NEXT PLANAR CYLINDRICAL SPHERICAL FALLBACK END GLOSSMAP CATEGORY CMDLINE HELP HISTORY KEYWORDS \
    LDRAW_ORG LICENSE LPE TODO VERTEX DISTANCE PROTRACTOR CONST INLINE INLINE_END PNG STEP DATA";

/// Names for numbers, as defined by the lines before.
#[derive(Clone, Debug, Default)]
pub(crate) struct Constants(Arc<HashMap<String, String>>);

impl Constants {
    pub(crate) fn define(&mut self, constant: &Constant) {
        Arc::make_mut(&mut self.0).insert(constant.name.clone(), constant.value.clone());
    }

    /// The text behind a name; a `-` in front of the name turns the sign around.
    fn text(&self, word: &str) -> Option<String> {
        if let Some(value) = self.0.get(word) {
            return Some(value.clone());
        }
        let value = self.0.get(word.strip_prefix('-')?)?;
        Some(value.strip_prefix('-').map_or_else(|| format!("-{value}"), str::to_owned))
    }

    fn number(&self, word: &str) -> Option<Decimal> {
        word.parse().ok().or_else(|| self.text(word)?.parse().ok())
    }

    fn colour(&self, word: &str) -> Option<Colour> {
        Colour::parse(word).or_else(|| Colour::parse(&self.text(word)?))
    }
}

/// Reads one line. Constants only matter to lines that name one.
pub(crate) fn parse(line: &str, constants: &Constants) -> Meaning {
    let words: Vec<&str> = line.split_ascii_whitespace().collect();
    let Some((kind, rest)) = words.split_first() else { return Meaning::Blank };
    let reader = Reader { line, constants };
    let result = match *kind {
        "0" => Ok(reader.comment(rest)),
        "1" => reader.reference(rest),
        "2" => reader.shape(ShapeKind::Line, rest),
        "3" => reader.shape(ShapeKind::Triangle, rest),
        "4" => reader.shape(ShapeKind::Quad, rest),
        "5" => reader.shape(ShapeKind::Conditional, rest),
        _ => match kind.as_bytes() {
            [digit @ b'6'..=b'9'] => Err(Fault::UnknownType(digit - b'0')),
            _ => Err(Fault::NoType),
        },
    };
    let meaning = result.unwrap_or_else(Meaning::Faulty);
    if meaning.is_in_reach() { meaning } else { Meaning::Faulty(Fault::TooFar) }
}

/// Whether a line defines constants or depends on them.
pub(crate) fn names_constants(line: &str) -> bool {
    let mut words = line.split_ascii_whitespace();
    let numbers = match words.next() {
        Some("0") => match (words.next(), words.next()) {
            (Some("!LPE"), Some(command)) => command != "TODO" && command != "INLINE",
            _ => return false,
        },
        Some("1") => return words.take(13).any(is_name),
        Some("2" | "3" | "4" | "5") => true,
        _ => return false,
    };
    numbers && words.any(is_name)
}

/// Whether a word can be the name of a constant, which never begins with a digit.
fn is_name(word: &str) -> bool {
    !word.trim_start_matches('-').starts_with(|c: char| c.is_ascii_digit())
        && word.bytes().any(|byte| byte.is_ascii_alphabetic())
        && word.parse::<Decimal>().is_err()
}

/// Whether a matrix flattens what it is applied to. A file or a solid body can't have such a one.
pub fn is_flat(matrix: &Matrix<Decimal>) -> bool {
    matrix.map(Decimal::to_f32).determinant().abs() < 1e-6
}

/// Reads offset and matrix of a type 1 line.
pub(crate) fn placement(words: &[&str], number: impl Fn(&str) -> Option<Decimal>) -> Option<Placement<Decimal>> {
    let points = points(words, number)?;
    let [offset, x, y, z] = points.try_into().ok()?;
    Some(Placement { matrix: Matrix([x, y, z]), offset })
}

pub(crate) fn points(words: &[&str], number: impl Fn(&str) -> Option<Decimal>) -> Option<Vec<Point>> {
    let (points, rest) = words.as_chunks::<3>();
    if !rest.is_empty() {
        return None;
    }
    points.iter().map(|[x, y, z]| Some(Vector([number(x)?, number(y)?, number(z)?]))).collect()
}

struct Reader<'a> {
    line: &'a str,
    constants: &'a Constants,
}

impl Reader<'_> {
    fn number(&self, word: &str) -> Option<Decimal> {
        self.constants.number(word)
    }

    fn reference(&self, words: &[&str]) -> Result<Meaning, Fault> {
        const NUMBERS: usize = 12;
        if words.len() < NUMBERS + 2 {
            return Err(Fault::WordCount { found: words.len() + 1, needed: NUMBERS + 3 });
        }
        let colour = self.constants.colour(words[0]).ok_or(Fault::Colour)?;
        let (numbers, name) = words[1..].split_at(NUMBERS);
        let placement = placement(numbers, |word| self.number(word)).ok_or(Fault::Number)?;
        let name = name.join(" ");
        if name.contains('/') {
            return Err(Fault::Slash);
        }
        if is_flat(&placement.matrix) {
            return Err(Fault::Flattened);
        }
        Ok(Meaning::Reference(Box::new(Reference { colour, placement, name })))
    }

    fn shape(&self, kind: ShapeKind, words: &[&str]) -> Result<Meaning, Fault> {
        let needed = kind.count() * 3 + 1;
        if words.len() != needed {
            return Err(Fault::WordCount { found: words.len() + 1, needed: needed + 1 });
        }
        let colour = self.constants.colour(words[0]).ok_or(Fault::Colour)?;
        let points = points(&words[1..], |word| self.number(word)).ok_or(Fault::Number)?;
        if matches!(kind, ShapeKind::Line | ShapeKind::Conditional) {
            let way = points[0] - points[1];
            if way.dot(way) < SAME_POINT_SQUARED {
                return Err(Fault::SameEnds);
            }
        }
        let shape = Shape::new(kind, colour, &points).ok_or(Fault::Number)?;
        Ok(Meaning::Shape(Arc::new(shape)))
    }

    fn comment(&self, words: &[&str]) -> Meaning {
        let Some((command, rest)) = words.split_first() else { return Meaning::Comment };
        match (*command, rest) {
            ("STEP", []) => Meaning::Step,
            ("BFC", rest) => facing(rest),
            ("!LPE", rest) => self.own(rest),
            ("!TEXMAP", rest) => TextureLine::parse(rest, self.line)
                .map_or(Meaning::Faulty(Fault::Texture), |line| Meaning::Texture(Box::new(line))),
            // Once is enough: nothing can be meant for those with pictures twice.
            ("!:", ["0", "!:", ..]) => Meaning::Comment,
            ("!:", [_, ..]) => {
                let content = self.line.split_once("!:").map_or("", |(_, content)| content);
                Meaning::Textured(Box::new(parse(content, &Constants::default())))
            }
            ("!DATA", []) => Meaning::Faulty(Fault::Unnamed),
            ("!DATA", name) => Meaning::PictureData(name.join(" ").into()),
            _ => Meaning::Comment,
        }
    }

    /// The commands of LDPartEditor. A wrong one is a comment unless it draws something.
    fn own(&self, words: &[&str]) -> Meaning {
        const MISTAKE: Meaning = Meaning::Faulty(Fault::Command);
        let Some((command, rest)) = words.split_first() else { return Meaning::Comment };
        match *command {
            "VERTEX" => {
                let vertex = points(rest, |word| self.number(word))
                    .and_then(|points| Shape::new(ShapeKind::Vertex, Colour::MAIN, &points));
                vertex.map_or(Meaning::Faulty(Fault::Number), |vertex| Meaning::Shape(Arc::new(vertex)))
            }
            "DISTANCE" | "PROTRACTOR" => {
                let kind = if *command == "DISTANCE" { ShapeKind::Distance } else { ShapeKind::Protractor };
                self.shape(kind, rest)
                    .unwrap_or_else(|fault| Meaning::Faulty(if fault == Fault::Colour { fault } else { Fault::Number }))
            }
            "PNG" => self.backdrop(rest).map_or(MISTAKE, |picture| Meaning::Backdrop(Box::new(picture))),
            "CONST" => self.constant(rest).map_or(MISTAKE, |constant| Meaning::Constant(Box::new(constant))),
            _ => {
                let Some(solid) = command.strip_prefix("CSG_") else { return Meaning::Comment };
                let words: Vec<&str> = std::iter::once(solid).chain(rest.iter().copied()).collect();
                Solid::parse(&words, |word| self.number(word)).map_or(MISTAKE, |solid| Meaning::Solid(Box::new(solid)))
            }
        }
    }

    fn backdrop(&self, words: &[&str]) -> Option<Backdrop> {
        let (numbers, path) = words.split_at_checked(8).filter(|(_, path)| !path.is_empty())?;
        let number = |word: &&str| word.parse::<Decimal>().ok();
        let numbers = numbers.iter().map(number).collect::<Option<Vec<_>>>()?;
        let [x, y, z, a, b, c, width, height] = numbers.try_into().ok()?;
        Some(Backdrop {
            origin: Vector([x, y, z]),
            angles: Vector([a, b, c]),
            scale: [width, height],
            path: path.join(" "),
        })
    }

    fn constant(&self, words: &[&str]) -> Option<Constant> {
        let [name, "=", formula] = words else { return None };
        if name.starts_with(|c: char| c.is_ascii_digit()) || RESERVED.split_ascii_whitespace().any(|word| word == *name)
        {
            return None;
        }
        let formula = formula.replace(['{', '}'], "").replace("while(", "").replace("for(", "");
        // What can't be calculated stays as it is: it may be a colour, and a mistake shows where the name is used.
        let value = evaluate(&formula, &|name| self.constants.number(name))
            .map_or(formula, |value| value.tidy(Tidy::Usual).to_string());
        Some(Constant { name: (*name).to_owned(), value })
    }
}

/// `0 BFC …`. The forms with CERTIFY and CLIP together are mistakes of an old program that still count.
fn facing(words: &[&str]) -> Meaning {
    let turn = |word: &str| match word {
        "CCW" => Some(false),
        "CW" => Some(true),
        _ => None,
    };
    let facing = match words {
        ["INVERTNEXT"] | ["CERTIFY", "INVERTNEXT"] => return Meaning::InvertNext,
        ["NOCERTIFY"] => Facing { certified: Some(false), ..Facing::default() },
        ["CLIP"] | ["CERTIFY", "CLIP"] => Facing { clipped: Some(true), ..Facing::default() },
        ["NOCLIP"] | ["CERTIFY", "NOCLIP"] => Facing { clipped: Some(false), ..Facing::default() },
        [word] => match turn(word) {
            Some(clockwise) => Facing { clockwise: Some(clockwise), ..Facing::default() },
            None => return Meaning::Comment,
        },
        ["CERTIFY", "CLIP", word] | ["CERTIFY", word, "CLIP"] | ["CERTIFY", word] => match turn(word) {
            Some(clockwise) => Facing { certified: Some(true), clipped: Some(true), clockwise: Some(clockwise) },
            None => return Meaning::Comment,
        },
        ["CLIP", word] | [word, "CLIP"] => match turn(word) {
            Some(clockwise) => Facing { certified: None, clipped: Some(true), clockwise: Some(clockwise) },
            None => return Meaning::Comment,
        },
        _ => return Meaning::Comment,
    };
    Meaning::Facing(facing)
}
