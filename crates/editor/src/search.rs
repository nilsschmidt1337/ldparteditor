use std::collections::HashSet;
use std::ops::Range;

use ldraw::{Change, Document, Edit, LineId};

/// A place in the text: a line, and a byte in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Mark {
    /// The position of the line.
    pub line: usize,
    /// The byte in its text.
    pub column: usize,
}

/// The text between two places.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Span {
    /// Where it begins.
    pub start: Mark,
    /// The place behind it.
    pub end: Mark,
}

impl Span {
    /// Nothing but a place for the cursor.
    pub const fn at(line: usize, column: usize) -> Self {
        let place = Mark { line, column };
        Self { start: place, end: place }
    }

    /// The lines with some of it. One that it only touches doesn't count.
    pub const fn lines(&self) -> Range<usize> {
        let Self { start, end } = *self;
        start.line..if end.column > 0 || start.line == end.line { end.line + 1 } else { end.line }
    }

    /// A piece of one line.
    pub const fn within(line: usize, columns: Range<usize>) -> Self {
        Self { start: Mark { line, column: columns.start }, end: Mark { line, column: columns.end } }
    }
}

/// What to find in a text, and what to put there.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    /// The text to find, inside of one line.
    pub find: String,
    /// The text to put there.
    pub replacement: String,
    /// Whether capital and small letters are different.
    pub exact_case: bool,
    /// Whether to look towards the beginning.
    pub backward: bool,
    /// The only lines to look at, with everything that is written between them later.
    pub within: Option<HashSet<LineId>>,
}

impl Query {
    /// The next match behind some text, or before it. The last match has no next one.
    pub fn next(&self, document: &Document, from: Span) -> Option<Span> {
        let lines = self.lines(document);
        if self.backward {
            let end = lines.end.min(from.start.line + 1);
            return self.matches(document, lines.start..end).rev().find(|found| found.end <= from.start);
        }
        let start = lines.start.max(from.end.line);
        self.matches(document, start..lines.end).find(|found| found.start >= from.end)
    }

    /// Where to go on when there is no next match, so that the next search begins again.
    pub fn restart(&self, document: &Document) -> Span {
        let lines = self.lines(document);
        if !self.backward {
            return Span::at(lines.start, 0);
        }
        let last = lines.end.saturating_sub(1);
        Span::at(last, document.line_at(last).map_or(0, |line| line.text().len()))
    }

    /// Whether some text is a match.
    pub fn is_match(&self, document: &Document, span: Span) -> bool {
        let is_inside = span.start.line == span.end.line && self.lines(document).contains(&span.start.line);
        let line = document.line_at(span.start.line).filter(|_| is_inside);
        let text = line.and_then(|line| line.text().get(span.start.column..span.end.column));
        text.is_some_and(|text| self.match_at(text) == Some(text.len()))
    }

    /// How many matches there are.
    pub fn count(&self, document: &Document) -> usize {
        self.matches(document, self.lines(document)).count()
    }

    /// Replaces every match. What is put there isn't searched again.
    pub fn replace_all(&self, document: &Document) -> Edit {
        let changed = self.lines(document).filter_map(|at| {
            let line = document.line_at(at)?;
            let mut text = line.text().to_owned();
            // From the end, so that the places of the others stay.
            for found in self.matches(document, at..at + 1).rev() {
                text.replace_range(found.start.column..found.end.column, &self.replacement);
            }
            (text != line.text()).then(|| Change::Replace(line.id(), text))
        });
        changed.collect()
    }

    fn lines(&self, document: &Document) -> Range<usize> {
        let Some(within) = &self.within else { return 0..document.len() };
        let places = || within.iter().filter_map(|line| document.position(*line));
        places().min().zip(places().max()).map_or(0..0, |(first, last)| first..last + 1)
    }

    /// All matches in some lines that don't overlap.
    fn matches(&self, document: &Document, lines: Range<usize>) -> impl DoubleEndedIterator<Item = Span> {
        lines.flat_map(|line| {
            let text = document.line_at(line).map_or("", |line| line.text());
            let mut found = Vec::new();
            let mut at = 0;
            while let Some(first) = text[at..].chars().next() {
                let length = self.match_at(&text[at..]).unwrap_or_default();
                if length > 0 {
                    found.push(Span::within(line, at..at + length));
                }
                at += if length > 0 { length } else { first.len_utf8() };
            }
            found
        })
    }

    /// The length of a match at the beginning of a text. Nothing is no match for nothing.
    fn match_at(&self, text: &str) -> Option<usize> {
        if self.find.is_empty() {
            return None;
        }
        if self.exact_case {
            return text.starts_with(&self.find).then_some(self.find.len());
        }
        let mut rest = text.char_indices();
        for wanted in self.find.chars() {
            let (_, letter) = rest.next()?;
            if letter != wanted && !letter.to_lowercase().eq(wanted.to_lowercase()) {
                return None;
            }
        }
        Some(rest.next().map_or(text.len(), |(at, _)| at))
    }
}
