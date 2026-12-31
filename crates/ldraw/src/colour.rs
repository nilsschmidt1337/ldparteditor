use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

/// Red, green and blue.
pub type Rgb = [u8; 3];

/// The colour a line asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Colour {
    /// A number of the colour table, or one of the two below that depend on where a file is used.
    Code(u32),
    /// Red, green and blue in the line itself, always opaque.
    Direct(Rgb),
}

impl Default for Colour {
    fn default() -> Self {
        Self::MAIN
    }
}

impl Colour {
    /// Takes the colour of the reference that uses the file.
    pub const MAIN: Self = Self::Code(16);
    /// The colour for edges that goes with the main colour.
    pub const EDGE: Self = Self::Code(24);

    /// Reads a number, or `0x2RRGGBB`.
    pub fn parse(text: &str) -> Option<Self> {
        if let Ok(code) = text.parse::<i32>() {
            return u32::try_from(code).ok().map(Self::Code);
        }
        let digits = text.strip_prefix("0x2").filter(|digits| digits.len() == 6)?;
        if !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        let [_, red, green, blue] = u32::from_str_radix(digits, 16).ok()?.to_be_bytes();
        Some(Self::Direct([red, green, blue]))
    }
}

impl fmt::Display for Colour {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Code(code) => write!(f, "{code}"),
            Self::Direct([red, green, blue]) => write!(f, "0x2{red:02X}{green:02X}{blue:02X}"),
        }
    }
}

/// How the surface of a colour looks in the light.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Finish {
    /// Shiny plastic.
    #[default]
    Plastic,
    /// A mirror.
    Chrome,
    /// Shimmering.
    Pearlescent,
    /// Dull and soft.
    Rubber,
    /// Brushed metal.
    MatteMetallic,
    /// Polished metal.
    Metal,
    /// Flakes in the plastic.
    Glitter(Grain),
    /// Dots on the plastic.
    Speckle(Grain),
}

/// Flakes or dots of another colour.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Grain {
    /// Their colour.
    pub colour: Rgb,
    /// How much of the surface they cover, 0 to 1.
    pub fraction: f32,
    /// The smallest size.
    pub smallest: f32,
    /// The largest size.
    pub largest: f32,
}

/// One entry of the colour table.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Paint {
    /// The name, with spaces.
    pub name: String,
    /// The colour of surfaces.
    pub surface: Rgb,
    /// 0 is invisible, 255 opaque.
    pub opacity: u8,
    /// The colour of edges on such surfaces.
    pub edge: Rgb,
    /// The kind of material.
    pub finish: Finish,
}

/// The colour table: what the numbers mean.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Palette {
    paints: BTreeMap<u32, Paint>,
}

impl Palette {
    /// Reads the `0 !COLOUR` lines of `LDConfig.ldr`. Lines that can't be read are left out.
    pub fn read(text: &str) -> Self {
        Self { paints: text.lines().filter_map(definition).collect() }
    }

    /// The entry with this number.
    pub fn get(&self, code: u32) -> Option<&Paint> {
        self.paints.get(&code)
    }

    /// All entries by number.
    pub fn iter(&self) -> impl Iterator<Item = (u32, &Paint)> {
        self.paints.iter().map(|(code, paint)| (*code, paint))
    }

    /// The two colours that a number outside the table mixes, by an old rule of LDraw programs.
    pub fn mixed(&self, code: u32) -> Option<[u32; 2]> {
        if self.paints.contains_key(&code) || self.paints.is_empty() {
            return None;
        }
        let parts = code.checked_sub(256)?;
        let pair = [parts >> 4, parts & 15];
        pair.iter().all(|code| self.paints.contains_key(code)).then_some(pair)
    }

    /// The colour of a surface with opacity. Nothing for numbers without a meaning, and for the two that depend on
    /// where a file is used.
    pub fn surface(&self, colour: Colour) -> Option<[u8; 4]> {
        match colour {
            Colour::Direct([red, green, blue]) => Some([red, green, blue, 255]),
            Colour::MAIN | Colour::EDGE => None,
            Colour::Code(code) => {
                if let Some(paint) = self.paints.get(&code) {
                    let [red, green, blue] = paint.surface;
                    return Some([red, green, blue, paint.opacity]);
                }
                let [a, b] = self.mixed(code)?.map(|code| self.paints.get(&code).map(|paint| paint.surface));
                let [red, green, blue] = mean(a?, b?);
                Some([red, green, blue, 255])
            }
        }
    }

    /// The colour of edges around a surface of this colour. Black where the table doesn't say.
    pub fn edge(&self, colour: Colour) -> Rgb {
        match colour {
            Colour::Code(code) => self.paints.get(&code).map(|paint| paint.edge).unwrap_or_default(),
            Colour::Direct(_) => Rgb::default(),
        }
    }

    /// How a colour looks where the main colour is `main`, if the table knows it.
    pub fn seen(&self, colour: Colour, main: Colour) -> Option<Rgb> {
        let surface = match colour {
            Colour::EDGE => return Some(self.edge(main)),
            Colour::MAIN => main,
            other => other,
        };
        self.surface(surface)?.first_chunk().copied()
    }

    /// Whether the colour means anything. Without a table, every number may.
    pub fn knows(&self, colour: Colour) -> bool {
        self.paints.is_empty() || matches!(colour, Colour::MAIN | Colour::EDGE) || self.surface(colour).is_some()
    }
}

fn mean(a: Rgb, b: Rgb) -> Rgb {
    [0, 1, 2].map(|part| u8::midpoint(a[part], b[part]))
}

fn rgb(text: &str) -> Option<Rgb> {
    let digits = text.strip_prefix('#').filter(|digits| digits.len() == 6)?;
    let [_, red, green, blue] = u32::from_str_radix(digits, 16).ok()?.to_be_bytes();
    Some([red, green, blue])
}

fn definition(line: &str) -> Option<(u32, Paint)> {
    let mut words = line.split_ascii_whitespace();
    if words.next() != Some("0") || words.next() != Some("!COLOUR") {
        return None;
    }
    let name = words.next()?.replace('_', " ");
    let words: Vec<&str> = words.collect();
    let after = |key: &str| words.iter().position(|word| *word == key).map(|at| &words[at + 1..]);
    let first = |key: &str| after(key).and_then(|rest| rest.first().copied());
    let material = after("MATERIAL");
    let grain = || {
        let rest = material?;
        let value = |key: &str| {
            let at = rest.iter().position(|word| *word == key)?;
            rest.get(at + 1).copied()
        };
        let number = |key: &str| value(key).and_then(|text| text.parse::<f32>().ok());
        let size = number("SIZE");
        Some(Grain {
            colour: rgb(value("VALUE")?)?,
            fraction: number("FRACTION")?,
            smallest: size.or_else(|| number("MINSIZE"))?,
            largest: size.or_else(|| number("MAXSIZE"))?,
        })
    };
    let has = |word: &str| words.contains(&word);
    let finish = match material.and_then(|rest| rest.first().copied()) {
        Some("GLITTER") => grain().map(Finish::Glitter).unwrap_or_default(),
        Some("SPECKLE") => grain().map(Finish::Speckle).unwrap_or_default(),
        _ if has("CHROME") => Finish::Chrome,
        _ if has("PEARLESCENT") => Finish::Pearlescent,
        _ if has("RUBBER") => Finish::Rubber,
        _ if has("MATTE_METALLIC") => Finish::MatteMetallic,
        _ if has("METAL") => Finish::Metal,
        _ => Finish::Plastic,
    };
    let paint = Paint {
        name,
        surface: rgb(first("VALUE")?)?,
        opacity: first("ALPHA").and_then(|text| text.parse().ok()).unwrap_or(255),
        edge: rgb(first("EDGE")?)?,
        finish,
    };
    Some((first("CODE")?.parse().ok()?, paint))
}
