use ldraw::{Colour, Document, Meaning};
use serde::{Deserialize, Serialize};
use tools::{Kind, SettingValue};

use crate::file_content;

/// The colours that the user has at hand.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnColours(pub Vec<Colour>);

impl Default for OwnColours {
    /// 0 to 16, with 72 in place of 8.
    fn default() -> Self {
        Self((0..=16).map(|code| Colour::Code(if code == 8 { 72 } else { code })).collect())
    }
}

/// Their numbers with spaces between them.
impl SettingValue for OwnColours {
    fn write(&self) -> String {
        self.0.iter().map(ToString::to_string).collect::<Vec<_>>().join(" ")
    }

    fn read(text: &str, _: &Kind) -> Option<Self> {
        text.split_whitespace().map(Colour::parse).collect::<Option<Vec<_>>>().map(Self::of)
    }
}

impl OwnColours {
    /// Most colours that fit the bar.
    pub const MOST: u8 = 100;

    /// As a file. It is a part with a square in each colour, so that every program shows them.
    pub fn to_file(&self) -> Vec<u8> {
        let line = |(at, colour)| format!("1 {colour} {} 0 0 1 0 0 0 1 0 0 0 1 rect.dat", 2 * at);
        file_content(&Document::parse(&self.0.iter().enumerate().map(line).collect::<Vec<_>>().join("\n")))
    }

    /// The colours of all references in such a file.
    pub fn in_file(file: &[u8]) -> Vec<Colour> {
        let document = Document::read(file);
        let colours = document.lines().filter_map(|line| match line.meaning() {
            Meaning::Reference(reference) => Some(reference.colour),
            _ => None,
        });
        colours.collect()
    }

    /// These colours, as far as there is room for them.
    pub fn of(mut colours: Vec<Colour>) -> Self {
        colours.truncate(Self::MOST.into());
        Self(colours)
    }

    /// Sets how many there are. New places get what is usual there.
    pub fn resize(&mut self, size: usize) {
        let usual = Self::default().0;
        let more = (self.0.len()..size).map(|at| usual.get(at).copied().unwrap_or(Colour::MAIN));
        self.0.extend(more);
        self.0.truncate(size);
    }
}
