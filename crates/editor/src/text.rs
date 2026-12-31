use std::collections::{BTreeSet, HashSet};
use std::sync::Arc;

use ldraw::{
    Change, Detail, Document, Drawn, Edit, Header, HeaderField, Issue, LineId, Meaning, Place, Point, Repair, Subject,
    calculated, fix,
};
use mesh::VertexKey;
use tools::{Select, Selection, reorder};

use crate::editor::{Editor, Problem};
use crate::history::Step;
use crate::part::Part;
use crate::search::{Query, Span};

/// Repairs that bring up others come to rest after four rounds at most in parts damaged at random. More only keeps two
/// that undo each other from going on for ever.
const MOST_ROUNDS: usize = 8;

impl Editor {
    /// What is wrong with the part. Only what changed since the last time is looked at, and nothing while
    /// [many lines move](Part::moves_many).
    pub fn issues(&self) -> Arc<[Issue]> {
        // Nobody else holds the checks, as they don't ask for issues themselves.
        let part = self.part().and_then(|part| Some((part, part.checks.try_borrow_mut().ok()?)));
        part.map_or_else(Arc::default, |(part, mut checks)| {
            if part.moves_many() { checks.last() } else { checks.follow(&self.subject(part)) }
        })
    }

    fn subject<'a>(&'a self, part: &'a Part) -> Subject<'a> {
        Subject {
            document: part.document(),
            name: part.name(),
            file: part.file(),
            library: self.library(),
            palette: self.palette(),
            limits: self.limits,
            author: &self.author,
        }
    }

    /// Repairs issues, all as one step for undo. Says how many are gone.
    pub fn fix(&mut self, issues: &[Issue]) -> Result<usize, Problem> {
        self.fix_as(issues, Step::New)
    }

    /// Repairs everything that needs no decision, also what a repair brings up, all as one step for undo. Says how many
    /// are gone.
    pub(crate) fn fix_all(&mut self) -> Result<usize, Problem> {
        let mut count = 0;
        for round in 0..MOST_ROUNDS {
            let mut found = self.issues().to_vec();
            found.retain(|issue| matches!(issue.kind.repair(), Repair::Safe(_)));
            count += match self.fix_as(&found, if round == 0 { Step::New } else { Step::Same }) {
                Ok(0) => break,
                Ok(fixed) => fixed,
                Err(problem) if round == 0 => return Err(problem),
                // The rest is worth keeping.
                Err(_) => break,
            };
        }
        Ok(count)
    }

    fn fix_as(&mut self, issues: &[Issue], step: Step) -> Result<usize, Problem> {
        let edit = fix(&self.subject(self.shown()?), issues);
        let is_unsigned = |issue: &Issue| issue.detail == Detail::Field(HeaderField::Author);
        if edit.is_empty() && self.author.to_string().is_empty() && issues.iter().any(is_unsigned) {
            return Err(Problem::NoName);
        }
        self.edit(&edit, Select::Same, step)?;
        let left = self.issues();
        let left: HashSet<&Issue> = left.iter().collect();
        Ok(issues.iter().filter(|issue| !left.contains(issue)).count())
    }

    /// Selects the lines that issues are about.
    pub fn inspect(&mut self, issues: &[Issue]) -> Result<(), Problem> {
        self.select(Selection::of_lines(issues.iter().filter_map(|issue| issue.line)))
    }

    /// Issues as text for other programs: the number of the line, then what is wrong.
    pub fn describe(&self, issues: &[Issue]) -> String {
        let Some(part) = self.part() else { return String::new() };
        let mut lines: Vec<(Option<usize>, String)> = issues
            .iter()
            .map(|issue| (issue.line.and_then(|id| part.document().position(id)), issue.words(part.document())))
            .collect();
        lines.sort();
        let line = |(position, words): &(Option<usize>, String)| match position {
            Some(position) => format!("{:<10} : {words}\r\n", format!("line {}", position + 1)),
            None => format!(" - {words}\r\n"),
        };
        lines.iter().map(line).collect()
    }

    /// Notes on which lines the text cursors are, with the main one in a column of the last line, and selects what the
    /// views show of them. Commands for lines work on these lines.
    pub fn put_cursor(&mut self, lines: impl IntoIterator<Item = usize>, column: usize) -> Result<(), Problem> {
        let part = self.part_mut()?;
        let found: Vec<_> = lines.into_iter().map_while(|at| part.document().line_at(at).cloned()).collect();
        let is_shown = |meaning| Drawn::of(meaning).is_some() || matches!(meaning, Meaning::Backdrop(_));
        let shown = found.iter().filter(|line| is_shown(line.meaning())).map(|line| line.id());
        let selection = Selection::of_lines(shown);
        let together = std::mem::take(&mut part.together);
        self.select(selection)?;
        let part = self.part_mut()?;
        part.marked = found.iter().map(|line| line.id()).collect();
        part.cursor = found.last().map(|line| (line.id(), column));
        // The point stays the same while the cursor is on one of its lines.
        if found.len() == 1 && together.iter().any(|(line, _)| Some(line) == part.marked.first()) {
            part.together = together;
        }
        Ok(())
    }

    /// Changes a point in all lines that use it from now on, whenever it is changed in one of them. Without a point it
    /// takes the one at the text cursor. Says in how many lines it is.
    pub fn tie_point(&mut self, point: Option<Point>) -> Result<usize, Problem> {
        let part = self.writable()?;
        let written = || {
            let line = part.document().line(part.cursor?.0)?;
            let Meaning::Shape(shape) = line.meaning() else { return None };
            Some(shape.points()[line.point_at(part.cursor?.1)?])
        };
        let point = point.or_else(written).ok_or(Problem::NoPoint)?;
        part.together = uses(part.document(), VertexKey::new(point));
        Ok(part.together.len())
    }

    /// Changes only single lines again.
    pub fn untie_point(&mut self) {
        if let Ok(part) = self.part_mut() {
            part.together.clear();
        }
    }

    /// Lets a line of the header say something else, see [`Header::set`].
    pub fn set_header(&mut self, field: HeaderField, values: &[String]) -> Result<(), Problem> {
        let part = self.shown()?;
        let edit = Header::read(part.document()).set(part.document(), field, values);
        self.edit(&edit, Select::Same, Step::New)
    }

    /// Puts lines below the text cursor, or into its line if that is empty. Gives the place behind the text.
    pub fn insert_text(&mut self, text: &str) -> Result<Span, Problem> {
        let part = self.shown()?;
        let document = part.document();
        let cursor = part.cursor.and_then(|(line, _)| document.position(line));
        let last = || document.text_before(document.len()).map_or(0, |(last, _)| last);
        let position = cursor.unwrap_or_else(last);
        let is_empty = document.is_blank(position);
        let position = position + usize::from(!is_empty);
        let lines: Vec<&str> = text.split('\n').collect();
        let (last, column) = (position + lines.len() - 1, lines.last().map_or(0, |line| line.len()));
        self.write(&[(position..position + usize::from(is_empty), lines)], Step::New)?;
        self.put_cursor(last..last + 1, column)?;
        Ok(Span::at(last, column))
    }

    /// Works out the formulas in the line of the text cursor. Says whether there were any.
    pub fn calculate(&mut self) -> Result<bool, Problem> {
        let part = self.writable()?;
        let Some((line, _)) = part.cursor else { return Ok(false) };
        let Some(text) = calculated(part.document(), line) else { return Ok(false) };
        self.rewrite(line, &text, Step::New)?;
        Ok(true)
    }

    /// Replaces some text if it is a match. Gives the place of the new text.
    pub fn replace(&mut self, query: &Query, span: Span) -> Result<Option<Span>, Problem> {
        let part = self.shown()?;
        let Some(line) = part.document().line_at(span.start.line).filter(|_| query.is_match(part.document(), span))
        else {
            return Ok(None);
        };
        let mut text = line.text().to_owned();
        text.replace_range(span.start.column..span.end.column, &query.replacement);
        let id = line.id();
        self.rewrite(id, &text, Step::New)?;
        Ok(Some(Span::within(span.start.line, span.start.column..span.start.column + query.replacement.len())))
    }

    /// Replaces all matches as one step, and says how many there were.
    pub fn replace_all(&mut self, query: &Query) -> Result<usize, Problem> {
        let document = self.shown()?.document();
        let (edit, count) = (query.replace_all(document), query.count(document));
        self.edit(&edit, Select::Same, Step::New).map(|()| count)
    }

    /// Puts lines in another order, see [`reorder`].
    pub(crate) fn arrange(&mut self, start: usize, order: &[usize]) -> Result<(), Problem> {
        let part = self.shown()?;
        let (edit, selection) = reorder(part.document(), start, order, part.selection());
        self.edit(&edit, Select::These(selection), Step::New)
    }

    /// Repairs the lines of the text cursor. What throws something away is only done if nothing else can be.
    pub(crate) fn fix_marked(&mut self) -> Result<usize, Problem> {
        let marked: BTreeSet<LineId> = self.shown()?.marked.iter().copied().collect();
        let mut found = self.issues().to_vec();
        found.retain(|issue| {
            issue.kind.repair().words().is_some() && issue.line.is_some_and(|line| marked.contains(&line))
        });
        let is_safe = |issue: &Issue| matches!(issue.kind.repair(), Repair::Safe(_));
        if found.iter().any(is_safe) {
            found.retain(is_safe);
        }
        self.fix(&found)
    }

    /// The next selected line behind the one that was shown last, or the first one.
    pub(crate) fn next_selected(&mut self) -> Result<usize, Problem> {
        let part = self.part_mut()?;
        let document = part.document();
        let points: Vec<_> = part.selection().points.keys().flat_map(|key| uses(document, *key)).collect();
        let lines = part.selection().lines.iter().chain(points.iter().map(|(line, _)| line));
        let lines = lines.chain(part.selection().inside.iter().map(|(line, _)| line));
        let mut positions: Vec<usize> = lines.filter_map(|line| document.position(*line)).collect();
        positions.sort_unstable();
        let last = part.shown.and_then(|line| document.position(line));
        let next = positions.iter().find(|at| Some(**at) > last).or(positions.first());
        let next = *next.ok_or(Problem::NothingSelected)?;
        part.shown = document.line_at(next).map(|line| line.id());
        Ok(next)
    }

    /// Where new lines go.
    pub fn place(&self) -> Place {
        let cursor = self.part().filter(|_| self.inserts_at_cursor).and_then(|part| {
            let document = part.document();
            let position = document.position(part.cursor?.0)?;
            // An empty line stays behind what is new.
            let before = if document.is_blank(position) { position.checked_sub(1) } else { Some(position) };
            let line = before.and_then(|before| document.line_at(before));
            Some(line.map_or(Place::Start, |line| Place::After(line.id())))
        });
        cursor.unwrap_or(Place::End)
    }
}

/// All lines of a part that use a point, with the number of the point in their shape.
pub(crate) fn uses(document: &Document, point: VertexKey) -> Vec<(LineId, usize)> {
    let of_line = |line: &Arc<ldraw::Line>| {
        let Meaning::Shape(shape) = line.meaning() else { return Vec::new() };
        let same = shape.points().iter().enumerate().filter(|(_, other)| VertexKey::new(**other) == point);
        same.map(|(at, _)| (line.id(), at)).collect()
    };
    document.lines().flat_map(of_line).collect()
}

/// A point of the shape in a line.
fn point_of(document: &Document, line: LineId, at: usize) -> Option<Point> {
    let Meaning::Shape(shape) = document.line(line)?.meaning() else { return None };
    shape.points().get(at).copied()
}

impl Part {
    /// Lets go of a tied point if it isn't the same in all its lines any more, as after they were put in order.
    pub(crate) fn check_tie(&mut self) {
        let document = self.document();
        let point = |(line, at): &(LineId, usize)| point_of(document, *line, *at).map(VertexKey::new);
        let mut points = self.together.iter().map(point);
        let first = points.next().flatten();
        if first.is_none() || points.any(|point| point != first) {
            self.together.clear();
        }
    }

    /// The same Edit with the changes that keep a tied point the same everywhere. If a shape would collapse, the other
    /// lines wait for the next change.
    pub(crate) fn tied(&self, edit: Edit) -> Edit {
        let [Change::Replace(typed, _)] = &edit.changes[..] else { return edit };
        let Ok(after) = self.document().apply(&edit) else { return edit };
        let others = || self.together.iter().filter(|(line, _)| line != typed);
        let old = others().find_map(|(line, at)| point_of(self.document(), *line, *at));
        let mut own = self.together.iter().filter(|(line, _)| line == typed);
        let new = own.find_map(|(line, at)| point_of(&after.document, *line, *at).filter(|new| Some(*new) != old));
        let Some(new) = new else { return edit };
        let mut all = edit.clone();
        for (line, at) in others() {
            let Some(line) = self.document().line(*line) else { continue };
            let Meaning::Shape(shape) = line.meaning() else { return edit };
            let mut rest = shape.points().iter().enumerate().filter(|(other, _)| other != at);
            if rest.any(|(_, other)| VertexKey::new(*other) == VertexKey::new(new)) {
                return edit;
            }
            all.changes.push(Change::Replace(line.id(), line.with_point(*at, new)));
        }
        all
    }
}
