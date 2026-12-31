use ldraw::{Colour, Paint, Palette};
use tools::{SettingValue, Start, Tool};

use crate::{Editor, Problem, Trial};

/// Reads a colour as people and browsers write it: a number, `0x2RRGGBB` or `#rrggbb`.
pub fn read_colour(text: &str) -> Option<Colour> {
    let text = text.trim();
    text.strip_prefix('#').map_or_else(|| Colour::parse(text), |digits| Colour::parse(&format!("0x2{digits}")))
}

/// All colours by name. Of those with the same name there is only the one with the lowest number.
pub fn colour_table(palette: &Palette) -> Vec<(u32, &Paint)> {
    let mut table: Vec<_> = palette.iter().collect();
    table.sort_by(|(a, one), (b, other)| (one.name.to_lowercase(), a).cmp(&(other.name.to_lowercase(), b)));
    table.dedup_by(|(_, next), (_, first)| next.name.eq_ignore_ascii_case(&first.name));
    table
}

/// The digits of a colour number that somebody types on the number block.
#[derive(Clone, Debug, Default)]
pub struct TypedColour(String);

impl TypedColour {
    /// Takes the next digit. The third one completes the number, which counts if there is such a colour.
    pub fn press(&mut self, digit: char, palette: &Palette) -> Option<u32> {
        self.0.push(digit);
        if self.0.len() < 3 {
            return None;
        }
        let code = std::mem::take(&mut self.0).parse().ok()?;
        palette.iter().any(|(known, _)| known == code).then_some(code)
    }

    /// Forgets the digits until now. Says whether there were any.
    pub fn clear(&mut self) -> bool {
        !std::mem::take(&mut self.0).is_empty()
    }
}

impl Editor {
    /// Gives everything that is selected a colour.
    pub fn colour_selection(&mut self, colour: Colour) -> Result<(), Problem> {
        let tool = Tool::named("colour").ok_or_else(|| Problem::UnknownCommand("colour".into()))?;
        self.apply_now(tool, [("colour".to_owned(), colour.write())].into()).map(drop)
    }
}

impl Trial {
    /// The colour that the tool uses, if it is one that others should go on with.
    pub(crate) fn colour(&self) -> Option<Colour> {
        let field = self.tool.fields.iter().find(|field| field.start == Some(Start::Colour))?;
        Colour::read(self.setup.get(field.id)?, &field.kind)
    }
}
