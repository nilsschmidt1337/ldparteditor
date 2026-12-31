use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;

use harfrust::unicode::script;
use harfrust::{Buffer, Direction, Feature, GlyphId, Script, ShapeOptions, ShaperFont, Tag, shape};
use mesh::plane::{bends, straighten};
use mesh::{Bounds, Vector};
use serde::{Deserialize, Serialize};
use skrifa::font::name::NameId;
use skrifa::{DrawMemory, Font, PathSink, ScaleError, ScalerFont};
use thiserror::Error;
use unicode_bidi::ParagraphBidiInfo;

/// The contents of font files (TrueType or OpenType) by the names that people choose them by. [`Fonts::BUILT_IN`] is
/// always there.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Fonts(BTreeMap<String, Arc<[u8]>>);

impl fmt::Debug for Fonts {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.debug_list().entries(self.0.keys()).finish()
    }
}

/// A file that isn't a font that can be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
#[error("this is no font that can be read")]
pub struct Unreadable;

impl Fonts {
    /// The font that needs no file.
    pub const BUILT_IN: &str = "JetBrains Mono Regular";

    /// Adds a font by the content of its file. If the file holds several fonts, the one with this full name is used, or
    /// the first one.
    pub fn add(&mut self, name: &str, file: impl Into<Arc<[u8]>>) -> Result<(), Unreadable> {
        let file = file.into();
        read(name, &file).ok_or(Unreadable)?;
        self.0.insert(name.to_owned(), file);
        Ok(())
    }

    /// The names of all fonts in the order of the alphabet.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        let names: BTreeSet<_> = self.0.keys().map(String::as_str).chain([Self::BUILT_IN]).collect();
        names.into_iter()
    }

    /// The same with only one of them.
    #[must_use]
    pub fn only(&self, name: &str) -> Self {
        Self(self.0.get_key_value(name).map(|(name, file)| (name.clone(), file.clone())).into_iter().collect())
    }

    /// The font with this name.
    pub(super) fn get(&self, name: &str) -> Option<Font> {
        match self.0.get(name) {
            Some(file) => read(name, file),
            None if name == Self::BUILT_IN => {
                Font::new(&include_bytes!("../../fonts/JetBrainsMono-Regular.ttf")[..], 0)
            }
            None => None,
        }
    }
}

/// The font with this full name in a file, or the first one. Fonts without outlines, which only have pictures, don't count.
fn read(name: &str, file: &Arc<[u8]>) -> Option<Font> {
    let file: Arc<dyn AsRef<[u8]> + Send + Sync> = Arc::new(file.clone());
    let can_draw = |font: &Font| ScalerFont::unhinted(font.clone(), None).outline_source().is_some();
    let fonts = || (0..).map_while(|index| Font::new(file.clone(), index)).filter(can_draw);
    fonts().find(|font| full_name(font).is_some_and(|full| full == name)).or_else(|| fonts().next())
}

fn full_name(font: &Font) -> Option<String> {
    Some(font.names().get(NameId::FULL_NAME)?.english_or_first()?.name().chars().collect())
}

/// A sign of a font at its place in a line of text that begins at 0. Places count in the units of the font.
struct Glyph {
    id: GlyphId,
    /// How far it is from where the line has got to. Y goes up.
    offset: [i32; 2],
    /// How far the line goes on behind it.
    advance: i32,
}

/// A line of text in the order in which it is seen: the signs of each letter, such as the letter itself and its accents.
pub(super) struct Line(Vec<Vec<Glyph>>);

/// The finer typography, which the original doesn't have either. What a script can't be read without stays: signs that
/// join or change with their neighbours.
const UNWANTED: [&[u8; 4]; 4] = [b"kern", b"liga", b"clig", b"calt"];

/// Finds the signs for a text and their order, in which parts of it can go from right to left. If the font doesn't have
/// all characters, the ones that are missing are the error.
pub(super) fn line(font: &Font, text: &str) -> Result<Line, BTreeSet<char>> {
    let text: String = text.chars().filter(|character| !character.is_control()).collect();
    let paragraph = ParagraphBidiInfo::new(&text, None);
    let (levels, runs) = paragraph.visual_runs(0..text.len());
    let shaper = ShaperFont::new(font);
    let features = UNWANTED.map(|name| Feature::new(Tag::new(name), 0, ..));
    let (mut letters, mut missing) = (Vec::new(), BTreeSet::new());
    for run in runs {
        let is_backwards = levels[run.start].is_rtl();
        let mut parts = one_script(&text[run]);
        if is_backwards {
            parts.reverse();
        }
        for part in parts {
            let mut buffer = Buffer::new();
            buffer.push_str(part);
            buffer.set_direction(if is_backwards { Direction::RightToLeft } else { Direction::LeftToRight });
            buffer.guess_segment_properties();
            let is_shaped = shape(&shaper, &mut buffer, ShapeOptions::new().features(&features)).is_ok();
            if !is_shaped || buffer.glyph_infos().iter().any(|info| info.glyph_id == 0) {
                let (known, unknown): (Vec<_>, Vec<_>) =
                    part.chars().partition(|character| font.charmap().map_unicode(*character).is_some());
                // Where the font has each of them, but no sign for them together, all are named.
                missing.extend(if unknown.is_empty() { known } else { unknown });
                continue;
            }
            let mut last = None;
            for (info, place) in buffer.glyph_infos().iter().zip(buffer.glyph_positions()) {
                let id = GlyphId::new(info.glyph_id);
                let glyph = Glyph { id, offset: [place.x_offset, place.y_offset], advance: place.x_advance };
                if last.replace(info.cluster) != Some(info.cluster) {
                    letters.push(Vec::new());
                }
                if let Some(letter) = letters.last_mut() {
                    letter.push(glyph);
                }
            }
        }
    }
    if missing.is_empty() { Ok(Line(letters)) } else { Err(missing) }
}

/// Divides a text where another script begins, as each one has its own rules. Spaces, digits and accents belong to what
/// is before them.
fn one_script(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let (mut start, mut last) = (0, None);
    for (at, character) in text.char_indices() {
        let script = script(character.into());
        if matches!(script, Script::COMMON | Script::INHERITED | Script::UNKNOWN) {
            continue;
        }
        if last.replace(script).is_some_and(|last| last != script) {
            parts.push(&text[start..at]);
            start = at;
        }
    }
    parts.push(&text[start..]);
    parts
}

/// A letter at its place in a line of text that begins at 0. Y goes down.
pub(super) struct Letter {
    /// Its closed outlines, which consist of straight lines. What they go around in sum is filled.
    pub outlines: Vec<Vec<Vector>>,
    /// How high it is, including the bends of its curves.
    pub height: f64,
}

/// The letters of a text one after the other. A curve is divided until its control points are nearer to the straight
/// lines than `flatness`. The size is the one of the usual square of a letter.
pub(super) fn letters(
    font: &Font,
    line: &Line,
    size: u32,
    flatness: f64,
) -> impl Iterator<Item = Result<Letter, ScaleError>> {
    let scaled = ScalerFont::unhinted(font.clone(), Some(size as f32));
    let scale = f64::from(size) / f64::from(font.units_per_em());
    let mut from = 0.0;
    line.0.iter().map(move |glyphs| {
        let mut pen = Pen { from: [0.0; 2], flatness, outlines: Vec::new(), curve: Vec::new(), bends: Vec::new() };
        for glyph in glyphs {
            let [x, y] = glyph.offset.map(|offset| f64::from(offset) * scale);
            pen.from = [from + x, y];
            if let Some(outline) = scaled.outline(glyph.id) {
                outline.draw(DrawMemory::Scratch, &mut pen)?;
            }
            // The original has whole steps between letters, as on a screen.
            from += (f64::from(glyph.advance) * scale).round();
        }
        let bounds = Bounds::around(pen.outlines.iter().flatten().chain(&pen.bends).copied());
        Ok(Letter { outlines: pen.outlines, height: bounds.map_or(0.0, |bounds| bounds.size()[1]) })
    })
}

/// Turns what a font draws into straight lines.
struct Pen {
    /// Where the sign begins, with y going up.
    from: [f64; 2],
    flatness: f64,
    outlines: Vec<Vec<Vector>>,
    /// The place of the pen, then the points of the curve it draws.
    curve: Vec<Vector>,
    /// Where curves turn from up to down or back.
    bends: Vec<Vector>,
}

impl Pen {
    fn draw(&mut self, points: &[[f32; 2]]) {
        let [left, up] = self.from;
        self.curve.extend(points.iter().map(|[x, y]| Vector([left + f64::from(*x), -(up + f64::from(*y)), 0.0])));
        self.bends.extend(bends(&self.curve));
        if let Some(outline) = self.outlines.last_mut() {
            straighten(&self.curve, self.flatness, outline);
        }
        self.curve.drain(..self.curve.len() - 1);
    }
}

impl PathSink for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.outlines.push(Vec::new());
        self.curve.clear();
        self.draw(&[[x, y]]);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.draw(&[[x, y]]);
    }

    fn quad_to(&mut self, ax: f32, ay: f32, x: f32, y: f32) {
        self.draw(&[[ax, ay], [x, y]]);
    }

    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        self.draw(&[[ax, ay], [bx, by], [x, y]]);
    }

    fn close(&mut self) {}
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test may stop")]

    use super::*;

    /// The signs of a text as they are seen from left to right, letter by letter.
    fn signs(font: &Font, text: &str) -> Vec<Vec<u32>> {
        let line = line(font, text).unwrap_or_else(|missing| panic!("{missing:?}"));
        line.0.iter().map(|letter| letter.iter().map(|glyph| glyph.id.to_u32()).collect()).collect()
    }

    fn one(font: &Font, letter: &str) -> Vec<u32> {
        signs(font, letter).concat()
    }

    #[test]
    fn hebrew_goes_from_right_to_left() {
        let font = Font::new(&include_bytes!("../../tests/fonts/NotoSansHebrew-letters.ttf")[..], 0).unwrap();
        assert_eq!(signs(&font, "אבג"), [one(&font, "ג"), one(&font, "ב"), one(&font, "א")]);
    }

    #[test]
    fn arabic_letters_are_joined() {
        let font = Font::new(&include_bytes!("../../tests/fonts/NotoSansArabic-letters.ttf")[..], 0).unwrap();
        let word = signs(&font, "سلام");
        assert_eq!((word.len(), &word[0]), (4, &one(&font, "م")), "the last letter follows one that joins nothing");
        for (sign, letter) in word[1..].iter().zip(["ا", "ل", "س"]) {
            assert_ne!(*sign, one(&font, letter), "{letter} has another form beside its neighbours");
        }
    }

    #[test]
    fn a_letter_keeps_its_accents_and_nothing_else_is_joined() {
        let font = Fonts::default().get(Fonts::BUILT_IN).unwrap();
        assert_eq!(signs(&font, "x\u{323}\u{307}y").iter().map(Vec::len).collect::<Vec<_>>(), [3, 1]);
        assert_eq!(signs(&font, "->"), [one(&font, "-"), one(&font, ">")]);
        assert_eq!(one_script("A б1 вג"), ["A ", "б1 в", "ג"]);
    }
}
