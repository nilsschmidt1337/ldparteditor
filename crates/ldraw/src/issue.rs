use serde::{Deserialize, Serialize};

use crate::table::table;
use crate::{Document, HeaderField, LineId};

/// How bad an [`Issue`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// Something isn't drawn, or not as meant.
    Error,
    /// It works here, but not everywhere or not well.
    Warning,
    /// The library wants it written in another way.
    Hint,
}

/// What can be done about an [`Issue`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Repair {
    /// Only a person can tell.
    None,
    /// The words for a repair that only takes away what nobody sees.
    Safe(&'static str),
    /// The words for a repair after which something is gone that somebody may want. "Fix all" leaves it out.
    Loses(&'static str),
}

impl Repair {
    /// The words for it, if there is one.
    pub const fn words(self) -> Option<&'static str> {
        match self {
            Self::None => None,
            Self::Safe(words) | Self::Loses(words) => Some(words),
        }
    }
}

use Repair::{Loses, None as Nothing, Safe};
use Severity::{Error, Hint, Warning};

table! {
    /// What is wrong, in the order in which it is listed and repaired. `{}` stands where the [`Detail`] goes. Every kind
    /// has one meaning and one repair.
    pub enum IssueKind {
        /// The codes that the original program has for it.
        pub formerly: &'static str,
        /// How bad it is.
        pub severity: Severity,
        /// What can be done about it.
        pub repair: Repair,
    }
    NoLineType "This isn't a line of a part file", "E0D", Error, Loses("Remove");
    UnknownLineType "There is no line type {}", "E99", Error, Nothing;
    WordCount "The line has {} values", "E47", Error, Loses("Make it fit");
    Colour "There is no such colour", "E99", Error, Nothing;
    Number "Something here isn't a number", "E99", Error, Nothing;
    TooFar "A number here is larger than 1,000,000, so it can't be drawn", "E99", Error, Nothing;
    Slash "File names have \\ and not /", "E05", Error, Safe("Use \\");
    Circular "This file uses itself", "E01", Error, Loses("Remove");
    Flattened "The matrix leaves nothing of the subpart", "E02", Error, Safe("Restore the lost axis");
    MissingFile "The file {} is neither in the project nor in the library", "E01", Error, Loses("Remove");
    MissingInside "It needs the file {}, which is neither in the project nor in the library", "", Error, Nothing;
    Moved "This file has moved", "E2A", Error, Safe("Use the new file");
    SamePoints "Two of its points are the same", "E0D", Error, Safe("Remove");
    SameControls "Both control points are the same, so it always shows", "E05", Error, Safe("Make it an edge");
    CornersInLine "All corners are on one line", "E01", Error, Safe("Remove");
    SameCorners "Two of its corners are the same", "E44", Error, Safe("Leave one out");
    Crossed "Its edges cross", "E41 E42", Error, Safe("Uncross");
    Concave "One corner points inwards", "E04", Error, Safe("Split in two");
    Bent "It is bent by {}°", "E24", Error, Safe("Split in two");
    FlatCorner "Three corners are on one line", "E34", Error, Safe("Make triangles");
    InvertsNothing "No subpart follows that it could turn inside out", "E0D", Error, Safe("Remove");
    InvertsFlat "A flat subpart can't be turned inside out", "E0A E0B E0C", Error, Safe("Mirror it instead");
    Texture "The texture command has a mistake", "E99", Error, Nothing;
    Unended "This has no end. What follows isn't as it should be", "", Error, Safe("End it");
    Unbegun "Nothing began that this could end", "", Error, Safe("Remove");
    Command "The command has a mistake", "", Error, Nothing;
    UnknownSolid "There is no solid {} above", "", Error, Nothing;
    UnnamedPicture "The picture has no name", "E99", Error, Nothing;
    Copy "The same is already on line {}", "E01", Error, Safe("Remove copy");
    NeverSeen "Its control points are on opposite sides, so it never shows", "E01", Error, Safe("Remove");
    InliningTrace "A trace of inlining", "W01", Warning, Safe("Remove");
    MissingPicture "There is no picture {} here", "", Warning, Nothing;
    BrokenPicture "The picture {} can't be shown. Only simple PNG files can", "", Warning, Nothing;
    NameWithSpace "The file name has a space", "W01", Warning, Nothing;
    OwnCommand "Other programs don't know this command", "W0D", Warning, Loses("Remove");
    ToDo "To do: {}", "WFF", Warning, Loses("Done");
    OwnPoint "A single point at {}", "WFE", Warning, Loses("Remove");
    Constant "Other programs don't know the name {}", "WC0", Warning, Loses("Write the value");
    CertifiesClipping "CERTIFY doesn't belong here", "W0B W0C", Warning, Safe("Take it out");
    Clockwise "Corners should go counter-clockwise around the front", "W99", Warning, Nothing;
    MixedColour "The colour is mixed from two others", "WDC", Warning, Safe("Write the mix");
    UpperCase "File names have small letters only", "WCC", Warning, Safe("Use small letters");
    StretchedFlat "A flat subpart is stretched along {}, where it has no size", "W02 W03 W04", Warning,
        Safe("Don't stretch");
    EmptyFile "The file draws nothing", "WEF", Warning, Nothing;
    SlightlyBent "It is bent by {}°", "W24", Warning, Safe("Split in two");
    Exponent "A number is written with an exponent", "HFE", Hint, Safe("Write it out");
    CommentStroke "Comments begin with //", "HC0", Hint, Safe("Use //");
    EdgeColour "Edges have colour 24", "HC1", Hint, Safe("Use 24");
    FaceColour "Only edges have colour 24", "HC2", Hint, Safe("Use 16");
    UnfinishedSolid "Other programs can't show the solid {}", "H42", Hint, Nothing;
    Missing "There is no {}", "H00 H10 H20 H30 H40 H60", Hint, Safe("Add");
    Invalid "This isn't a valid {}", "H10 H20 H30 H40", Hint, Safe("Correct it");
    Double "There is another {}", "H11 H21 H33 H41 H61 H71 H91 H93", Hint, Safe("Remove");
    StrayLine "This doesn't belong in the header", "H02", Hint, Safe("Make it a comment");
    NotUnofficial "A changed part is unofficial until it is reviewed", "H31", Hint, Safe("Mark as unofficial");
    ReleasedUnofficial "An unofficial part belongs to no release", "H32", Hint, Safe("Take it out");
    KindUnlikeName "The kind doesn't go with the file name", "H33", Hint, Safe("Change the kind");
    NameUnlikeKind "The file name doesn't go with the kind", "H34", Hint, Safe("Change the name");
    NameUnlikeFile "The file has another name, {}", "", Hint, Safe("Use it");
    Tilde "The title of a subpart begins with one ~", "HD3", Hint, Safe("Use one ~");
    Misplaced "The {} stands in the wrong place", "H12 H22 H34 H42 H52 H62 H72 H82 H92 H94 HA2 HB2", Hint,
        Safe("Put in order");
    Split "The {} is in several places", "H51 H81 HA1 HB1", Hint, Safe("Put in order");
    HistoryOrder "This is older than the line before", "HA3", Hint, Safe("Sort by date");
}

/// What else there is to say about an [`Issue`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Detail {
    /// Nothing.
    #[default]
    None,
    /// A name, a number or a text.
    Text(String),
    /// The line that says the same.
    Line(LineId),
    /// The axis with this number.
    Axis(usize),
    /// The corner with this number has to change places with the next one.
    Swap(usize),
    /// The line of the header.
    Field(HeaderField),
}

/// Something that is wrong with a part, or could be better.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Issue {
    /// What it is.
    pub kind: IssueKind,
    /// Where it is. Nothing if a line is missing.
    pub line: Option<LineId>,
    /// What else there is to say.
    pub detail: Detail,
}

impl Issue {
    pub(crate) const fn at(line: LineId, kind: IssueKind, detail: Detail) -> Self {
        Self { kind, line: Some(line), detail }
    }

    /// What people read. `document` is the one it was found in.
    pub fn words(&self, document: &Document) -> String {
        let detail = match &self.detail {
            Detail::None | Detail::Swap(_) => String::new(),
            Detail::Text(text) => text.clone(),
            Detail::Line(line) => (document.position(*line).unwrap_or_default() + 1).to_string(),
            Detail::Axis(axis) => ["X", "Y", "Z"][*axis].to_owned(),
            Detail::Field(field) => field.words().to_owned(),
        };
        self.kind.words().replace("{}", &detail)
    }
}
