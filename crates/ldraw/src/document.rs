use std::borrow::Cow;
use std::cell::LazyCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::{Range, RangeInclusive};
use std::sync::{Arc, OnceLock};

use imbl::Vector as Shared;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::meaning::{Meaning, Shape};
use crate::outline::Drawn;
use crate::parse::{Constants, names_constants, parse};
use crate::positions::Positions;
use crate::texture::picture_files;
use crate::texture::{BLOCK_END, TextureLine, beginning_block};

/// Names one line for as long as it exists, wherever it moves and however its text changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct LineId(u64);

impl LineId {
    /// The name as a number, for places that can only keep numbers.
    pub const fn number(self) -> u64 {
        self.0
    }

    /// The name with this number.
    pub const fn from_number(number: u64) -> Self {
        Self(number)
    }
}

/// One line of a part file.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(from = "SentLine", into = "SentLine")]
pub struct Line {
    id: LineId,
    /// Written when somebody asks for it, if the line was changed through its [`Shape`].
    text: OnceLock<Box<str>>,
    ending: Ending,
    meaning: Meaning,
    /// Whether it defines or uses names for numbers.
    names_constants: bool,
}

impl Line {
    /// The lasting name of the line.
    pub const fn id(&self) -> LineId {
        self.id
    }

    /// Exactly what is written, without the line break.
    pub fn text(&self) -> &str {
        self.text.get_or_init(|| self.meaning.drawing().into())
    }

    /// What it says.
    pub const fn meaning(&self) -> &Meaning {
        &self.meaning
    }

    /// Its shape, to change it. From then on the line says the new one, with numbers in place of their names.
    pub fn shape_mut(&mut self) -> Option<&mut Shape> {
        let shape = self.meaning.shape_mut()?;
        self.text = OnceLock::new();
        self.names_constants = false;
        Some(Arc::make_mut(shape))
    }
}

impl PartialEq for Line {
    /// Whether both are the same line and say the same.
    fn eq(&self, other: &Self) -> bool {
        (self.id, self.ending, self.text()) == (other.id, other.ending, other.text())
    }
}

impl Eq for Line {}

/// A [`Line`] on its way to another program.
type SentLine = (LineId, Box<str>, Ending);

impl From<Line> for SentLine {
    fn from(line: Line) -> Self {
        (line.id, line.text().into(), line.ending)
    }
}

impl From<SentLine> for Line {
    fn from((id, text, ending): SentLine) -> Self {
        Self::new(id, &text, ending, &mut Constants::default())
    }
}

/// How a line is separated from the next one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
enum Ending {
    /// The usual one in part files.
    #[default]
    CrLf,
    Lf,
    Cr,
}

impl Ending {
    const fn text(self) -> &'static str {
        match self {
            Self::CrLf => "\r\n",
            Self::Lf => "\n",
            Self::Cr => "\r",
        }
    }
}

/// Where new lines go.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Place {
    /// Before the first line.
    Start,
    /// Right behind this line.
    After(LineId),
    /// Behind the last line that isn't empty.
    End,
}

/// One part of an [`Edit`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Change {
    /// The line says something else now.
    Replace(LineId, String),
    /// The line has another shape now, see [`Line::shape_mut`]. The same as writing it, but quick enough for thousands
    /// of lines in every picture.
    Reshape(Arc<Line>),
    /// The line is gone.
    Remove(LineId),
    /// Other lines are there instead, the first of them with its name. What was said only for the line is said for all
    /// of them, or is gone if there is none. Turning the next subpart inside out was only for the line.
    Swap(LineId, Vec<String>),
    /// New lines, in this order.
    Insert(Place, Vec<String>),
}

/// The only thing that turns one [`Document`] into the next. Its changes all refer to the Document it is applied to,
/// so their order only matters for lines inserted at the same place.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Edit {
    /// What changes.
    pub changes: Vec<Change>,
}

impl Edit {
    /// Whether nothing changes.
    pub fn is_empty(&self) -> bool {
        self.changes.iter().all(|change| matches!(change, Change::Insert(_, texts) if texts.is_empty()))
    }
}

impl FromIterator<Change> for Edit {
    fn from_iter<I: IntoIterator<Item = Change>>(changes: I) -> Self {
        Self { changes: changes.into_iter().collect() }
    }
}

impl From<Change> for Edit {
    fn from(change: Change) -> Self {
        Self { changes: vec![change] }
    }
}

/// The Edit was made for a Document that has a line this one doesn't have.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
#[error("the part was changed in the meantime")]
pub struct Outdated(pub LineId);

/// What an [`Edit`] led to.
#[derive(Clone, Debug)]
pub struct Applied {
    /// The next Document.
    pub document: Document,
    /// The lines that are new in it or are there instead of another one, in their order.
    pub inserted: Vec<LineId>,
}

/// What is different between two Documents.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Difference {
    /// Lines that are gone.
    pub removed: Vec<LineId>,
    /// Lines that are new or say something else.
    pub changed: Vec<LineId>,
    /// Whether lines that were in both kept their positions.
    pub same_positions: bool,
}

/// The text of a part and what it means. It never changes: an [`Edit`] makes a new one that shares all other lines.
///
/// There is always at least one line. As in every text editor, a line break at the end is followed by an empty line.
///
/// Sent to another program, it comes back with the same names of lines.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(from = "Sent", into = "Sent")]
pub struct Document {
    lines: Shared<Arc<Line>>,
    positions: Arc<OnceLock<Positions>>,
    next: u64,
}

/// A [`Document`] on its way to another program.
#[derive(Serialize, Deserialize)]
struct Sent {
    lines: Vec<SentLine>,
    next: u64,
}

impl From<Document> for Sent {
    fn from(document: Document) -> Self {
        let lines = document.lines.iter().map(|line| (line.id, line.text().into(), line.ending)).collect();
        Self { lines, next: document.next }
    }
}

impl From<Sent> for Document {
    fn from(sent: Sent) -> Self {
        let mut constants = Constants::default();
        let line = |(id, text, ending): (_, Box<str>, _)| Arc::new(Line::new(id, &text, ending, &mut constants));
        let lines = sent.lines.into_iter().map(line).collect();
        Self { lines, positions: Arc::default(), next: sent.next }
    }
}

impl Default for Document {
    fn default() -> Self {
        Self::parse("")
    }
}

impl PartialEq for Document {
    /// Whether both hold the same text.
    fn eq(&self, other: &Self) -> bool {
        self.len() == other.len()
            && self.lines.iter().zip(&other.lines).all(|(a, b)| Arc::ptr_eq(a, b) || a.text() == b.text())
    }
}

impl Document {
    /// Reads a file that somebody wants to work on. Nothing if it isn't text.
    pub fn open(bytes: &[u8]) -> Option<Self> {
        let document = Self::read(bytes);
        // No text has this character, and nearly every other file does.
        let is_text = document.lines().all(|line| !line.text().contains('\0'));
        is_text.then_some(document)
    }

    /// Reads a file. Everything is accepted.
    pub fn read(bytes: &[u8]) -> Self {
        Self::parse(&decoded(bytes))
    }

    /// Reads text with any kind of line breaks.
    pub fn parse(text: &str) -> Self {
        let mut lines = Vec::new();
        let mut rest = text;
        let mut constants = Constants::default();
        let mut push = |text: &str, ending| {
            let line = Line::new(LineId(lines.len() as u64), text, ending, &mut constants);
            lines.push(Arc::new(line));
        };
        while let Some(at) = rest.find(['\r', '\n']) {
            let ending = match rest.as_bytes()[at..] {
                [b'\r', b'\n', ..] => Ending::CrLf,
                [b'\n', ..] => Ending::Lf,
                _ => Ending::Cr,
            };
            push(&rest[..at], ending);
            rest = &rest[at + ending.text().len()..];
        }
        push(rest, Ending::default());
        // The last line has no break of its own; if one is added behind it, it is like the others.
        if let [.., before, last] = lines.as_mut_slice() {
            Arc::make_mut(last).ending = before.ending;
        }
        Self { next: lines.len() as u64, lines: lines.into(), positions: Arc::default() }
    }

    /// The whole text.
    pub fn text(&self) -> String {
        let length = self.lines.iter().map(|line| line.text().len() + 2).sum();
        let mut text = String::with_capacity(length);
        for (at, line) in self.lines.iter().enumerate() {
            text.push_str(line.text());
            if at + 1 < self.lines.len() {
                text.push_str(line.ending.text());
            }
        }
        text
    }

    /// All lines from the top. A line that didn't change is the same `Arc` in every Document.
    pub fn lines(&self) -> impl DoubleEndedIterator<Item = &Arc<Line>> + ExactSizeIterator {
        self.lines.iter()
    }

    /// How many lines there are, at least one.
    pub fn len(&self) -> usize {
        self.lines.len()
    }

    /// Whether there is no text at all.
    pub fn is_empty(&self) -> bool {
        self.lines.len() == 1 && self.lines[0].text().is_empty()
    }

    /// The names of the picture files that the part needs, for surfaces and for the background.
    pub fn picture_files(&self) -> Vec<&str> {
        picture_files(self.lines().map(|line| &**line)).into_iter().map(|(_, name)| name).collect()
    }

    /// The line at a position, counted from 0.
    pub fn line_at(&self, position: usize) -> Option<&Arc<Line>> {
        self.lines.get(position)
    }

    /// Where a line stands, counted from 0.
    pub fn position(&self, id: LineId) -> Option<usize> {
        self.positions.get_or_init(|| self.lines.iter().map(|line| line.id.0).collect()).of(id.0)
    }

    /// The line with this name.
    pub fn line(&self, id: LineId) -> Option<&Arc<Line>> {
        self.line_at(self.position(id)?)
    }

    /// Whether there is nothing at a position.
    pub fn is_blank(&self, position: usize) -> bool {
        self.line_at(position).is_none_or(|line| *line.meaning() == Meaning::Blank)
    }

    /// The nearest line in front of a position that isn't empty, and its position.
    pub fn text_before(&self, position: usize) -> Option<(usize, &Arc<Line>)> {
        self.first_text((0..position).rev())
    }

    /// The nearest line behind a position that isn't empty, and its position.
    pub fn text_behind(&self, position: usize) -> Option<(usize, &Arc<Line>)> {
        self.first_text(position + 1..self.len())
    }

    /// Where a line begins together with those before it that are only for it.
    pub fn start_of(&self, mut position: usize) -> usize {
        while let Some((before, _)) = self.text_before(position).filter(|(_, line)| line.meaning().is_for_next()) {
            position = before;
        }
        position
    }

    /// The lines before a line that are only for what it draws, in their order. Without it they would count for whatever
    /// comes next.
    pub fn statements_for(&self, line: LineId) -> impl Iterator<Item = &Arc<Line>> {
        let draws = |at: &usize| self.line_at(*at).is_some_and(|line| Drawn::of(line.meaning()).is_some());
        let position = self.position(line).filter(draws);
        let before = position.into_iter().flat_map(|at| self.start_of(at)..at).filter_map(|at| self.line_at(at));
        before.filter(|line| line.meaning().is_for_next())
    }

    /// The lines from the beginning to the end of each picture for several surfaces.
    pub fn picture_blocks(&self) -> Vec<RangeInclusive<usize>> {
        let (mut blocks, mut open) = (Vec::new(), None);
        for (at, line) in self.lines().enumerate() {
            match line.meaning() {
                Meaning::Step => blocks.extend(open.take().map(|start| start..=at - 1)),
                Meaning::Texture(command) => match **command {
                    TextureLine::Start(_) => open = open.or(Some(at)),
                    TextureLine::End => blocks.extend(open.take().map(|start| start..=at)),
                    _ => {}
                },
                _ => {}
            }
        }
        blocks.extend(open.map(|start| start..=self.len() - 1));
        blocks
    }

    /// Positions with those of the lines around them that belong together with one of these: what is said only for the
    /// first of them, and what the last says something about.
    pub fn whole(&self, positions: RangeInclusive<usize>) -> RangeInclusive<usize> {
        let next = |at: &usize| {
            let is_for_next = self.line_at(*at)?.meaning().is_for_next();
            self.text_behind(*at).filter(|_| is_for_next).map(|(next, _)| next)
        };
        let end = *positions.end();
        let last = self.text_before(end + 1).and_then(|(last, _)| std::iter::successors(Some(last), next).last());
        self.start_of(*positions.start())..=last.map_or(end, |last| last.max(end))
    }

    /// These lines, each with its [statements](Self::statements_for).
    pub fn with_statements(&self, lines: impl IntoIterator<Item = LineId>) -> BTreeSet<LineId> {
        let mut found: BTreeSet<LineId> = lines.into_iter().collect();
        let statements: Vec<_> =
            found.iter().flat_map(|line| self.statements_for(*line)).map(|line| line.id()).collect();
        found.extend(statements);
        found
    }

    fn first_text(&self, mut positions: impl Iterator<Item = usize>) -> Option<(usize, &Arc<Line>)> {
        let position = positions.find(|at| !self.is_blank(*at))?;
        Some((position, self.line_at(position)?))
    }

    /// Makes the next Document.
    pub fn apply(&self, edit: &Edit) -> Result<Applied, Outdated> {
        let known = |id: LineId| self.position(id).ok_or(Outdated(id));
        let only_replaces =
            edit.changes.iter().all(|change| matches!(change, Change::Replace(..) | Change::Reshape(..)));
        let mut next = self.clone();
        let mut inserted = Vec::new();
        let mut constants_changed = false;
        if only_replaces {
            // Changing many lines of a tree one by one is slower than making a new one.
            let mut all = (edit.changes.len() > self.len() / 8).then(|| vec![None; self.len()]);
            let (mut following, mut near) = (0, self.lines.focus());
            for change in &edit.changes {
                let id = match change {
                    Change::Replace(id, _) => id,
                    Change::Reshape(line) => &line.id,
                    _ => continue,
                };
                // Mostly it is the line behind the one before, which is quicker to see than to look up.
                let is_following = near.get(following).is_some_and(|line| line.id == *id);
                let at = if is_following { following } else { known(*id)? };
                following = at + 1;
                let Some(before) = near.get(at) else { return Err(Outdated(*id)) };
                let line = match change {
                    Change::Reshape(line) => line.in_reach(),
                    Change::Replace(_, text) => Arc::new(before.saying(text)),
                    _ => continue,
                };
                constants_changed |= line.names_constants || before.names_constants;
                match &mut all {
                    Some(all) => all[at] = Some(line),
                    None => drop(next.lines.set(at, line)),
                }
            }
            if let Some(all) = all {
                let lines = self.lines.iter().zip(all).map(|(before, new)| new.unwrap_or_else(|| before.clone()));
                next.lines = lines.collect();
            }
        } else {
            // What becomes of lines; nothing is left of those that go. Otherwise the last change counts.
            let mut fates: BTreeMap<usize, Option<Arc<Line>>> = BTreeMap::new();
            let say = |fates: &mut BTreeMap<usize, Option<Arc<Line>>>, at: usize, line: Arc<Line>| {
                if let fate @ Some(_) = fates.entry(at).or_insert_with(|| Some(line.clone())) {
                    *fate = Some(line);
                }
            };
            // What stands in the place of lines, and whether it is a block with a picture that has to end.
            let mut instead: BTreeMap<usize, (&[String], bool)> = BTreeMap::new();
            let mut arrivals: BTreeMap<usize, Vec<&String>> = BTreeMap::new();
            let blocks = LazyCell::new(|| self.picture_blocks());
            for change in &edit.changes {
                match change {
                    Change::Replace(id, text) => {
                        let at = known(*id)?;
                        say(&mut fates, at, Arc::new(self.lines[at].saying(text)));
                    }
                    Change::Reshape(line) => say(&mut fates, known(line.id)?, line.in_reach()),
                    Change::Remove(id) => {
                        fates.insert(known(*id)?, None);
                    }
                    Change::Swap(id, texts) => {
                        let at = known(*id)?;
                        fates.insert(at, None);
                        let mut is_block = false;
                        for statement in self.statements_for(*id) {
                            let is_picture = matches!(statement.meaning(), Meaning::Texture(_));
                            let before = known(statement.id)?;
                            if is_picture && texts.len() > 1 && !blocks.iter().any(|block| block.contains(&before)) {
                                is_block = true;
                                say(&mut fates, before, Arc::new(statement.saying(&beginning_block(statement.text()))));
                            } else if !is_picture || texts.is_empty() {
                                fates.insert(before, None);
                            }
                        }
                        instead.insert(at, (texts, is_block));
                    }
                    Change::Insert(place, texts) => {
                        let at = match place {
                            Place::Start => 0,
                            Place::After(id) => known(*id)? + 1,
                            Place::End => self.content_end(),
                        };
                        arrivals.entry(at).or_default().extend(texts);
                    }
                }
            }
            let ending = self.lines[0].ending;
            constants_changed = arrivals
                .values()
                .flatten()
                .copied()
                .chain(instead.values().flat_map(|(texts, _)| *texts))
                .any(|text| names_constants(text));
            let mut create = |text: &str| {
                let id = LineId(next.next);
                next.next += 1;
                Arc::new(Line::new(id, text, ending, &mut Constants::default()))
            };
            let mut lines = Vec::with_capacity(self.lines.len() + arrivals.len());
            let (mut fates, mut arrivals) = (fates.into_iter().peekable(), arrivals.into_iter().peekable());
            for (at, line) in self.lines.iter().map(Some).chain([None]).enumerate() {
                let new = arrivals.next_if(|(place, _)| *place == at);
                for text in new.into_iter().flat_map(|(_, texts)| texts) {
                    let line = create(text);
                    inserted.push(line.id);
                    lines.push(line);
                }
                let Some(line) = line else { break };
                if let Some((texts, is_block)) = instead.remove(&at) {
                    for (at, text) in texts.iter().enumerate() {
                        let new = if at == 0 { Arc::new(line.saying(text)) } else { create(text) };
                        inserted.push(new.id);
                        lines.push(new);
                    }
                    lines.extend(is_block.then(|| create(BLOCK_END)));
                }
                let Some((_, new)) = fates.next_if(|(place, _)| *place == at) else {
                    lines.push(line.clone());
                    continue;
                };
                // Others may have used the name that a lost line gave.
                constants_changed |= line.names_constants || new.as_ref().is_some_and(|new| new.names_constants);
                lines.extend(new);
            }
            if lines.is_empty() {
                lines.push(create(""));
            }
            next.lines = lines.into();
            next.positions = Arc::default();
        }
        if constants_changed {
            next.resolve_constants();
        }
        Ok(Applied { document: next, inserted })
    }

    /// Whether both are the same Document, not only the same text.
    pub fn is_same(&self, other: &Self) -> bool {
        // A few lines are kept in place, so only the lines themselves can be compared.
        let is_short = self.lines.is_inline() && other.lines.is_inline() && self.len() == other.len();
        self.lines.ptr_eq(&other.lines)
            || is_short && self.lines.iter().zip(&other.lines).all(|(one, other)| Arc::ptr_eq(one, other))
    }

    /// Lets go of what only makes it fast to find lines, for a document that is only kept. It is made again when needed.
    pub fn forget_positions(&mut self) {
        self.positions = Arc::default();
    }

    /// The Edit that puts other lines in the place of those at some positions. Lines keep their names as long as
    /// there is a new one for them.
    pub fn splice(&self, positions: Range<usize>, texts: &[&str]) -> Edit {
        let old: Vec<&Arc<Line>> = positions.clone().map_while(|at| self.line_at(at)).collect();
        let mut changes: Vec<Change> = old
            .iter()
            .zip(texts)
            .filter(|(line, text)| line.text() != **text)
            .map(|(line, text)| Change::Replace(line.id, (*text).to_owned()))
            .collect();
        changes.extend(old.iter().skip(texts.len()).map(|line| Change::Remove(line.id)));
        if texts.len() > old.len() {
            let before = (positions.start + old.len()).checked_sub(1).and_then(|at| self.line_at(at));
            let place = before.map_or(Place::Start, |line| Place::After(line.id));
            changes.push(Change::Insert(place, texts[old.len()..].iter().map(|text| (*text).to_owned()).collect()));
        }
        Edit { changes }
    }

    /// The Edit that makes the same changes at once that led from this Document to a later one.
    pub fn changes_to(&self, later: &Self) -> Edit {
        let difference = later.difference(self);
        let mut changes: Vec<Change> = difference.removed.into_iter().map(Change::Remove).collect();
        let mut place = Place::Start;
        for line in later.lines.iter().filter(|_| !difference.changed.is_empty()) {
            match self.line(line.id) {
                Some(old) => {
                    place = Place::After(line.id);
                    if old.text() != line.text() {
                        changes.push(Change::Replace(line.id, line.text().to_owned()));
                    }
                }
                None => match changes.last_mut() {
                    Some(Change::Insert(last, texts)) if *last == place => texts.push(line.text().to_owned()),
                    _ => changes.push(Change::Insert(place, vec![line.text().to_owned()])),
                },
            }
        }
        Edit { changes }
    }

    /// The position behind the last line with text.
    fn content_end(&self) -> usize {
        let empty = self.lines.iter().rev().take_while(|line| line.text().trim_ascii().is_empty()).count();
        self.lines.len() - empty
    }

    /// Reads again all lines that depend on constants, from the top.
    fn resolve_constants(&mut self) {
        let mut constants = Constants::default();
        for at in 0..self.lines.len() {
            let line = &self.lines[at];
            if !line.names_constants {
                continue;
            }
            let new = Line::new(line.id, line.text(), line.ending, &mut constants);
            if new.meaning != line.meaning {
                self.lines.set(at, Arc::new(new));
            }
        }
    }

    /// The positions of lines in `before` that say something else now, each with the positions of the lines that are
    /// there instead. Both are in order and none touches another. `before` is another Document of the same part.
    pub fn changed_ranges(&self, before: &Self) -> Vec<(Range<usize>, Range<usize>)> {
        let (start, end) = self.same_ends(before);
        let (last, last_before) = (self.len() - end, before.len() - end);
        let mut ranges = Vec::new();
        let (mut old, mut new) = (start, start);
        for now in start..=last {
            // Lines never change their order, so what is between two that are in both belongs together.
            let same = |line: &Arc<Line>| before.position(line.id).filter(|at| before.lines[*at].text() == line.text());
            let at = if now == last { Some(last_before) } else { same(&self.lines[now]) };
            let Some(at) = at.filter(|at| *at >= old) else { continue };
            if (old, new) != (at, now) {
                ranges.push((old..at, new..now));
            }
            (old, new) = (at + 1, now + 1);
        }
        ranges
    }

    /// From the first to the last line that is different: which positions they had in `before` and which they have now.
    /// It costs much less than [`changed_ranges`](Self::changed_ranges).
    pub fn changed_span(&self, before: &Self) -> (Range<usize>, Range<usize>) {
        let (start, end) = self.same_ends(before);
        (start..before.len() - end, start..self.len() - end)
    }

    /// How many lines at the beginning and at the end are the same as in another Document.
    fn same_ends(&self, other: &Self) -> (usize, usize) {
        let same = |pair: &(&Arc<Line>, &Arc<Line>)| Arc::ptr_eq(pair.0, pair.1);
        let start = self.lines.iter().zip(&other.lines).take_while(same).count();
        let longest = self.len().min(other.len()) - start;
        let end = self.lines.iter().rev().zip(other.lines.iter().rev()).take(longest).take_while(same).count();
        (start, end)
    }

    /// What is different in `self` compared with an earlier or later Document of the same part.
    pub fn difference(&self, other: &Self) -> Difference {
        let (start, end) = self.same_ends(other);
        let mut before: HashMap<LineId, (usize, &Arc<Line>)> = (start..other.len() - end)
            .zip(other.lines.iter().skip(start))
            .map(|(at, line)| (line.id, (at, line)))
            .collect();
        let mut result = Difference { same_positions: self.len() == other.len(), ..Difference::default() };
        for (at, line) in (start..self.len() - end).zip(self.lines.iter().skip(start)) {
            match before.remove(&line.id) {
                Some((old_at, old)) => {
                    result.same_positions &= old_at == at;
                    if !Arc::ptr_eq(old, line) {
                        result.changed.push(line.id);
                    }
                }
                None => {
                    result.same_positions = false;
                    result.changed.push(line.id);
                }
            }
        }
        result.removed = before.into_keys().collect();
        result.removed.sort_unstable();
        result
    }
}

impl Line {
    fn new(id: LineId, text: &str, ending: Ending, constants: &mut Constants) -> Self {
        // A line is one line, whoever made it.
        let text = &*if text.contains(['\r', '\n']) { text.replace(['\r', '\n'], " ").into() } else { Cow::from(text) };
        let meaning = parse(text, constants);
        if let Meaning::Constant(constant) = &meaning {
            constants.define(constant);
        }
        Self { id, text: OnceLock::from(Box::from(text)), ending, meaning, names_constants: names_constants(text) }
    }

    /// Whether it defines or uses names for numbers, so that it means something else among other lines.
    pub const fn names_constants(&self) -> bool {
        self.names_constants
    }

    /// The line as it is read: one with numbers that are too large can't be used.
    fn in_reach(self: &Arc<Self>) -> Arc<Self> {
        if self.meaning.is_in_reach() { self.clone() } else { Arc::new(self.saying(self.text())) }
    }

    pub(crate) fn saying(&self, text: &str) -> Self {
        Self::new(self.id, text, self.ending, &mut Constants::default())
    }
}

/// The text in a file: UTF-8, or UTF-16 with a mark in front as some programs for Windows write it. Anything else is older
/// than both and has one byte for each character.
fn decoded(bytes: &[u8]) -> Cow<'_, str> {
    let wide = |rest: &[u8], unit: fn([u8; 2]) -> u16| {
        let (pairs, odd) = rest.as_chunks::<2>();
        let units: Vec<u16> = pairs.iter().map(|pair| unit(*pair)).collect();
        String::from_utf16(&units).ok().filter(|_| odd.is_empty()).map(Cow::Owned)
    };
    let text = match bytes {
        [0xEF, 0xBB, 0xBF, rest @ ..] => std::str::from_utf8(rest).ok().map(Cow::Borrowed),
        [0xFF, 0xFE, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => wide(rest, u16::from_be_bytes),
        _ => std::str::from_utf8(bytes).ok().map(Cow::Borrowed),
    };
    text.unwrap_or_else(|| bytes.iter().map(|byte| char::from(*byte)).collect())
}
