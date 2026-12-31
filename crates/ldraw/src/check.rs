use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;
use std::sync::Arc;

use decimal::Decimal;
use mesh::{Scalar, Vector, VertexKey};
use serde::{Deserialize, Serialize};

use crate::facts::{Facts, KnownFiles};
use crate::header::{self, LICENCES};
use crate::issue::{Detail, Issue, IssueKind};
use crate::library::Found;
use crate::meaning::{Fault, Meaning, Reference, Shape, ShapeKind, tidy};
use crate::outline::Drawn;
use crate::solid::Solid;
use crate::texture::{FoundPicture, TextureLine, picture_files};
use crate::words::without_exponents;
use crate::{Colour, Document, FileKey, Library, Line, LineId, Palette};

/// Points closer than this are the same.
const SAME: f64 = 0.0001;
/// Corners with a smaller or larger angle are on one line.
pub const STRAIGHT: std::ops::RangeInclusive<f64> = 0.025..=179.9;
/// How far the length of an axis may be from 1 before it counts as stretched.
const STRETCHED: f64 = 1e-6;

/// How much a quad may be bent, in degrees between its two halves.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Limits {
    /// More than this is worth a warning.
    pub warning: f64,
    /// More than this is an error.
    pub error: f64,
}

impl Default for Limits {
    fn default() -> Self {
        Self { warning: 1.0, error: 3.0 }
    }
}

impl Limits {
    /// The angles that make sense as a limit.
    pub const RANGE: std::ops::RangeInclusive<f64> = 0.01..=179.9999;
}

/// Who changes a part. New lines of the header take it from here.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Author {
    /// The name in life.
    pub name: String,
    /// The name on ldraw.org.
    pub user: String,
    /// The text of the licence, or nothing for the usual one.
    pub licence: String,
}

impl Default for Author {
    fn default() -> Self {
        Self { name: String::new(), user: String::new(), licence: LICENCES[0].to_owned() }
    }
}

impl fmt::Display for Author {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let space = if self.name.is_empty() { "" } else { " " };
        f.write_str(&self.name)?;
        if self.user.is_empty() { Ok(()) } else { write!(f, "{space}[{}]", self.user) }
    }
}

/// A part and what is needed to judge it.
#[derive(Clone, Copy, Debug)]
pub struct Subject<'a> {
    /// The part.
    pub document: &'a Document,
    /// The name of its file.
    pub name: &'a str,
    /// Where it is in the library, if it is there.
    pub file: Option<&'a FileKey>,
    /// The files it uses. What isn't loaded yet isn't judged yet.
    pub library: &'a Arc<Library>,
    /// The colours that exist.
    pub palette: &'a Arc<Palette>,
    /// How much quads may be bent.
    pub limits: Limits,
    /// Who changes it.
    pub author: &'a Author,
}

/// What makes two lines draw the same. The colour makes no difference.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Content {
    Shape(ShapeKind, Vec<VertexKey>),
    Reference(String, Box<[Decimal]>),
}

/// Everything that is wrong with a part. It follows the part: after a change, only what depends on it is looked at
/// again, so that it keeps up with typing in the largest parts.
#[derive(Clone, Debug, Default)]
pub struct Checks {
    seen: Option<Seen>,
    issues: Arc<[Issue]>,
    files: KnownFiles,
    /// What is wrong with single lines.
    own: BTreeMap<LineId, Vec<(IssueKind, Detail)>>,
    /// The lines that draw something, by what they draw.
    contents: HashMap<Content, Vec<LineId>>,
    /// Lines whose meaning depends on those around them.
    neighbourly: BTreeSet<LineId>,
}

/// What was checked the last time.
#[derive(Clone, Debug)]
struct Seen {
    document: Document,
    library: Arc<Library>,
    palette: Arc<Palette>,
    limits: Limits,
    name: Box<str>,
    file: Option<FileKey>,
}

impl Checks {
    /// What was found the last time.
    pub fn last(&self) -> Arc<[Issue]> {
        self.issues.clone()
    }

    /// Brings everything up to date and lists it in the order of the lines. What is missing comes first.
    pub fn follow(&mut self, subject: &Subject<'_>) -> Arc<[Issue]> {
        let Subject { document, library, palette, limits, .. } = *subject;
        let now = Seen {
            document: document.clone(),
            library: library.clone(),
            palette: palette.clone(),
            limits,
            name: subject.name.into(),
            file: subject.file.cloned(),
        };
        let has_same_rules =
            |seen: &Seen| Arc::ptr_eq(&seen.palette, palette) && seen.limits == limits && seen.file == now.file;
        let before = self.seen.take().filter(has_same_rules).unwrap_or_else(|| {
            *self = Self::default();
            Seen { document: Document::default(), ..now.clone() }
        });
        let has_same_files = Arc::ptr_eq(&before.library, library);
        if before.document.is_same(document) && has_same_files && before.name == now.name {
            self.seen = Some(now);
            return self.issues.clone();
        }
        self.seen = Some(now);
        let difference = document.difference(&before.document);
        let mut changed: BTreeSet<LineId> = difference.changed.into_iter().collect();
        if !has_same_files {
            self.files = KnownFiles::default();
            let references = document.lines().filter(|line| line.text().trim_start().starts_with('1'));
            changed.extend(references.map(|line| line.id()));
        }
        for line in difference.removed.iter().chain(&changed).filter_map(|id| before.document.line(*id)) {
            self.forget(line);
        }
        for line in changed.iter().filter_map(|id| document.line(*id)) {
            self.learn(line, subject);
        }
        let mut issues = header::check(subject);
        let inverted = self.check_neighbours(subject, &mut issues);
        self.check_pictures(subject, &mut issues);
        self.check_order(document, &mut issues);
        self.find_copies(document, &inverted, &mut issues);
        for (line, found) in &self.own {
            issues.extend(found.iter().map(|(kind, detail)| Issue::at(*line, *kind, detail.clone())));
        }
        issues.sort_by_cached_key(|issue| (issue.line.and_then(|line| document.position(line)), issue.kind));
        self.issues = issues.into();
        self.issues.clone()
    }

    fn forget(&mut self, line: &Line) {
        let id = line.id();
        self.own.remove(&id);
        self.neighbourly.remove(&id);
        if let Some(content) = content(line)
            && let Some(lines) = self.contents.get_mut(&content)
        {
            lines.retain(|other| *other != id);
            if lines.is_empty() {
                self.contents.remove(&content);
            }
        }
    }

    fn learn(&mut self, line: &Line, subject: &Subject<'_>) {
        let id = line.id();
        let Findings(found) = self.check(line, subject);
        if !found.is_empty() {
            self.own.insert(id, found);
        }
        if depends_on_neighbours(line.meaning()) {
            self.neighbourly.insert(id);
        }
        if let Some(content) = content(line) {
            self.contents.entry(content).or_default().push(id);
        }
    }

    /// Finds lines that draw the same as one before them. Files that are turned inside out are others.
    fn find_copies(&self, document: &Document, inverted: &BTreeSet<LineId>, issues: &mut Vec<Issue>) {
        for lines in self.contents.values().filter(|lines| lines.len() > 1) {
            let (turned, usual): (Vec<LineId>, Vec<LineId>) = lines.iter().partition(|id| inverted.contains(id));
            for mut same in [turned, usual] {
                same.sort_by_key(|id| document.position(*id));
                if let [first, copies @ ..] = &same[..] {
                    issues.extend(copies.iter().map(|copy| Issue::at(*copy, IssueKind::Copy, Detail::Line(*first))));
                }
            }
        }
    }

    /// Checks lines that depend on those around them. Gives the references that are turned inside out.
    fn check_neighbours(&mut self, subject: &Subject<'_>, issues: &mut Vec<Issue>) -> BTreeSet<LineId> {
        let document = subject.document;
        let mut inverted = BTreeSet::new();
        for id in &self.neighbourly {
            let Some(position) = document.position(*id) else { continue };
            let Some(line) = document.line_at(position) else { continue };
            if matches!(line.meaning(), Meaning::InvertNext) {
                match document.text_behind(position).map(|(_, next)| (next, next.meaning())) {
                    Some((next, Meaning::Reference(reference))) => {
                        inverted.insert(next.id());
                        let flat = facts(&mut self.files, reference, subject).map_or([false; 3], |facts| facts.flat);
                        if let Some(axis) = flat.iter().position(|flat| *flat) {
                            issues.push(Issue::at(*id, IssueKind::InvertsFlat, Detail::Axis(axis)));
                        }
                    }
                    // A broken reference has an issue of its own.
                    Some((next, Meaning::Faulty(_))) if next.text().split_ascii_whitespace().next() == Some("1") => {}
                    _ => issues.push(Issue::at(*id, IssueKind::InvertsNothing, Detail::None)),
                }
                continue;
            }
            // A command that says the same as the one before it, with nothing but remarks between them.
            let before = (0..position).rev().filter_map(|at| document.line_at(at)).find(|line| {
                !matches!(line.meaning(), Meaning::Blank | Meaning::Comment | Meaning::Facing(_) | Meaning::InvertNext)
            });
            if let Some(before) = before.filter(|before| before.meaning() == line.meaning()) {
                issues.push(Issue::at(*id, IssueKind::Copy, Detail::Line(before.id())));
            }
        }
        inverted
    }

    /// Finds commands that need others before or behind them: the end of a picture, and the solids that lines work with.
    fn check_order(&self, document: &Document, issues: &mut Vec<Issue>) {
        let lines = self.neighbourly.iter().filter_map(|id| Some((document.position(*id)?, document.line(*id)?)));
        let mut lines: Vec<_> = lines.collect();
        lines.sort_by_key(|(position, _)| *position);
        // The line that began a picture for several others, as long as it hasn't ended. A wrong line may have been meant so.
        let mut open: Option<Option<LineId>> = None;
        let mut solids: HashSet<&str> = HashSet::new();
        for (_, line) in lines {
            match line.meaning() {
                Meaning::Faulty(Fault::Texture) => open = open.or(Some(None)),
                Meaning::Texture(command) => match &**command {
                    TextureLine::Start(_) => open = open.or(Some(Some(line.id()))),
                    TextureLine::Next(_) => {}
                    TextureLine::Fallback | TextureLine::End if open.is_none() => {
                        issues.push(Issue::at(line.id(), IssueKind::Unbegun, Detail::None));
                    }
                    TextureLine::Fallback => {}
                    TextureLine::End => open = None,
                },
                Meaning::Solid(solid) => {
                    let unknown = solid.sources().into_iter().find(|name| !solids.contains(name));
                    issues.extend(
                        unknown
                            .map(|name| Issue::at(line.id(), IssueKind::UnknownSolid, Detail::Text(name.to_owned()))),
                    );
                    solids.extend(solid.name());
                }
                _ => {}
            }
        }
        issues.extend(open.flatten().map(|line| Issue::at(line, IssueKind::Unended, Detail::None)));
    }

    /// Finds lines whose pictures nobody has.
    fn check_pictures(&self, subject: &Subject<'_>, issues: &mut Vec<Issue>) {
        let lines = self.neighbourly.iter().filter_map(|id| subject.document.line(*id));
        for (line, name) in picture_files(lines.map(|line| &**line)) {
            let kind = match subject.library.pictures.find(name) {
                FoundPicture::Missing => IssueKind::MissingPicture,
                FoundPicture::Broken => IssueKind::BrokenPicture,
                FoundPicture::Here(_) | FoundPicture::NotLoaded(_) => continue,
            };
            issues.push(Issue::at(line.id(), kind, Detail::Text(name.to_owned())));
        }
    }

    /// Finds what is wrong with a line, whatever stands around it.
    fn check(&mut self, line: &Line, subject: &Subject<'_>) -> Findings {
        let mut found = Findings::default();
        let text = line.text();
        let words: Vec<&str> = text.split_ascii_whitespace().collect();
        match line.meaning() {
            Meaning::Faulty(fault) => {
                found.fault(*fault);
                if matches!(fault, Fault::Number | Fault::Slash | Fault::Flattened | Fault::TooFar) && words[0] == "1" {
                    let name = words[14..].join(" ");
                    found.note(*fault == Fault::Number && name.contains('/'), IssueKind::Slash);
                    if matches!(subject.library.find(&name), Found::Missing) {
                        found.add(IssueKind::MissingFile, Detail::Text(name.clone()));
                    }
                    found.name(&name, words.len());
                }
            }
            Meaning::Reference(reference) => {
                if found.colour(reference.colour, subject.palette) {
                    self.check_reference(reference, subject, &mut found);
                    found.name(&reference.name, words.len());
                    found.note(reference.colour == Colour::EDGE, IssueKind::FaceColour);
                }
            }
            Meaning::Shape(shape) => {
                if shape.kind() == ShapeKind::Vertex || found.colour(shape.colour, subject.palette) {
                    found.shape(shape, subject.limits);
                }
            }
            Meaning::Facing(facing) => {
                let clips = words.contains(&"CLIP") || words.contains(&"NOCLIP");
                found.note(clips && words.contains(&"CERTIFY"), IssueKind::CertifiesClipping);
                found.note(facing.clockwise == Some(true), IssueKind::Clockwise);
            }
            Meaning::InvertNext => found.note(words.len() > 3, IssueKind::CertifiesClipping),
            Meaning::Constant(constant) => found.add(IssueKind::Constant, Detail::Text(constant.name.clone())),
            Meaning::Solid(solid) => {
                if let Solid::Body { colour, .. } | Solid::Copy { colour, .. } = &**solid {
                    found.note(!colour.is_some_and(|colour| subject.palette.knows(colour)), IssueKind::Colour);
                }
                if let Solid::Compile(name) = &**solid {
                    found.add(IssueKind::UnfinishedSolid, Detail::Text(name.clone()));
                }
            }
            // Pieces of a picture look like anything.
            Meaning::Textured(inner) => {
                found.note(matches!(**inner, Meaning::Faulty(fault) if fault != Fault::NoType), IssueKind::Texture);
            }
            Meaning::Comment => match words[..] {
                [_, "//", text, ..] => found.note(text.starts_with("Inlined"), IssueKind::InliningTrace),
                [_, "/", ..] => found.add(IssueKind::CommentStroke, Detail::None),
                [_, "!LPE", "TODO", ref text @ ..] => found.add(IssueKind::ToDo, Detail::Text(text.join(" "))),
                _ => {}
            },
            _ => {}
        }
        let is_own = matches!(words[..], ["0", "!LPE", ..]) && !matches!(line.meaning(), Meaning::Constant(_));
        found.note(is_own, IssueKind::OwnCommand);
        // Writing out a number that is too large helps nobody.
        let is_usable = !text.trim_start().starts_with('0') && *line.meaning() != Meaning::Faulty(Fault::TooFar);
        found.note(is_usable && without_exponents(text) != text, IssueKind::Exponent);
        found
    }

    fn check_reference(&mut self, reference: &Reference, subject: &Subject<'_>, found: &mut Findings) {
        let Some(facts) = facts(&mut self.files, reference, subject) else {
            if matches!(subject.library.find(&reference.name), Found::Missing) {
                found.add(IssueKind::MissingFile, Detail::Text(reference.name.clone()));
            }
            return;
        };
        if facts.circular {
            return found.add(IssueKind::Circular, Detail::None);
        }
        found.note(facts.moved, IssueKind::Moved);
        if let Some(name) = facts.lacks {
            return found.add(IssueKind::MissingInside, Detail::Text(name.to_string()));
        }
        if facts.flat == [true; 3] {
            return found.add(IssueKind::EmptyFile, Detail::None);
        }
        for (axis, column) in reference.placement.matrix.columns().into_iter().enumerate() {
            if facts.flat[axis] && (column.real().length() - 1.0).abs() > STRETCHED {
                found.add(IssueKind::StretchedFlat, Detail::Axis(axis));
            }
        }
    }
}

fn facts(files: &mut KnownFiles, reference: &Reference, subject: &Subject<'_>) -> Option<Facts> {
    files.facts(&reference.name, subject.library, &mut subject.file.cloned().into_iter().collect())
}

/// Whether what a line says depends on the lines around it.
fn depends_on_neighbours(meaning: &Meaning) -> bool {
    match meaning {
        Meaning::InvertNext
        | Meaning::Texture(_)
        | Meaning::PictureData(_)
        | Meaning::Backdrop(_)
        | Meaning::Solid(_)
        | Meaning::Faulty(Fault::Texture) => true,
        Meaning::Textured(inner) => Drawn::of(inner).is_some(),
        _ => false,
    }
}

/// What a line draws, in the same words for all lines that draw the same.
fn content(line: &Line) -> Option<Content> {
    match line.meaning() {
        Meaning::Shape(shape) => {
            let mut keys: Vec<VertexKey> = shape.points().iter().map(|point| VertexKey::new(*point)).collect();
            // Where it starts makes no difference; for surfaces, the direction does.
            match shape.kind() {
                ShapeKind::Line | ShapeKind::Conditional => {
                    keys.truncate(2);
                    keys.sort();
                }
                ShapeKind::Triangle | ShapeKind::Quad => {
                    let least = (0..keys.len()).min_by_key(|at| keys[*at])?;
                    keys.rotate_left(least);
                }
                ShapeKind::Vertex | ShapeKind::Distance | ShapeKind::Protractor => return None,
            }
            Some(Content::Shape(shape.kind(), keys))
        }
        Meaning::Reference(reference) => {
            let [x, y, z] = reference.placement.matrix.0;
            let numbers = [reference.placement.offset, x, y, z].into_iter().flat_map(|row| row.0);
            let numbers = numbers.map(|number| tidy(number).stripped()).collect();
            Some(Content::Reference(reference.name.to_lowercase(), numbers))
        }
        _ => None,
    }
}

/// What is found in one line alone.
#[derive(Default)]
struct Findings(Vec<(IssueKind, Detail)>);

impl Findings {
    fn add(&mut self, kind: IssueKind, detail: Detail) {
        self.0.push((kind, detail));
    }

    fn note(&mut self, is_wrong: bool, kind: IssueKind) {
        if is_wrong {
            self.add(kind, Detail::None);
        }
    }

    fn fault(&mut self, fault: Fault) {
        let kind = match fault {
            Fault::NoType => IssueKind::NoLineType,
            Fault::UnknownType(kind) => return self.add(IssueKind::UnknownLineType, Detail::Text(kind.to_string())),
            Fault::WordCount { found, needed } => {
                return self.add(IssueKind::WordCount, Detail::Text(format!("{found} of {needed}")));
            }
            Fault::Colour => IssueKind::Colour,
            Fault::Number => IssueKind::Number,
            Fault::TooFar => IssueKind::TooFar,
            Fault::SameEnds => IssueKind::SamePoints,
            Fault::Flattened => IssueKind::Flattened,
            Fault::Slash => IssueKind::Slash,
            Fault::Texture => IssueKind::Texture,
            Fault::Command => IssueKind::Command,
            Fault::Unnamed => IssueKind::UnnamedPicture,
        };
        self.add(kind, Detail::None);
    }

    fn name(&mut self, name: &str, words: usize) {
        self.note(words > 15, IssueKind::NameWithSpace);
        self.note(name.chars().any(char::is_uppercase), IssueKind::UpperCase);
    }

    /// Says whether the colour exists.
    fn colour(&mut self, colour: Colour, palette: &Palette) -> bool {
        let is_known = palette.knows(colour);
        let is_mixed = matches!(colour, Colour::Code(code) if palette.mixed(code).is_some());
        self.note(!is_known, IssueKind::Colour);
        self.note(is_known && is_mixed, IssueKind::MixedColour);
        is_known
    }

    fn shape(&mut self, shape: &Shape, limits: Limits) {
        let points: Vec<Vector> = shape.points().iter().map(|point| point.real()).collect();
        let is_same = |a: usize, b: usize| is_same_point(points[a], points[b]);
        let is_edge = shape.colour == Colour::EDGE;
        self.note(shape.kind().is_face() && is_edge, IssueKind::FaceColour);
        match shape.kind() {
            ShapeKind::Vertex => {
                let [x, y, z] = shape.points()[0].0;
                self.add(IssueKind::OwnPoint, Detail::Text(format!("{x} {y} {z}")));
            }
            ShapeKind::Line => self.note(!is_edge, IssueKind::EdgeColour),
            ShapeKind::Triangle => {
                let is_straight = corner_angles(&points).iter().any(|angle| !STRAIGHT.contains(angle));
                self.note(is_straight, IssueKind::CornersInLine);
                self.note(is_same(0, 1) || is_same(1, 2) || is_same(2, 0), IssueKind::SamePoints);
            }
            ShapeKind::Quad => {
                if (0..4).any(|at| is_same(at, (at + 1) % 4)) {
                    self.add(IssueKind::SameCorners, Detail::None);
                } else if let Some(corners) = points.first_chunk()
                    && let Some((kind, detail)) = Quad::new(corners).fault(limits)
                {
                    self.add(kind, detail);
                }
            }
            ShapeKind::Conditional => {
                let is_always_seen = is_same(2, 3);
                self.note(is_always_seen, IssueKind::SameControls);
                self.note(!is_always_seen && is_never_seen(&points), IssueKind::NeverSeen);
                self.note(!is_edge, IssueKind::EdgeColour);
            }
            ShapeKind::Distance | ShapeKind::Protractor => {}
        }
    }
}

/// Whether two points are so close that they count as one.
pub(crate) fn is_same_point(a: Vector, b: Vector) -> bool {
    (a - b).length() < SAME
}

/// The angles at the corners of a surface.
pub(crate) fn corner_angles(points: &[Vector]) -> Vec<f64> {
    let count = points.len();
    let angle =
        |at: usize| (points[(at + 1) % count] - points[at]).angle(points[(at + count - 1) % count] - points[at]);
    let mut angles: Vec<f64> = (0..count - 1).map(angle).collect();
    // Like in the original, the last one is what is missing, which finds corners that point inwards.
    angles.push(180.0 * (count as f64 - 2.0) - angles.iter().sum::<f64>());
    angles
}

/// Whether the control points of a conditional line are always on opposite sides.
pub(crate) fn is_never_seen(points: &[Vector]) -> bool {
    let Some(along) = (points[1] - points[0]).unit() else { return false };
    let away = |point: Vector| {
        let way = point - points[0];
        way - along * way.dot(along)
    };
    away(points[2]).angle(away(points[3])) > *STRAIGHT.end()
}

/// The shape of a surface with four corners.
pub struct Quad {
    corners: [Vector; 4],
    /// Where the front points to at each corner. The first belongs to the second corner.
    normals: [Vector; 4],
}

impl Quad {
    /// With these corners, one after the other around it.
    pub fn new<S: Scalar>(corners: &[Vector<S>; 4]) -> Self {
        let edge = |at: usize| (corners[(at + 1) % 4] - corners[at % 4]).real();
        let normals = std::array::from_fn(|at| edge(at).cross(edge(at + 1)));
        Self { corners: corners.map(Vector::real), normals }
    }

    /// The corners that point the other way than the second one, by their place in `normals`.
    fn opposed(&self) -> Vec<usize> {
        (1..4).filter(|at| self.normals[0].dot(self.normals[*at]) < 0.0).collect()
    }

    /// Whether two of its sides cross.
    pub fn is_crossed(&self) -> bool {
        self.opposed().len() == 2
    }

    /// The corner that points inwards, if one does.
    pub fn inward_corner(&self) -> Option<usize> {
        match self.opposed()[..] {
            [at] => Some((at + 1) % 4),
            [_, _, _] => Some(1),
            _ => None,
        }
    }

    /// Corners that lie on the line between their neighbours.
    pub(crate) fn straight_corners(&self) -> Vec<usize> {
        let angles = corner_angles(&self.corners);
        (0..4).filter(|at| !STRAIGHT.contains(&angles[*at])).collect()
    }

    /// How much it is bent along the line from the first to the third corner.
    pub fn bend(&self) -> f64 {
        self.normals[0].angle(self.normals[2])
    }

    /// A corner at which the line begins that it should be divided along if it is bent too much.
    pub(crate) fn bent_corner(&self, limits: Limits) -> usize {
        let bend = self.bend();
        usize::from(bend.min(180.0 - bend) <= limits.error)
    }

    pub(crate) fn fault(&self, limits: Limits) -> Option<(IssueKind, Detail)> {
        match self.opposed()[..] {
            [first, _] => return Some((IssueKind::Crossed, Detail::Swap(if first == 1 { 0 } else { 1 }))),
            [_] | [_, _, _] => return Some((IssueKind::Concave, Detail::None)),
            _ => {}
        }
        let bend = self.bend().max(self.normals[1].angle(self.normals[3]));
        let bent = Detail::Text(format!("{bend:.1}"));
        if bend > limits.error {
            Some((IssueKind::Bent, bent))
        } else if !self.straight_corners().is_empty() {
            Some((IssueKind::FlatCorner, Detail::None))
        } else {
            (bend > limits.warning).then_some((IssueKind::SlightlyBent, bent))
        }
    }
}
