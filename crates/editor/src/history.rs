use std::collections::{BTreeMap, VecDeque};

use ldraw::{Document, Point};
use mesh::VertexKey;
use tools::Selection;

use crate::Home;

/// A part at one moment: what it says and what was selected.
#[derive(Clone, Debug, Default)]
pub struct Moment {
    /// The text and its meaning.
    pub document: Document,
    /// What is selected.
    pub selection: Selection,
    /// What isn't shown. Points are hidden with the shapes that use them, so there are none in it.
    pub hidden: Selection,
}

impl Moment {
    /// How much room it takes besides the text.
    fn size(&self) -> usize {
        self.selection.len() + self.hidden.len()
    }
}

/// Which moment of all that a part had. Undo and every step lead to another one, redo leads back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct When {
    steps: u64,
    behind: usize,
}

/// Whether a change is a step of its own for undo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// It is.
    New,
    /// It goes on with the one before, as while dragging or typing.
    Same,
}

/// How many steps can be undone. Moments share all lines that are equal, so each one is small.
const DEEPEST: usize = 5_000;
/// How much may be selected or hidden in all past moments together, as every one keeps that for itself. The last step
/// can be undone in any case.
const LARGEST: usize = 4_000_000;

/// All moments of a part since it was opened, each with the place that its file had.
#[derive(Clone, Debug)]
pub struct History {
    past: VecDeque<(Moment, Home)>,
    /// The size of all of them.
    size: usize,
    now: (Moment, Home),
    future: Vec<(Moment, Home)>,
    /// How many steps were made at all.
    steps: u64,
}

impl History {
    /// Starts with a document.
    pub fn new(document: Document, home: Home) -> Self {
        let now = (Moment { document, ..Moment::default() }, home);
        Self { past: VecDeque::new(), size: 0, now, future: Vec::new(), steps: 0 }
    }

    /// The present.
    pub const fn now(&self) -> &Moment {
        &self.now.0
    }

    /// Where the file is at present.
    pub const fn home(&self) -> &Home {
        &self.now.1
    }

    /// How many steps were made since the part was opened, also those that were undone.
    pub const fn steps(&self) -> u64 {
        self.steps
    }

    /// How to know the present again.
    pub fn when(&self) -> When {
        When { steps: self.steps, behind: self.past.len() }
    }

    /// Selects something else, which is no step of its own.
    pub fn select(&mut self, selection: Selection) {
        self.now.0.selection = selection;
    }

    /// Goes on to another moment.
    pub fn change(&mut self, next: Moment, home: Home, step: Step) {
        let before = std::mem::replace(&mut self.now, (next, home));
        match step {
            Step::New => self.keep(before),
            Step::Same => self.future.clear(),
        }
    }

    /// Makes one step of everything that is different now from a moment before, while its file was where it is now.
    pub fn remember(&mut self, before: Moment) {
        self.keep((before, self.now.1.clone()));
    }

    fn keep(&mut self, mut before: (Moment, Home)) {
        before.0.document.forget_positions();
        self.future.clear();
        self.steps += 1;
        self.size += before.0.size();
        self.past.push_back(before);
        while self.past.len() > DEEPEST || self.size > LARGEST && self.past.len() > 1 {
            self.size -= self.past.pop_front().map_or(self.size, |first| first.0.size());
        }
    }

    /// Goes back one step. Says whether there was one.
    pub fn undo(&mut self) -> bool {
        let Some(before) = self.past.pop_back() else { return false };
        self.size -= before.0.size();
        self.future.push(std::mem::replace(&mut self.now, before));
        true
    }

    /// Changes the present without a step, with the same lines and points in other places. Undo doesn't know of it
    /// before [`remember`](Self::remember) tells.
    pub fn adjust(&mut self, document: Document, points: BTreeMap<VertexKey, Point>) {
        self.now.0.document = document;
        self.now.0.selection.points = points;
    }

    /// Goes back one step as if it never was there. Says whether there was one.
    pub fn take_back(&mut self) -> bool {
        self.undo() && self.future.pop().is_some()
    }

    /// Goes forward again. Says whether there was a step.
    pub fn redo(&mut self) -> bool {
        let Some(after) = self.future.pop() else { return false };
        self.size += self.now.0.size();
        self.past.push_back(std::mem::replace(&mut self.now, after));
        true
    }

    /// Whether [`History::undo`] would do something.
    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    /// Whether [`History::redo`] would do something.
    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use ldraw::{Kind, Layer, LineId};

    use super::*;

    #[test]
    fn the_last_step_can_always_be_undone() {
        let many = (0..=LARGEST as u32).map(|at| (LineId::from_number(0), at)).collect();
        let selection = Selection { inside: many, ..Selection::default() };
        let home = Home::new(Layer::Project, Kind::Part, "a.dat");
        let mut history = History::new(Document::default(), home.clone());
        history.change(Moment { selection, ..Moment::default() }, home.clone(), Step::New);
        history.change(Moment::default(), home, Step::New);
        assert_eq!([history.undo(), history.undo()], [true, false]);
    }
}
