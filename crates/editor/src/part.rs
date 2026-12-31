use std::cell::{Cell, Ref, RefCell};
use std::collections::BTreeSet;
use std::sync::Arc;

use decimal::Decimal;
use ldraw::{Checks, Document, Drawn, FileKey, Layer, Line, LineId, Point};
use mesh::{Matrix, Placement, VertexKey};
use painter::Carry;
use serde::{Deserialize, Serialize};
use tools::{Carried, Grip, Output, Refusal, Select, Selection, Setup, Tool, pivot};

use crate::Home;
use crate::history::{History, Moment, Step};
use crate::text::uses;
use crate::{Contents, Handle};

/// Names an open part for as long as the program runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PartId(pub(crate) u32);

/// A part that is open.
#[derive(Debug)]
pub struct Part {
    id: PartId,
    filing: Filing,
    file: FileKey,
    pub(crate) history: History,
    /// Goes up with every change, so that late answers can be told from fitting ones.
    pub(crate) version: u64,
    /// The point that was selected last. It may not be selected any more.
    pub(crate) last_point: Option<VertexKey>,
    pub(crate) trial: Option<Trial>,
    pub(crate) drag: Option<Drag>,
    /// Where the handles are and which way they point, if they don't follow what is selected.
    pub(crate) pivot: Option<Placement<Decimal>>,
    /// The middle of what is selected, and for which version of the part that was calculated.
    pub(crate) middle: Cell<Option<(u64, Point)>>,
    /// What it is made of, and the lines where that was found.
    contents: RefCell<(Document, Contents)>,
    /// What is selected in words, and for which version of the part.
    selected: RefCell<(Option<u64>, Option<String>)>,
    /// What it said before the file that is carried over it.
    pub(crate) carried: Option<Document>,
    /// Whether it can go back and forward, if another window has its past.
    pub(crate) travels: Option<[bool; 2]>,
    /// The lines that commands for lines work on.
    pub(crate) marked: Vec<LineId>,
    /// The line with the text cursor, and the byte in it.
    pub(crate) cursor: Option<(LineId, usize)>,
    /// Where the point is written that changes in all lines together: in which line, as which point of its shape.
    pub(crate) together: Vec<(LineId, usize)>,
    /// The selected line that the text showed last.
    pub(crate) shown: Option<LineId>,
    /// They follow the part whenever somebody asks for its issues.
    pub(crate) checks: RefCell<Checks>,
}

/// Where a part is, and what is saved of it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Filing {
    /// Where its file is, or will be once it is saved.
    pub home: Home,
    pub file: File,
    /// What that file says, or how a part without one began.
    pub begun: Document,
}

/// The file that a part is in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum File {
    None,
    There(Home),
    /// Somebody took it away, but it may come back: many programs replace a file that way.
    Away(Home),
}

impl Filing {
    pub fn is_same(&self, other: &Self) -> bool {
        self.home == other.home && self.file == other.file && self.begun.is_same(&other.begun)
    }
}

/// A tool that shows what it would do.
#[derive(Clone, Debug)]
pub struct Trial {
    /// The tool.
    pub tool: &'static Tool,
    /// Its settings.
    pub setup: Setup,
    /// What it said, and about which version of the part.
    pub(crate) outcome: Option<(u64, Result<Answer, Refusal>)>,
}

/// What a tool would do with the part as it is.
#[derive(Clone, Debug)]
pub struct Answer {
    /// What the tool says.
    pub output: Output,
    /// The part as it would be.
    pub document: Document,
    /// The lines that would be new or say something else.
    pub changed: BTreeSet<LineId>,
    /// The new ones among them.
    pub added: Vec<LineId>,
}

/// Something that is being moved.
#[derive(Clone, Debug)]
pub struct Drag {
    pub grip: Grip,
    pub start: Moment,
    /// Where the handles were.
    pub pivot: Placement<Decimal>,
    /// The middle of what is selected at that time, if it was known and all of it moves.
    pub middle: Option<Point>,
    /// The lines that aren't selected and move along.
    pub followers: BTreeSet<LineId>,
    /// What only changes its place.
    pub carried: Arc<Carried>,
    /// The version of the part when it was grabbed.
    pub version: u64,
    /// Where it is now, seen from where it was.
    pub by: Placement<Decimal>,
    /// Whether it was somewhere else since it was grabbed.
    pub has_moved: bool,
    /// The handle by which it follows the pointer without a pressed button.
    pub instant: Option<Handle>,
}

impl Drag {
    /// Where the handles are now.
    pub fn pivot(&self) -> Placement<Decimal> {
        pivot::carried(&self.pivot, &self.by)
    }

    /// The same if what only changes its place can be drawn as it was before, but there. Not before it moves, as then
    /// all is there already, and not if it is mirrored or flat, as that changes the form.
    pub fn carries(&self) -> Option<Carry<'_>> {
        let is_form_kept = self.has_moved && self.by.to::<f64>().matrix.determinant() > 0.0;
        let Moment { document, selection, .. } = &self.start;
        is_form_kept.then(|| Carry { carried: &self.carried, document, points: &selection.points, by: self.by.to() })
    }
}

impl Part {
    pub(crate) fn new(id: PartId, home: Home, is_saved: bool, document: Document) -> Self {
        Self {
            id,
            file: home.key(),
            history: History::new(document.clone(), home.clone()),
            filing: Filing {
                file: if is_saved { File::There(home.clone()) } else { File::None },
                home,
                begun: document,
            },
            version: 0,
            last_point: None,
            trial: None,
            drag: None,
            pivot: None,
            middle: Cell::new(None),
            contents: RefCell::default(),
            selected: RefCell::default(),
            carried: None,
            travels: None,
            marked: Vec::new(),
            cursor: None,
            together: Vec::new(),
            shown: None,
            checks: RefCell::default(),
        }
    }

    /// Its lasting name in the program.
    pub const fn id(&self) -> PartId {
        self.id
    }

    /// The name of its file.
    pub fn name(&self) -> &str {
        self.filing.home.name()
    }

    /// Where its file is, or will be once it is saved.
    pub const fn home(&self) -> &Home {
        &self.filing.home
    }

    /// How other files find it.
    pub const fn file(&self) -> Option<&FileKey> {
        Some(&self.file)
    }

    /// Where it is saved now.
    pub const fn saved(&self) -> Option<&Home> {
        match &self.filing.file {
            File::There(home) => Some(home),
            File::None | File::Away(_) => None,
        }
    }

    /// Where its file is, or was before somebody took it away.
    pub(crate) const fn followed(&self) -> Option<&Home> {
        match &self.filing.file {
            File::There(home) | File::Away(home) => Some(home),
            File::None => None,
        }
    }

    pub(crate) const fn filing(&self) -> &Filing {
        &self.filing
    }

    /// Whether the last change can be taken back.
    pub fn can_undo(&self) -> bool {
        self.travels.map_or_else(|| self.history.can_undo(), |[back, _]| back)
    }

    /// Whether a change that was taken back can be made again.
    pub fn can_redo(&self) -> bool {
        self.travels.map_or_else(|| self.history.can_redo(), |[_, forward]| forward)
    }

    /// What its file said the last time it was read or written, if it has one.
    pub fn saved_document(&self) -> Option<&Document> {
        self.saved().map(|_| &self.filing.begun)
    }

    /// Whether it was never saved.
    pub const fn is_new(&self) -> bool {
        self.saved().is_none()
    }

    /// Whether something of it is lost if it goes away now: its file is missing, has another name or says something
    /// else, and it isn't a draft that nobody has done anything with.
    pub fn is_unsaved(&self) -> bool {
        self.is_changed() && !self.is_untouched()
    }

    /// Whether everything in it, also its name, was made by the program.
    pub fn is_untouched(&self) -> bool {
        let draws = |line: &Arc<Line>| Drawn::of(line.meaning()).is_some();
        self.is_draft()
            && self.followed().is_none()
            && *self.document() == self.filing.begun
            && !self.document().lines().any(draws)
    }

    /// Whether it is new and has a name that the program made up.
    pub fn is_draft(&self) -> bool {
        self.is_new() && crate::project::is_draft(self.name())
    }

    /// Whether it can only be looked at, like all files of the official library.
    pub fn is_read_only(&self) -> bool {
        self.file.layer == Layer::Official
    }

    /// The lines that commands for lines work on: those of the text cursor, or what was selected after that.
    pub fn marked(&self) -> &[LineId] {
        &self.marked
    }

    /// Whether a point changes in all lines together, see [`Editor::tie_point`](crate::Editor::tie_point).
    pub fn ties_point(&self) -> bool {
        !self.together.is_empty()
    }

    /// The lines with that point, and as which point of their shape.
    pub fn tied_points(&self) -> &[(LineId, usize)] {
        &self.together
    }

    /// The position of the first line that is selected, or that has something that is.
    pub fn first_selected(&self) -> Option<usize> {
        let lines = self.marked.iter().chain(self.together.iter().map(|(line, _)| line));
        let lines = lines.chain(self.selection().inside.iter().map(|(line, _)| line));
        lines.filter_map(|line| self.document().position(*line)).min()
    }

    /// The part as it is now.
    pub const fn document(&self) -> &Document {
        &self.history.now().document
    }

    /// The part without what is held right now, as nobody knows yet where that ends up.
    pub(crate) fn settled(&self) -> &Document {
        self.drag.as_ref().map_or_else(|| self.document(), |drag| &drag.start.document)
    }

    /// What is selected.
    pub const fn selection(&self) -> &Selection {
        &self.history.now().selection
    }

    /// The middle of what is selected, if it was calculated since the part changed last.
    pub(crate) fn known_middle(&self) -> Option<Point> {
        self.middle.get().filter(|(version, _)| *version == self.version).map(|(_, middle)| middle)
    }

    /// What isn't shown and can't be selected in the views.
    pub const fn hidden(&self) -> &Selection {
        &self.history.now().hidden
    }

    /// Whether its file is missing, has another name or says something else.
    pub fn is_changed(&self) -> bool {
        let Filing { home, begun, .. } = &self.filing;
        self.saved() != Some(home) || !self.document().is_same(begun) && self.document() != begun
    }

    /// The tool that shows what it would do, if one does.
    pub const fn trial(&self) -> Option<&Trial> {
        self.trial.as_ref()
    }

    /// The answer of that tool, if it fits the part as it is now.
    pub fn answer(&self) -> Option<&Answer> {
        self.outcome()?.as_ref().ok()
    }

    /// Why that tool can't do anything with the part as it is now.
    pub fn refusal(&self) -> Option<&Refusal> {
        self.outcome()?.as_ref().err()
    }

    pub(crate) fn outcome(&self) -> Option<&Result<Answer, Refusal>> {
        let (version, outcome) = self.trial.as_ref()?.outcome.as_ref()?;
        (*version == self.version).then_some(outcome)
    }

    /// The tool that shows a change which isn't made yet, so that nobody takes the picture of it for the part.
    pub fn pending(&self) -> Option<&'static Tool> {
        let shows_change = !self.answer()?.output.edit.is_empty() && !self.is_read_only();
        self.trial().filter(|_| shows_change).map(|trial| trial.tool)
    }

    /// The part as the views show it: as it is now, or as the tool would make it.
    pub fn shown(&self) -> &Document {
        self.answer().map_or(self.document(), |answer| &answer.document)
    }

    /// What it is made of.
    pub fn contents(&self) -> Ref<'_, Contents> {
        // Nothing that moves becomes something else.
        let now = self.drag.as_ref().map_or_else(|| self.document(), |drag| &drag.start.document);
        if !self.contents.borrow().0.is_same(now) {
            let (before, contents) = &mut *self.contents.borrow_mut();
            contents.follow(before, now);
            *before = now.clone();
        }
        Ref::map(self.contents.borrow(), |(_, contents)| contents)
    }

    /// What is selected in words, by kind.
    pub fn selected(&self) -> Option<String> {
        // Nothing that moves becomes something else.
        let version = self.drag.as_ref().map_or(self.version, |drag| drag.version);
        let mut known = self.selected.borrow_mut();
        if known.0 != Some(version) {
            *known = (Some(version), crate::status::selected(self));
        }
        known.1.clone()
    }

    /// Whether so much of it is on its way to another place that writing and checking it can't keep up. Both wait until
    /// it is there.
    pub fn moves_many(&self) -> bool {
        const AT_ONCE: usize = 2_000;
        self.drag.as_ref().is_some_and(|drag| drag.grip.len() > AT_ONCE)
    }

    /// The lines that would be different if the user let go or accepted what a tool shows.
    pub fn preview(&self) -> Option<&BTreeSet<LineId>> {
        let dragged = self.drag.as_ref().filter(|drag| drag.by != Placement::IDENTITY).map(|drag| &drag.followers);
        dragged.or_else(|| self.answer().map(|answer| &answer.changed))
    }

    /// Notes that there is a file with this content.
    pub(crate) fn note_saved(&mut self, home: Home, document: Document) {
        (self.filing.file, self.filing.begun) = (File::There(home), document);
    }

    /// Takes what another window knows about its file.
    pub(crate) fn file_as(&mut self, filing: Filing) {
        self.file = filing.home.key();
        self.filing = filing;
    }

    /// Gives it another place.
    pub(crate) fn move_to(&mut self, home: Home) {
        self.file = home.key();
        self.filing.home = home;
    }

    /// Notes that it belongs to no file any more, so all of it has to be saved.
    pub(crate) fn note_gone(&mut self) {
        if self.followed().is_some() {
            (self.filing.file, self.filing.begun) = (File::None, Document::default());
        }
    }

    /// Notes whether its file is there now. Until it comes back all of the part has to be saved.
    pub(crate) fn note_there(&mut self, is_there: bool) {
        if let Some(home) = self.followed().cloned() {
            self.filing.file = if is_there { File::There(home) } else { File::Away(home) };
        }
    }

    /// What is selected after a change that says so itself.
    pub(crate) fn selected_after(&mut self, select: Select, added: &[LineId]) -> Selection {
        match select {
            Select::Same => self.selection().clone(),
            Select::Added => Selection::of_lines(added.iter().copied()),
            Select::These(selection) => {
                self.marked = selection.lines.iter().copied().collect();
                selection
            }
        }
    }

    /// Changes what a part says and what is selected in it. What is hidden stays hidden.
    pub(crate) fn change(&mut self, document: Document, selection: Selection, step: Step) {
        self.become_like(Moment { document, selection, hidden: self.hidden().clone() }, step);
    }

    /// The one way in which a part changes. Whoever is moving something in it takes hold again.
    pub(crate) fn become_like(&mut self, mut next: Moment, step: Step) {
        self.let_go();
        self.carried = None;
        next.selection.keep_to(&next.document, self.document());
        next.hidden.keep_to(&next.document, self.document());
        let before = self.document().clone();
        self.history.change(next, self.filing.home.clone(), step);
        self.settle(&before);
    }

    /// Ends a movement: what is held stays where it is now, in one step for undo. Nothing else may change the part while
    /// something is held, as going on to move it would undo that.
    pub(crate) fn let_go(&mut self) {
        if let Some(mut drag) = self.drag.take().filter(|drag| drag.by != Placement::IDENTITY) {
            self.pivot = self.pivot.map(|_| drag.pivot());
            if drag.by.matrix != Matrix::IDENTITY {
                let (edit, points) = drag.grip.moved_with_points(&drag.by);
                if let Ok(applied) = drag.start.document.apply(&edit) {
                    self.history.adjust(applied.document, points);
                    self.version += 1;
                }
            }
            self.history.remember(drag.start);
            self.check_tie();
        }
    }

    /// Lets commands for lines, and the text, work on what is selected now.
    pub(crate) fn follow_selection(&mut self) {
        let selection = self.selection();
        let marked = selection.lines.iter().copied().collect();
        // A single point can be changed in the text at once.
        let alone = selection.lines.is_empty() && selection.inside.is_empty() && !self.is_read_only();
        let point = selection.points.keys().next().filter(|_| alone && selection.points.len() == 1);
        (self.together, self.marked) = (point.map(|point| uses(self.document(), *point)).unwrap_or_default(), marked);
    }

    /// Goes to another moment that was there before, also with its file.
    pub(crate) fn travel(&mut self, go: impl FnOnce(&mut History) -> bool) -> bool {
        self.let_go();
        self.carried = None;
        let before = self.document().clone();
        let went = go(&mut self.history);
        if went {
            self.settle(&before);
        }
        went
    }

    /// Lets everything that belongs to lines fit the part as it is now.
    fn settle(&mut self, before: &Document) {
        let now = &self.history.now().document;
        self.marked.retain(|line| now.position(*line).is_some());
        // Without its line, the text cursor goes to what is there instead, or else to the line before, as in the text.
        let lost = self.cursor.filter(|(line, _)| now.position(*line).is_none());
        if let Some(at) = lost.and_then(|(line, _)| before.position(line)) {
            let instead = now.changed_ranges(before).into_iter().find(|(old, _)| old.contains(&at));
            let at = instead.map_or(0, |(_, new)| new.start.saturating_sub(usize::from(new.is_empty())));
            self.cursor = now.line_at(at).map(|line| (line.id(), 0));
            if self.marked.is_empty() {
                self.marked.extend(self.cursor.map(|(line, _)| line));
            }
        }
        self.check_tie();
        self.version += 1;
    }
}
