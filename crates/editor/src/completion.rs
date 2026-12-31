use std::ops::Range;

use ldraw::{Form, HeaderField, LICENCES, Meaning, Solid, SolidOperation, SolidSetting, categories};

use crate::Editor;

/// Something that can be written at a place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Suggestion {
    /// What gets written.
    pub text: String,
    /// What it is, in plain words.
    pub about: String,
}

impl Suggestion {
    fn new(text: impl Into<String>, about: impl Into<String>) -> Self {
        Self { text: text.into(), about: about.into() }
    }
}

/// What can be written at a place in a line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Completion {
    /// The bytes that give way: all of the word at the cursor, or of the line.
    pub place: Range<usize>,
    /// The best first.
    pub suggestions: Vec<Suggestion>,
}

/// Longer lists don't help.
const MOST: usize = 60;

/// Beginnings of lines and what they are for.
const LINES: &[(&str, &str)] = &[
    ("0 // ", "Remark"),
    ("0 // Needs work: ", "Remark about what is missing"),
    ("0 BFC CERTIFY CCW", "Corners go counter-clockwise around fronts"),
    ("0 BFC CERTIFY CW", "Corners go clockwise around fronts"),
    ("0 BFC NOCERTIFY", "Fronts aren't certain"),
    ("0 BFC INVERTNEXT", "Turn the next subpart inside out"),
    ("0 BFC NOCLIP", "Show both sides from here on"),
    ("0 BFC CLIP", "Show only fronts from here on"),
    ("0 BFC CLIP CCW", "Show only fronts, corners go counter-clockwise"),
    ("0 BFC CLIP CW", "Show only fronts, corners go clockwise"),
    ("0 BFC CCW", "Corners go counter-clockwise from here on"),
    ("0 BFC CW", "Corners go clockwise from here on"),
    ("1 16 0 0 0 1 0 0 0 1 0 0 0 1 ", "Subpart"),
    ("1 16 0 0 0 -1 0 0 0 1 0 0 0 1 ", "Subpart, mirrored"),
    ("2 24 0 0 0 1 0 0", "Edge"),
    ("3 16 0 0 0 1 0 0 0 0 1", "Triangle"),
    ("4 16 0 0 0 1 0 0 1 0 1 0 0 1", "Quad"),
    ("5 24 0 0 0 1 0 0 0 1 0 0 0 1", "Conditional line"),
    ("0 !TEXMAP FALLBACK", "What follows is for programs without pictures"),
    ("0 !TEXMAP END", "No picture from here on"),
    ("0 !: ", "Line for programs that know pictures only"),
    ("0 STEP", "Step of a building instruction"),
    ("0 !LPE TODO ", "Note for later"),
    ("0 !LPE VERTEX 0 0 0", "Single point"),
    ("0 !LPE CONST name = 1", "Name for a number"),
    ("0 !LPE DISTANCE 24 0 0 0 1 0 0", "Distance between two points"),
    ("0 !LPE PROTRACTOR 24 0 0 0 1 0 0 0 1 0", "Angle at the first point"),
    ("0 !LPE PNG 0 0 0 0 0 0 1 1 ", "Picture in the background: middle, angles, width and height"),
];

/// How a picture is put onto surfaces, and in words.
const PROJECTIONS: [(&str, &str); 3] = [
    ("PLANAR 0 0 0 1 0 0 0 0 1 ", "from a flat sheet"),
    ("CYLINDRICAL 0 1 0 0 0 0 0 0 1 360 ", "from a tube"),
    ("SPHERICAL 0 0 0 0 0 1 1 0 0 360 180 ", "from a ball"),
];

/// What a line about solid bodies is for.
const fn about(solid: &Solid) -> &'static str {
    match solid {
        Solid::Body { form, .. } => match form {
            Form::Cuboid => "Solid box",
            Form::Ellipsoid => "Solid ball",
            Form::RingedEllipsoid => "Solid ball, made of rings",
            Form::Quad => "Solid square, flat",
            Form::Cylinder => "Solid cylinder",
            Form::Circle => "Solid disc, flat",
            Form::Cone => "Solid cone",
            Form::Mesh => "Solid from the surfaces in the lines below",
            Form::Extrusion => "Solid along the lines below, drawn out",
        },
        Solid::Copy { .. } => "Moved copy of a solid",
        Solid::Combine { operation, .. } => match operation {
            SolidOperation::Union => "Two solids together",
            SolidOperation::Difference => "The first solid without the second",
            SolidOperation::Intersection => "Where two solids overlap",
        },
        Solid::Compile(_) => "Show a solid",
        Solid::Setting(setting) => match setting {
            SolidSetting::Quality(_) => "Edges of a circle, for the solids below",
            SolidSetting::PlaneDistance(_) => "How exactly solids are cut",
            SolidSetting::GapDistance(_) => "Solids: how close to an edge a corner counts as on it",
            SolidSetting::Straightness(_) => "Solids: how straight edges must be to become one",
            SolidSetting::JoinDistance(_) => "Solids: how close corners become one",
            SolidSetting::Raw => "Leave the triangles of solids as they are calculated",
            SolidSetting::Extrusion(_) => "How solids are drawn out",
        },
    }
}

/// What a kind of file can be, and in words.
pub const KINDS: [(&str, &str); 9] = [
    ("Unofficial_Part", "Part, unofficial"),
    ("Unofficial_Subpart", "Subpart, unofficial"),
    ("Unofficial_Primitive", "Primitive, unofficial"),
    ("Unofficial_8_Primitive", "Rough primitive, unofficial"),
    ("Unofficial_48_Primitive", "Fine primitive, unofficial"),
    ("Unofficial_Shortcut", "Shortcut, unofficial"),
    ("Unofficial_Part Alias", "Part under another number, unofficial"),
    ("Unofficial_Shortcut Alias", "Shortcut under another number, unofficial"),
    ("Unofficial_Part Flexible_Section", "Piece of a flexible part, unofficial"),
];

impl Editor {
    /// A history line of today, up to what was done.
    pub fn history_line(&self) -> String {
        let who = match (&*self.author.user, &*self.author.name) {
            ("", "") => String::new(),
            ("", name) => format!(" {{{name}}}"),
            (user, _) => format!(" [{user}]"),
        };
        format!("{} {}{who} ", HeaderField::History.start(), (self.today)())
    }

    /// Every line that can be begun, with all its known values.
    fn lines_to_write(&self) -> Vec<Suggestion> {
        let line =
            |field: HeaderField, value: &str, about: &str| Suggestion::new(format!("{} {value}", field.start()), about);
        let name = self.part().map(|part| part.name()).unwrap_or_default();
        let mut lines = vec![
            Suggestion::new(self.history_line(), "History, today"),
            line(HeaderField::Name, name, "File name"),
            line(HeaderField::Author, &self.author.to_string(), "Author"),
            line(HeaderField::Keywords, "", "Words to find the part by"),
            line(HeaderField::Help, "", "How to use the part"),
            line(HeaderField::CommandLine, "", "Options for old programs"),
            line(HeaderField::Preview, "16 0 0 0 1 0 0 0 1 0 0 0 1", "From where it looks best"),
        ];
        lines.extend(KINDS.map(|(kind, about)| line(HeaderField::Kind, kind, about)));
        lines.extend(LICENCES.map(|licence| line(HeaderField::Licence, licence, "Licence")));
        lines.extend(LINES.iter().map(|(text, about)| Suggestion::new(*text, *about)));
        for (start, about) in [("START", "Picture on what follows"), ("NEXT", "Picture on the next line only")] {
            let line = |(way, from)| Suggestion::new(format!("0 !TEXMAP {start} {way}"), format!("{about}, {from}"));
            lines.extend(PROJECTIONS.map(line));
        }
        lines.extend(Solid::usual().iter().map(|solid| Suggestion::new(solid.to_string(), about(solid))));
        lines.extend(categories().map(|category| line(HeaderField::Category, category, "Category")));
        lines
    }

    /// What can be written in a line of the part at a byte. `text` is the line as it is.
    pub fn complete(&self, position: usize, text: &str, column: usize) -> Completion {
        let before = text.get(..column).unwrap_or(text);
        let start = before.rfind(|c: char| c.is_ascii_whitespace()).map_or(0, |at| at + 1);
        let end =
            text[before.len()..].find(|c: char| c.is_ascii_whitespace()).map_or(text.len(), |at| before.len() + at);
        let word = before[start..].to_lowercase();
        let count = before[..start].split_ascii_whitespace().count();
        let first = text.split_ascii_whitespace().next().filter(|_| count > 0);
        let is_wanted = |suggestion: &str| suggestion.to_lowercase().contains(&word);
        let mut suggestions: Vec<Suggestion> = match (first, count) {
            (Some("1"), 14) => self.files(&word),
            (Some("1" | "2" | "3" | "4" | "5"), 1) => {
                let colours = self.palette().iter();
                let colours =
                    colours.map(|(code, paint)| Suggestion::new(code.to_string(), paint.name.replace('_', " ")));
                colours.filter(|colour| colour.text.starts_with(&word) || is_wanted(&colour.about)).collect()
            }
            (Some(kind @ ("1" | "2" | "3" | "4" | "5")), _) if !word.is_empty() && (kind != "1" || count < 14) => {
                let mut constants: Vec<Suggestion> = Vec::new();
                for line in self.part().into_iter().flat_map(|part| part.document().lines().take(position)) {
                    if let Meaning::Constant(constant) = line.meaning()
                        && is_wanted(&constant.name)
                    {
                        // The last value counts.
                        constants.retain(|known| known.text != constant.name);
                        constants.push(Suggestion::new(&*constant.name, &*constant.value));
                    }
                }
                constants
            }
            (Some("1" | "2" | "3" | "4" | "5"), _) => Vec::new(),
            _ => {
                let written = before.trim_start().to_lowercase();
                let mut lines = self.lines_to_write();
                // Words for what a line does find it too, so that nobody has to know how it begins.
                lines.retain(|line| {
                    let text = line.text.to_lowercase();
                    let is_begun = text.starts_with(&written) && text != written;
                    let is_named = text.contains(&written) || line.about.to_lowercase().contains(&written);
                    is_begun || first != Some("0") && is_named
                });
                lines.truncate(MOST);
                // What is only the beginning of a line keeps what is written behind it.
                let rest = text[if word.is_empty() { before.len() } else { end }..].trim_start();
                for line in lines.iter_mut().filter(|line| line.text.ends_with(' ')) {
                    line.text.push_str(rest);
                }
                let place = before.len() - before.trim_start().len()..text.len();
                return Completion { place, suggestions: lines };
            }
        };
        suggestions.truncate(MOST);
        Completion { place: start..end, suggestions }
    }

    /// Files whose name contains a text, those that begin with it first.
    fn files(&self, word: &str) -> Vec<Suggestion> {
        let word = word.replace('/', "\\");
        let names = self.library().files().map(|file| match file.path.strip_prefix("p/") {
            Some(name) => (name.replace('/', "\\"), "Primitive"),
            None => (file.path.strip_prefix("parts/").unwrap_or(&file.path).replace('/', "\\"), ""),
        });
        let mut found: Vec<Suggestion> =
            names.filter(|(name, _)| name.contains(&word)).map(|(name, about)| Suggestion::new(name, about)).collect();
        found.sort_by_cached_key(|file| (!file.text.starts_with(&word), file.text.len(), file.text.clone()));
        found.dedup();
        found.truncate(MOST);
        found
    }
}
