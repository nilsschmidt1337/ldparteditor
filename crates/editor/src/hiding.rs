//! Hiding parts of a part to see the rest. It is a step for undo, but never in the file.

use std::sync::Arc;

use ldraw::{Drawn, Line};
use tools::{Kinds, Selecting, Selection};

use crate::history::{Moment, Step};
use crate::{Editor, Problem};

impl Editor {
    /// Hides what is selected.
    pub fn hide(&mut self) -> Result<(), Problem> {
        self.with_chosen(Selection::add)
    }

    /// Shows what is selected again, as it can be in the text.
    pub fn show_selected(&mut self) -> Result<(), Problem> {
        self.with_chosen(|hidden, selection| hidden.remove(&selection))
    }

    /// Shows everything again.
    pub fn show_all(&mut self) -> Result<(), Problem> {
        let selection = self.part_mut()?.selection().clone();
        self.conceal(Selection::default(), selection)
    }

    /// Shows what is selected and nothing else.
    pub fn show_only(&mut self) -> Result<(), Problem> {
        let selection = self.chosen()?;
        let part = self.shown()?;
        let nothing = Selection::default();
        let selecting = Selecting::new(part.document(), part.file(), self.library(), &selection, &nothing);
        let hidden = Selection { points: nothing.points.clone(), ..selecting.inverse(Kinds::ALL) };
        self.conceal(hidden, selection)
    }

    /// Shows the part up to the first selected line, and selects all of that.
    pub fn show_until(&mut self) -> Result<(), Problem> {
        let selection = self.chosen()?;
        let document = self.part_mut()?.document();
        let last = selection.touched().filter_map(|line| document.position(line)).min();
        let drawn = document.lines().enumerate().filter(|(_, line)| Drawn::of(line.meaning()).is_some());
        let (shown, hidden): (Vec<_>, Vec<_>) = drawn.partition(|(at, _)| Some(*at) <= last);
        let of = |lines: Vec<(usize, &Arc<Line>)>| Selection::of_lines(lines.into_iter().map(|(_, line)| line.id()));
        let (hidden, shown) = (of(hidden), of(shown));
        self.conceal(hidden, shown)
    }

    /// The selected lines and single shapes.
    fn chosen(&mut self) -> Result<Selection, Problem> {
        let selection = Selection { points: Default::default(), ..self.part_mut()?.selection().clone() };
        if selection.is_empty() { Err(Problem::NothingSelected) } else { Ok(selection) }
    }

    /// Adds what is selected to what is hidden or takes it away, and selects nothing.
    fn with_chosen(&mut self, change: impl FnOnce(&mut Selection, Selection)) -> Result<(), Problem> {
        let selection = self.chosen()?;
        let mut hidden = self.part_mut()?.hidden().clone();
        change(&mut hidden, selection);
        self.conceal(hidden, Selection::default())
    }

    fn conceal(&mut self, hidden: Selection, selection: Selection) -> Result<(), Problem> {
        let part = self.part_mut()?;
        if *part.hidden() != hidden || *part.selection() != selection {
            part.become_like(Moment { document: part.document().clone(), selection, hidden }, Step::New);
        }
        Ok(())
    }
}
