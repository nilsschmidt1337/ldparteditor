use std::collections::HashMap;

use ldraw::{Document, FileKey, LineId};
use serde::{Deserialize, Serialize};
use tools::{Selection, Setup};

use super::{Home, Splice, spliced, splices};
use crate::history::Step;
use crate::part::Filing;
use crate::{Editor, Part, PartId};

/// Lets a second window work on the same parts as the first one.
///
/// The first window owns the parts, their past and their files. Both tell each other every change of a text and of what
/// is selected; everything else the second window asks for with an [`Errand`]. If both changed something before they
/// heard of each other, the first window is right and tells everything again.
#[derive(Debug)]
pub struct Mirror {
    is_first: bool,
    /// What the other window knows by now.
    known: HashMap<PartId, Known>,
    order: Vec<PartId>,
    project: String,
    /// Goes up whenever everything is told again. Changes from before mean nothing then.
    round: u32,
    /// How many changes were told and heard in this round.
    told: u32,
    heard: u32,
}

#[derive(Debug)]
struct Known {
    filing: Filing,
    document: Document,
    selection: Selection,
    steps: u64,
}

/// What one window tells the other.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Word {
    /// The second window is there and knows nothing.
    Hello,
    /// The project, the open parts in their order, and the one that was opened last if there is a new one.
    Parts {
        /// Goes up whenever everything is told again.
        round: u32,
        /// The project.
        project: String,
        /// The parts.
        copies: Vec<Copy>,
        /// The new one.
        shown: Option<PartId>,
    },
    /// A part says something else now, or something else is selected in it.
    Change(Change),
    /// Something that only the first window can do.
    Please(Errand),
    /// A message for the user.
    Say(String),
}

/// An open part, without what the other window knows already.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Copy {
    part: PartId,
    filing: Option<Filing>,
    document: Option<Document>,
}

/// A change of one part. Lines are named by their positions, since each window has its own names for new ones.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Change {
    part: PartId,
    round: u32,
    told: u32,
    heard: u32,
    splices: Vec<Splice>,
    lines: Vec<usize>,
    inside: Vec<(usize, u32)>,
    /// The points. Its lines and what is inside of them would have the wrong names.
    points: Selection,
    is_step: bool,
    /// Whether the part can go back and forward.
    travels: [bool; 2],
}

/// Something that the first window does for the second one.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Errand {
    /// A command with what it has to know, for the part that the second window shows.
    Command(Option<PartId>, String, Setup),
    /// Open a file of a library or the project.
    Open(FileKey),
    /// Open a file from the last time, with its project.
    OpenAgain(String, Home),
    /// Work in another project.
    Project(String),
    /// Close a part.
    Close(PartId),
}

impl Known {
    fn of(part: &Part) -> Self {
        Self {
            filing: part.filing().clone(),
            document: part.document().clone(),
            selection: part.selection().clone(),
            steps: part.history.steps(),
        }
    }
}

impl Mirror {
    /// For the window that owns the parts.
    pub fn first() -> Self {
        Self::new(true)
    }

    /// For the window that shows them as well.
    pub fn second() -> Self {
        Self::new(false)
    }

    fn new(is_first: bool) -> Self {
        Self { is_first, known: HashMap::new(), order: Vec::new(), project: String::new(), round: 0, told: 0, heard: 0 }
    }

    /// Everything that the other window doesn't know yet, in this order.
    pub fn tell(&mut self, editor: &Editor) -> Vec<Word> {
        let mut words = Vec::new();
        if self.is_first {
            words.extend(self.tell_parts(editor));
        }
        for part in editor.parts() {
            words.extend(self.tell_change(part).map(Word::Change));
        }
        words
    }

    fn tell_parts(&mut self, editor: &Editor) -> Option<Word> {
        let order: Vec<PartId> = editor.parts().iter().map(Part::id).collect();
        let shown = editor.current().filter(|id| !self.known.contains_key(id));
        let mut is_news = order != self.order || editor.project != self.project;
        let copy = |part: &Part| {
            let known = self.known.get(&part.id());
            let is_known = known.is_some_and(|known| known.filing.is_same(part.filing()));
            is_news |= !is_known;
            Copy {
                part: part.id(),
                filing: (!is_known).then(|| part.filing().clone()),
                document: known.is_none().then(|| part.document().clone()),
            }
        };
        let copies: Vec<Copy> = editor.parts().iter().map(copy).collect();
        if !is_news {
            return None;
        }
        self.known.retain(|id, _| order.contains(id));
        for part in editor.parts() {
            // Nobody has heard what is selected in a new one.
            let new = || Known { selection: Selection::default(), ..Known::of(part) };
            self.known.entry(part.id()).or_insert_with(new).filing = part.filing().clone();
        }
        self.order = order;
        self.project.clone_from(&editor.project);
        Some(Word::Parts { round: self.round, project: self.project.clone(), copies, shown })
    }

    fn tell_change(&mut self, part: &Part) -> Option<Change> {
        let known = self.known.get_mut(&part.id())?;
        let (document, selection) = (part.document(), part.selection());
        if known.document.is_same(document) && known.selection == *selection {
            return None;
        }
        self.told += 1;
        let position = |id: &LineId| document.position(*id);
        let change = Change {
            part: part.id(),
            round: self.round,
            told: self.told,
            heard: self.heard,
            splices: splices(&known.document, document),
            lines: selection.lines.iter().filter_map(position).collect(),
            inside: selection.inside.iter().filter_map(|(id, at)| Some((position(id)?, *at))).collect(),
            points: Selection { points: selection.points.clone(), ..Selection::default() },
            is_step: part.history.steps() != known.steps,
            travels: [part.can_undo(), part.can_redo()],
        };
        *known = Known::of(part);
        Some(change)
    }

    /// Takes what the other window told. What it asks for has to be done by whoever has the files.
    pub fn hear(&mut self, editor: &mut Editor, word: Word) -> Option<Word> {
        match word {
            Word::Hello => self.begin_again(self.round + 1),
            Word::Parts { round, project, copies, shown } => {
                editor.project = project;
                self.take_parts(editor, round, copies, shown);
            }
            Word::Change(change) => self.take_change(editor, change),
            Word::Please(_) | Word::Say(_) => return Some(word),
        }
        None
    }

    /// Forgets what the other window knows.
    fn begin_again(&mut self, round: u32) {
        *self = Self { round, ..Self::new(self.is_first) };
    }

    fn take_parts(&mut self, editor: &mut Editor, round: u32, copies: Vec<Copy>, shown: Option<PartId>) {
        if round != self.round {
            self.begin_again(round);
        }
        let order: Vec<PartId> = copies.iter().map(|copy| copy.part).collect();
        let gone: Vec<PartId> = editor.parts().iter().map(Part::id).filter(|id| !order.contains(id)).collect();
        gone.into_iter().for_each(|id| editor.close(id));
        for (at, copy) in copies.into_iter().enumerate() {
            let (id, is_whole) = (copy.part, copy.document.is_some());
            editor.mirror(copy);
            editor.move_part(id, at);
            // What was changed here meanwhile is told as usual.
            if let Some(part) = editor.get(id).filter(|_| is_whole) {
                self.known.insert(id, Known::of(part));
            }
        }
        if let Some(shown) = shown {
            editor.show(shown);
        }
        self.known.retain(|id, _| order.contains(id));
    }

    fn take_change(&mut self, editor: &mut Editor, change: Change) {
        if change.round != self.round {
            return;
        }
        if change.heard != self.told || change.told != self.heard + 1 {
            tracing::debug!(self.is_first, "both windows changed something at once");
            if self.is_first {
                self.begin_again(self.round + 1);
            }
            return;
        }
        self.heard = change.told;
        let id = change.part;
        editor.follow(change, self.is_first);
        if let Some(part) = editor.get(id) {
            self.known.insert(id, Known::of(part));
        }
    }
}

impl Editor {
    /// Takes a part as the first window has it.
    fn mirror(&mut self, copy: Copy) {
        let Copy { part: id, filing: Some(filing), document } = copy else { return };
        if let Some(document) = document {
            let part = Part::new(id, filing.home.clone(), false, document);
            match self.parts.iter().position(|part| part.id() == id) {
                Some(at) => self.parts[at] = part,
                None => self.parts.push(part),
            }
        }
        let Ok(part) = self.get_mut(id) else { return };
        let old = part.home().key();
        part.file_as(filing);
        self.update_library(|library| library.remove(&old));
        self.publish(id);
    }

    /// Changes a part as the other window did.
    fn follow(&mut self, change: Change, owns_past: bool) {
        let shown = self.current();
        let Ok(part) = self.get_mut(change.part) else { return };
        let Ok(applied) = part.document().apply(&spliced(part.document(), &change.splices)) else { return };
        let document = applied.document;
        let name = |at: usize| document.line_at(at).map(|line| line.id());
        let selection = Selection {
            lines: change.lines.into_iter().filter_map(name).collect(),
            inside: change.inside.into_iter().filter_map(|(at, inside)| Some((name(at)?, inside))).collect(),
            ..change.points
        };
        part.let_go();
        part.carried = None;
        if change.splices.is_empty() {
            part.history.select(selection);
            part.version += 1;
        } else {
            let step = if change.is_step { Step::New } else { Step::Same };
            part.change(document, selection, step);
        }
        if !owns_past {
            part.travels = Some(change.travels);
        }
        // The parts that use it have to see what it says.
        if shown != Some(change.part) {
            self.publish(change.part);
        }
    }
}
