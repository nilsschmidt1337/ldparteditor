use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::check::Subject;
use crate::issue::{Detail, Issue, IssueKind};
use crate::meaning::{Facing, Meaning};
use crate::table::table;
use crate::{Change, Document, Edit, FileKey, Layer, LineId, Place};

/// The licences of the library, first the usual one. The last two are for old parts only.
pub const LICENCES: [&str; 5] = [
    "Licensed under CC BY 4.0 : see CAreadme.txt",
    "Licensed under CC BY 2.0 and CC BY 4.0 : see CAreadme.txt",
    "Marked with CC0 1.0 : see CAreadme.txt",
    "Redistributable under CCAL version 2.0 : see CAreadme.txt",
    "Not redistributable : see NonCAreadme.txt",
];

/// The categories that the library accepts for new parts.
pub fn categories() -> impl Iterator<Item = &'static str> {
    const ALL: &str = "\
        Animal, Antenna, Arch, Arm, Bar, Baseplate, Belville, Boat, Bracket, Brick, Car, Clikits, Cockpit, Cone, \
        Constraction, Constraction Accessory, Container, Conveyor, Crane, Cylinder, Dish, Door, Duplo, Electric, \
        Exhaust, Fence, Figure, Figure Accessory, Flag, Flexible, Freestyle, Garage, Glass, Helper, Hinge, Homemaker, \
        Hose, Ladder, Magnet, Minifig Accessory, Minifig Arm, Minifig Assembly, Minifig Body, Minifig Footwear, \
        Minifig Hand, Minifig Head, Minifig Headwear, Minifig Hips, Minifig Hipwear, Minifig Leg, Minifig Lower, \
        Minifig Neckwear, Minifig Torso, Minifig Upper, Modulex, Monorail, Moved, Mursten, Obsolete, Panel, Plane, \
        Plant, Plate, Platform, Propeller, Quatro, Rack, Roadsign, Rock, Scala, Screw, Sheet Cardboard, Sheet Fabric, \
        Sheet Plastic, Slope, Sphere, Staircase, Sticker, Sticker Shortcut, String, Support, Tail, Tap, Technic, Tile, \
        Tipper, Tractor, Trailer, Train, Turntable, Tyre, Vehicle, Wedge, Wheel, Winch, Window, Windscreen, Wing, Znap";
    ALL.split(", ")
}

/// How many lines of a [`HeaderField`] there may be.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Count {
    One,
    AtMostOne,
    Any,
}

use Count::{Any, AtMostOne, One};

table! {
    /// One kind of line in the header of a part, in the order the library wants.
    pub enum HeaderField {
        /// How its lines begin.
        pub start: &'static str,
        /// Lines of the same block have no empty line between them.
        block: u8,
        count: Count,
    }
    Title "title", "0", 0, One;
    Name "file name", "0 Name:", 0, One;
    Author "author", "0 Author:", 0, One;
    Kind "kind of file", "0 !LDRAW_ORG", 0, One;
    Licence "licence", "0 !LICENSE", 0, One;
    Help "help", "0 !HELP", 1, Any;
    Facing "direction of the corners", "0 BFC", 2, One;
    Category "category", "0 !CATEGORY", 3, AtMostOne;
    Keywords "keyword line", "0 !KEYWORDS", 3, Any;
    CommandLine "command line", "0 !CMDLINE", 3, AtMostOne;
    Preview "preview", "0 !PREVIEW", 3, AtMostOne;
    History "history", "0 !HISTORY", 4, Any;
    Comment "remark", "0 //", 5, Any;
}

impl HeaderField {
    /// Whether there may be several lines of it.
    pub fn repeats(self) -> bool {
        self.count() == Any
    }

    /// The line that says this.
    pub fn line(self, value: &str) -> String {
        format!("{} {}", self.start(), value.trim()).trim_end().to_owned()
    }

    /// Which line of the header a comment is. Only the first line can be the title.
    fn of(words: &[&str], is_first: bool) -> Option<Self> {
        let start = words[..words.len().min(2)].join(" ");
        let mut known = Self::ALL.iter().copied().filter(|field| !matches!(field, Self::Title | Self::Facing));
        match &*start {
            "0 /" => Some(Self::Comment),
            _ => known.find(|field| field.start() == start).or(is_first.then_some(Self::Title)),
        }
    }
}

/// One line of a header.
#[derive(Clone, Debug)]
struct Entry {
    /// Nothing if it isn't part of a header.
    field: Option<HeaderField>,
    line: LineId,
    position: usize,
    value: String,
}

/// The lines at the top of a part that tell about it: all up to the first that draws something.
#[derive(Clone, Debug, Default)]
pub struct Header(Vec<Entry>);

impl Header {
    /// Finds the header.
    pub fn read(document: &Document) -> Self {
        let mut entries: Vec<Entry> = Vec::new();
        for (position, line) in document.lines().enumerate() {
            let words: Vec<&str> = line.text().split_ascii_whitespace().collect();
            let field = match line.meaning() {
                Meaning::Blank | Meaning::InvertNext | Meaning::Facing(Facing { certified: None, .. }) => continue,
                Meaning::Facing(_) => Some(HeaderField::Facing),
                Meaning::Comment if matches!(words.get(1), Some(&"!LPE" | &"!COLOUR")) => continue,
                Meaning::Comment if words.len() == 1 && !entries.is_empty() => continue,
                Meaning::Comment => HeaderField::of(&words, entries.is_empty()),
                _ => break,
            };
            let value = match field {
                // The title keeps its spaces, which line up sizes.
                Some(HeaderField::Title) => line.text().trim_start().trim_start_matches('0').trim().to_owned(),
                Some(_) => words[2..].join(" "),
                None => words[1..].join(" "),
            };
            entries.push(Entry { field, line: line.id(), position, value });
        }
        Self(entries)
    }

    /// What the lines of a field say.
    pub fn values(&self, field: HeaderField) -> impl Iterator<Item = &str> {
        self.entries(field).map(|entry| &*entry.value)
    }

    fn entries(&self, field: HeaderField) -> impl Iterator<Item = &Entry> {
        self.0.iter().filter(move |entry| entry.field == Some(field))
    }

    /// The one line that counts for a field: the first that is right, or just the first.
    fn main(&self, field: HeaderField) -> Option<&Entry> {
        self.entries(field).find(|entry| is_valid(field, &entry.value)).or_else(|| self.entries(field).next())
    }

    /// The Edit that lets a field say something else. New lines go to their place in the header; without values, the
    /// lines go away, with the empty line behind them if there is one before them too.
    pub fn set(&self, document: &Document, field: HeaderField, values: &[String]) -> Edit {
        let old: Vec<LineId> = self.entries(field).map(|entry| entry.line).collect();
        let replaced = old.iter().zip(values).map(|(line, value)| Change::Replace(*line, field.line(value)));
        let removed: Vec<LineId> = old.iter().skip(values.len()).copied().collect();
        let is_blank = |at: usize| document.line_at(at).is_some_and(|line| *line.meaning() == Meaning::Blank);
        let (mut spare, mut is_gap) = (Vec::new(), false);
        for (at, line) in document.lines().enumerate() {
            if removed.contains(&line.id()) {
                is_gap |= at > 0 && is_blank(at - 1);
            } else {
                spare.extend((is_gap && is_blank(at)).then(|| line.id()));
                is_gap = false;
            }
        }
        let removed = removed.into_iter().chain(spare).map(Change::Remove);
        let mut changes: Vec<Change> = replaced.chain(removed).collect();
        if values.len() > old.len() {
            let mut texts: Vec<String> = values[old.len()..].iter().map(|value| field.line(value)).collect();
            let is_other = |entry: &Entry| entry.field.is_none_or(|other| other.block() != field.block());
            let before = self.0.iter().rfind(|entry| entry.field.is_some_and(|other| other <= field));
            let next = before.map_or(0, |entry| entry.position + 1);
            if before.is_some_and(is_other) {
                texts.insert(0, String::new());
            }
            let is_text = document.line_at(next).is_some_and(|line| *line.meaning() != Meaning::Blank);
            if is_text && self.0.iter().find(|entry| entry.position == next).is_none_or(is_other) {
                texts.push(String::new());
            }
            changes.push(Change::Insert(before.map_or(Place::Start, |entry| Place::After(entry.line)), texts));
        }
        Edit { changes }
    }

    /// The Edit that puts all lines of the header in their order. What isn't part of it stays behind it.
    fn in_order(&self, document: &Document) -> Edit {
        let (Some(first), Some(last)) = (self.0.first(), self.0.last()) else { return Edit::default() };
        let mut entries: Vec<&Entry> = self.0.iter().collect();
        entries.sort_by_key(|entry| {
            let date = if entry.field == Some(HeaderField::History) { date(&entry.value) } else { "" };
            (entry.field.is_none(), entry.field, date)
        });
        let text = |position| document.line_at(position).map_or("", |line| line.text());
        let mut texts: Vec<&str> = Vec::new();
        for same in entries.chunk_by(|a, b| a.field.map(HeaderField::block) == b.field.map(HeaderField::block)) {
            texts.extend((!texts.is_empty()).then_some(""));
            texts.extend(same.iter().map(|entry| text(entry.position)));
        }
        // Lines in between that the header knows nothing of, such as further BFC lines.
        let range = first.position..last.position + 1;
        let is_known = |at: &usize| self.0.iter().any(|entry| entry.position == *at);
        texts.extend(range.clone().filter(|at| !is_known(at)).map(text).filter(|text| !text.trim().is_empty()));
        document.splice(range, &texts)
    }
}

fn date(history: &str) -> &str {
    history.split(' ').next().unwrap_or_default()
}

table! {
    /// What kinds of files the library has.
    enum Base {
        /// The folder in front of its name.
        folder: &'static str,
    }
    Part "Part", "";
    Subpart "Subpart", "s\\";
    Primitive "Primitive", "";
    RoughPrimitive "8_Primitive", "8\\";
    FinePrimitive "48_Primitive", "48\\";
}

impl Base {
    /// What the name of a file says about it.
    fn of_name(name: &str, file: Option<&FileKey>) -> Option<Self> {
        let name = name.to_lowercase().replace('/', "\\");
        let is_in = |base: &Self| !base.folder().is_empty() && name.starts_with(base.folder());
        if let Some(base) = Self::ALL.iter().copied().find(is_in) {
            return Some(base);
        }
        if file.is_some_and(|file| file.path.starts_with("p/") || file.path.contains("/p/")) {
            return Some(Self::Primitive);
        }
        // 3001s01.dat
        let stem = name.strip_suffix(".dat")?;
        let number = stem.trim_end_matches(|c: char| c.is_ascii_digit());
        let part = number.strip_suffix('s').filter(|_| stem.len() - number.len() > 1)?;
        (part.chars().count() > 1 && !part.ends_with('p')).then_some(Self::Subpart)
    }
}

const UNOFFICIAL: &str = "Unofficial_";
/// Words with which the release begins in the value of `0 !LDRAW_ORG`.
const RELEASES: [&str; 2] = ["ORIGINAL", "UPDATE"];

/// The value of `0 !LDRAW_ORG`.
struct Kind {
    base: Base,
    is_unofficial: bool,
    is_released: bool,
}

impl Kind {
    fn read(value: &str) -> Option<Self> {
        let is_unofficial = value.starts_with(UNOFFICIAL);
        let mut words = value.strip_prefix(UNOFFICIAL).unwrap_or(value).split(' ');
        let word = words.next().map(|word| if word == "Shortcut" { "Part" } else { word })?;
        let base = Base::ALL.iter().copied().find(|base| base.words() == word)?;
        let rest = words.skip_while(|word| matches!(*word, "Alias" | "Flexible_Section" | "Physical_Colour"));
        let is_released = match rest.collect::<Vec<_>>()[..] {
            [] => false,
            ["ORIGINAL"] | ["UPDATE", _] => true,
            _ => return None,
        };
        Some(Self { base, is_unofficial, is_released })
    }
}

fn is_author(value: &str) -> bool {
    match value.split_once('[') {
        None => !value.is_empty() && !value.contains(']'),
        Some((name, user)) => {
            (name.is_empty() || name.ends_with(' '))
                && user.strip_suffix(']').is_some_and(|user| !user.is_empty() && !user.contains(['[', ']']))
        }
    }
}

/// Whether the library accepts what a field says.
fn is_valid(field: HeaderField, value: &str) -> bool {
    match field {
        HeaderField::Title => !value.is_empty(),
        HeaderField::Name => value.len() > ".dat".len() && value.ends_with(".dat"),
        HeaderField::Author => is_author(value),
        HeaderField::Kind => Kind::read(value).is_some(),
        HeaderField::Licence => LICENCES.contains(&value),
        _ => true,
    }
}

/// The name at the end of a path.
fn bare(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or_default()
}

/// Finds what is wrong with the header.
pub(crate) fn check(subject: &Subject<'_>) -> Vec<Issue> {
    let header = Header::read(subject.document);
    let is_absent = |field: &HeaderField| field.count() == One && header.entries(*field).next().is_none();
    let missing = HeaderField::ALL.iter().copied().filter(is_absent);
    let mut issues: Vec<Issue> =
        missing.map(|field| Issue { kind: IssueKind::Missing, line: None, detail: Detail::Field(field) }).collect();
    let (mut seen, mut last) = (BTreeSet::new(), None);
    for (at, entry) in header.0.iter().enumerate() {
        let mut add = |kind, detail| issues.push(Issue::at(entry.line, kind, detail));
        let Some(field) = entry.field else {
            add(IssueKind::StrayLine, Detail::None);
            continue;
        };
        let has_same = !seen.insert(field);
        let before = at.checked_sub(1).map(|at| &header.0[at]).filter(|before| before.field == Some(field));
        if !field.repeats() && header.main(field).is_some_and(|main| main.line != entry.line) {
            add(IssueKind::Double, Detail::Field(field));
            continue;
        }
        if has_same && before.is_none() {
            add(IssueKind::Split, Detail::Field(field));
        } else if last > Some(field) {
            add(IssueKind::Misplaced, Detail::Field(field));
        }
        if !is_valid(field, &entry.value) {
            add(IssueKind::Invalid, Detail::Field(field));
        }
        if field == HeaderField::History && before.is_some_and(|before| date(&entry.value) < date(&before.value)) {
            add(IssueKind::HistoryOrder, Detail::None);
        }
        last = last.max(Some(field));
    }
    if let Some(name) = header.main(HeaderField::Name).filter(|name| is_valid(HeaderField::Name, &name.value)) {
        let file = bare(subject.name).to_lowercase();
        if !file.is_empty() && bare(&name.value).to_lowercase() != file {
            issues.push(Issue::at(name.line, IssueKind::NameUnlikeFile, Detail::Text(file)));
        }
    }
    let Some((entry, kind)) = header.main(HeaderField::Kind).and_then(|entry| Some((entry, Kind::read(&entry.value)?)))
    else {
        return issues;
    };
    let mut add = |is_wrong: bool, entry: &Entry, kind| {
        issues.extend(is_wrong.then(|| Issue::at(entry.line, kind, Detail::None)));
    };
    let is_official = subject.file.is_some_and(|file| file.layer == Layer::Official);
    add(!kind.is_unofficial && !is_official, entry, IssueKind::NotUnofficial);
    add(kind.is_unofficial && kind.is_released, entry, IssueKind::ReleasedUnofficial);
    let name = header.main(HeaderField::Name);
    let named = Base::of_name(name.map_or(subject.name, |name| &name.value), subject.file);
    let fits = match named {
        None => matches!(kind.base, Base::Part | Base::Primitive),
        // Primitives of other sizes that everything uses are among the usual ones.
        Some(Base::Primitive) => !matches!(kind.base, Base::Part | Base::Subpart),
        Some(named) => named == kind.base,
    };
    add(!fits, entry, IssueKind::KindUnlikeName);
    if let Some(name) = name {
        add(!fits && named != Some(Base::Primitive), name, IssueKind::NameUnlikeKind);
    }
    if let Some(title) = header.main(HeaderField::Title).filter(|_| kind.base == Base::Subpart) {
        add(!title.value.starts_with('~') || title.value.starts_with("~~"), title, IssueKind::Tilde);
    }
    issues
}

/// The Edit that repairs something [`check`] found. Nothing for the author if nobody said who that is.
pub(crate) fn repair(issue: &Issue, subject: &Subject<'_>) -> Edit {
    let header = Header::read(subject.document);
    let value = |field| header.main(field).map_or("", |entry| &entry.value);
    let kind = value(HeaderField::Kind);
    let folder = Kind::read(kind).map_or("", |kind| kind.base.folder());
    let named = || Base::of_name(value(HeaderField::Name), subject.file).unwrap_or(Base::Part).words();
    let (field, text) = match (issue.kind, &issue.detail) {
        (IssueKind::Missing | IssueKind::Invalid, Detail::Field(field)) => {
            let author = subject.author;
            let usual = match field {
                HeaderField::Name => {
                    let name = bare(subject.name);
                    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem).to_lowercase();
                    format!("{folder}{}.dat", if stem.is_empty() { "new" } else { &stem })
                }
                HeaderField::Author if author.to_string().is_empty() => return Edit::default(),
                HeaderField::Author => author.to_string(),
                HeaderField::Kind => format!("{UNOFFICIAL}{}", named()),
                HeaderField::Licence if author.licence.is_empty() => LICENCES[0].to_owned(),
                HeaderField::Licence => author.licence.clone(),
                HeaderField::Facing => "CERTIFY CCW".to_owned(),
                _ => "Title".to_owned(),
            };
            (*field, usual)
        }
        (IssueKind::NotUnofficial | IssueKind::ReleasedUnofficial, _) => {
            let words = kind.strip_prefix(UNOFFICIAL).unwrap_or(kind).split(' ');
            let words: Vec<&str> = words.take_while(|word| !RELEASES.contains(word)).collect();
            (HeaderField::Kind, format!("{UNOFFICIAL}{}", words.join(" ")))
        }
        (IssueKind::KindUnlikeName, _) => {
            let word = kind.strip_prefix(UNOFFICIAL).unwrap_or(kind).split(' ').next().unwrap_or_default();
            (HeaderField::Kind, kind.replacen(word, named(), 1))
        }
        (IssueKind::NameUnlikeFile, Detail::Text(file)) => {
            let written = value(HeaderField::Name);
            (HeaderField::Name, format!("{}{file}", written.strip_suffix(bare(written)).unwrap_or_default()))
        }
        (IssueKind::NameUnlikeKind, _) => (HeaderField::Name, format!("{folder}{}", bare(value(HeaderField::Name)))),
        (IssueKind::Tilde, _) => {
            (HeaderField::Title, format!("~{}", value(HeaderField::Title).trim_start_matches('~')))
        }
        (IssueKind::Misplaced | IssueKind::Split | IssueKind::HistoryOrder, _) => {
            return header.in_order(subject.document);
        }
        _ => return Edit::default(),
    };
    match issue.line {
        Some(line) => Change::Replace(line, field.line(&text)).into(),
        None => header.set(subject.document, field, &[text]),
    }
}
