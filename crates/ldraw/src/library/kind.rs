use serde::{Deserialize, Serialize};

/// What sort of file something is. It decides the folder, how other files refer to it, and what its header says.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Kind {
    /// Something that can be bought.
    Part,
    /// A piece that several parts share.
    Subpart,
    /// A basic form.
    Primitive,
    /// A basic form with 48 instead of 16 segments.
    FinePrimitive,
    /// A basic form with 8 segments.
    CoarsePrimitive,
}

impl Kind {
    /// All of them, the most used first.
    pub const ALL: [Self; 5] = [Self::Part, Self::Subpart, Self::Primitive, Self::FinePrimitive, Self::CoarsePrimitive];

    /// The folder in a library.
    pub const fn folder(self) -> &'static str {
        match self {
            Self::Part => "parts",
            Self::Subpart => "parts/s",
            Self::Primitive => "p",
            Self::FinePrimitive => "p/48",
            Self::CoarsePrimitive => "p/8",
        }
    }

    /// What stands before the file name when others refer to it.
    pub const fn prefix(self) -> &'static str {
        match self {
            Self::Part | Self::Primitive => "",
            Self::Subpart => "s\\",
            Self::FinePrimitive => "48\\",
            Self::CoarsePrimitive => "8\\",
        }
    }

    /// What the header of a file that isn't released yet says.
    pub const fn header(self) -> &'static str {
        match self {
            Self::Part => "Unofficial_Part",
            Self::Subpart => "Unofficial_Subpart",
            Self::Primitive => "Unofficial_Primitive",
            Self::FinePrimitive => "Unofficial_48_Primitive",
            Self::CoarsePrimitive => "Unofficial_8_Primitive",
        }
    }

    /// Many of them, for people.
    pub const fn title(self) -> &'static str {
        match self {
            Self::Part => "Parts",
            Self::Subpart => "Subparts",
            Self::Primitive => "Primitives",
            Self::FinePrimitive => "Fine primitives",
            Self::CoarsePrimitive => "Coarse primitives",
        }
    }

    /// The kind of the files in the folder of a path, in any spelling.
    pub fn of_path(path: &str) -> Option<Self> {
        let folder = path.replace('\\', "/").to_ascii_lowercase();
        let (folder, _) = folder.rsplit_once('/')?;
        let ends =
            |kind: &Self| folder.strip_suffix(kind.folder()).is_some_and(|rest| rest.is_empty() || rest.ends_with('/'));
        Self::ALL.into_iter().filter(ends).max_by_key(|kind| kind.folder().len())
    }

    /// The kind that a header line names, for example `0 !LDRAW_ORG Unofficial_Subpart`.
    pub fn of_header(line: &str) -> Option<Self> {
        let mut words = line.split_ascii_whitespace();
        if words.next() != Some("0") || words.next() != Some("!LDRAW_ORG") {
            return None;
        }
        let word = words.next()?;
        let word = word.strip_prefix("Unofficial_").unwrap_or(word);
        match word {
            "Part" | "Shortcut" => Some(Self::Part),
            _ => Self::ALL.into_iter().find(|kind| kind.header().strip_prefix("Unofficial_") == Some(word)),
        }
    }

    /// The path of a file with this name.
    pub fn path(self, name: &str) -> String {
        format!("{}/{name}", self.folder())
    }

    /// Whether it is one of the basic forms.
    pub const fn is_primitive(self) -> bool {
        matches!(self, Self::Primitive | Self::FinePrimitive | Self::CoarsePrimitive)
    }
}
