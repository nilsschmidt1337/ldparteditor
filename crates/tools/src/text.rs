mod fonts;

use decimal::Decimal;
use ldraw::{Colour, Shape};
use mesh::plane::{area, regions, winding};
use mesh::{Bounds, Vector};

use crate::primitive::made;
use crate::settings::{Kind, Unit, choice, settings};
use crate::tool::{Input, Operation, Output, Refusal};
use fonts::Letter;
pub use fonts::{Fonts, Unreadable};

choice! {
    /// What is behind the letters.
    pub enum Background {
        One = "one", "One for the whole text";
        Each = "each", "One for each letter";
        None = "none", "None";
    }
}

/// The colour of the background.
const BEHIND: Colour = Colour::Direct([0xF2, 0xF2, 0xE5]);
/// Outlines with a smaller area are left out.
const LEAST_AREA: f64 = 1e-5;
/// Places of coordinates.
const PLACES: i32 = 3;
/// More characters or corners than this are refused.
const CHARACTERS: usize = 1000;
const CORNERS: usize = 200_000;

settings! {
    /// Writes a text with triangles.
    pub struct MakeText {
        text: String = String::new(), "Text", Kind::Text, "";
        font: String = Fonts::BUILT_IN.to_owned(), "Font", Kind::Font, "";
        size: u32 = 32, "Font size", Kind::Whole { least: 1, most: 1000 },
            "Curves are divided at this size. The height says how large the text gets.";
        colour: Colour = Colour::Direct([0x19, 0x19, 0x19]), "Colour", Kind::Colour, "";
        height: Decimal = Decimal::new(100, 0), "Height",
            Kind::Number { least: Decimal::new(1, 4), most: Decimal::new(10000, 0), unit: Unit::Length },
            "The height of the highest letter.";
        /// How exact curves are.
        flatness: Decimal = Decimal::new(2, 1), "Coarseness of curves",
            Kind::Number { least: Decimal::ZERO, most: Decimal::new(1000, 0), unit: Unit::None },
            "The largest distance from a curve to its straight lines, at the size of the font.";
        background: Background = Background::One, "Background", Background::KIND, "";
        margin: Decimal = Decimal::ONE, "Margin",
            Kind::Number { least: Decimal::ZERO, most: Decimal::new(100, 0), unit: Unit::Percent },
            "Of the width and the height of what is in front.", when "background" = ["one", "each"];
    }
}

impl MakeText {
    /// The triangles of some letters and what is behind them, with the letters so many times larger. Their corners
    /// count in the smallest steps between coordinates. Nothing if the letters cross each other too often.
    fn triangles(&self, letters: &[Letter], scale: f64) -> Option<Vec<(Colour, [Vector; 3])>> {
        let bounds = |outlines: &[Vec<Vector>]| Bounds::around(outlines.iter().flatten().copied());
        let all = letters.iter().filter_map(|letter| bounds(&letter.outlines)).reduce(Bounds::joined);
        let Bounds { low: least, high: most } = all.unwrap_or(Bounds::NOTHING);
        let placed = |corner: Vector| corner.map(|value| (value * scale * 10_f64.powi(PLACES)).round());
        let letters = letters.iter().map(|letter| -> Vec<Vec<Vector>> {
            let outlines = letter.outlines.iter().filter(|outline| area(outline).abs() >= LEAST_AREA);
            outlines.map(|outline| outline.iter().copied().map(placed).collect()).collect()
        });
        let letters: Vec<_> = letters.filter_map(|outlines| Some((bounds(&outlines)?, outlines))).collect();
        if letters.is_empty() {
            return Some(Vec::new());
        }
        let margin = self.margin.to_f64() / 100.0;
        let [low, high] =
            [[least, most], [most, least]].map(|[corner, other]| placed(corner + (corner - other) * margin));
        let frame = [low, Vector([high[0], low[1], 0.0]), high, Vector([low[0], high[1], 0.0])];
        let behind = (self.background != Background::None).then_some(BEHIND);
        let outlines = letters.iter().flat_map(|(_, outlines)| outlines).map(Vec::as_slice);
        let coloured = regions(outlines.chain(behind.map(|_| &frame[..])))?.into_iter().flat_map(|region| {
            // Where outlines cross, only thin triangles can be on another side than they were before the crossing.
            let largest = region.iter().max_by(|a, b| area(&a[..]).total_cmp(&area(&b[..])));
            let middle = largest.map_or(Vector::ZERO, |[a, b, c]| (*a + *b + *c) * (1.0 / 3.0));
            let is_in = |(around, outlines): &(Bounds, Vec<Vec<Vector>>)| {
                around.touches(Bounds { low: middle, high: middle })
                    && outlines.iter().map(|outline| winding(outline, middle)).sum::<i32>() != 0
            };
            let colour = if letters.iter().any(is_in) { Some(self.colour) } else { behind };
            region.into_iter().filter_map(move |triangle| Some((colour?, triangle)))
        });
        Some(coloured.collect())
    }
}

impl Operation for MakeText {
    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let text = self.text.trim();
        Refusal::unless(!text.is_empty(), "There is no text yet")?;
        Refusal::unless(text.chars().count() <= CHARACTERS, "The text can't have more than 1000 characters")?;
        let missing = || Refusal::Impossible(format!("The font {} isn't there", self.font).into());
        let font = input.fonts.get(&self.font).ok_or_else(missing)?;
        let line = fonts::line(&font, text).map_err(|missing| {
            let missing: Vec<_> = missing.into_iter().map(String::from).collect();
            Refusal::Impossible(format!("The font doesn't have {}", missing.join(" ")).into())
        })?;
        let too_many = || Refusal::Impossible("The text gets too many triangles, make its curves coarser".into());
        let mut letters = Vec::new();
        let mut corners = 0;
        for letter in fonts::letters(&font, &line, self.size, self.flatness.to_f64()) {
            let letter = letter.map_err(|_| Refusal::Impossible("The font can't draw this text".into()))?;
            corners += letter.outlines.iter().map(Vec::len).sum::<usize>();
            if corners > CORNERS {
                return Err(too_many());
            }
            letters.push(letter);
        }
        let highest = letters.iter().map(|letter| letter.height).fold(0.0, f64::max);
        Refusal::unless(highest > 0.0, "The font has nothing to draw for this text")?;
        let groups = letters.chunks(if self.background == Background::One { letters.len() } else { 1 });
        let scale = self.height.to_f64() / highest;
        let groups: Option<Vec<_>> = groups.map(|group| self.triangles(group, scale)).collect();
        let shapes = groups.ok_or_else(too_many)?.into_iter().flatten().map(|(colour, corners)| {
            // The front is where the text can be read.
            Shape::triangle(colour, corners.map(|corner| corner.to() * Decimal::new(1, PLACES))).flipped()
        });
        let shapes: Vec<Shape> = shapes.collect();
        Refusal::unless(!shapes.is_empty(), "The text is too small, make it higher")?;
        let about = vec![
            format!("0 !LPE Font         : {}", self.font),
            format!("0 !LPE Font size    : {}", self.size),
            format!("0 !LPE Height (LDU) : {}", self.height.stripped()),
        ];
        Ok(made(input.place, about, &shapes))
    }
}
