//! Copying lines, also out of used files, and putting them into a part.

use ldraw::{Change, Drawn, Edit, Line};
use mesh::Matrix;
use tools::{Clip, Kinds, Refusal, Select, Selection};

use crate::{Editor, Problem, Step, Viewing};

impl Editor {
    /// What is selected as lines that can go anywhere.
    pub(crate) fn selected_lines(&self) -> Result<Clip, Problem> {
        let part = self.shown()?;
        Ok(Clip::selected(part.document(), part.file(), self.library(), part.selection()))
    }

    /// Remembers what is selected. Answers with the text for other programs, or nothing if nothing is selected.
    pub fn copy(&mut self, viewing: &Viewing) -> Result<Option<String>, Problem> {
        self.clip = self.selected_lines()?;
        let axes = if viewing.handling.is_global { Matrix::IDENTITY } else { self.pivot().matrix };
        Ok((!self.clip.is_empty()).then(|| self.clip.text(&axes)))
    }

    /// Deletes what is selected, and shapes of which all points are selected, or even one if neighbours follow.
    pub fn delete(&mut self, viewing: &Viewing) -> Result<(), Problem> {
        self.writable()?;
        let part = self.shown()?;
        let (document, selection) = (part.document(), part.selection());
        if selection.is_empty() {
            return Err(Problem::NothingSelected);
        }
        let is_deleted = |line: &Line| {
            let points = line.meaning().shape().map(|shape| shape.points());
            selection.lines.contains(&line.id())
                || points.is_some_and(|points| match viewing.handling.takes_neighbours {
                    true => points.iter().any(|point| selection.has_points(&[*point])),
                    false => selection.has_points(points),
                })
        };
        let lines = document.lines().filter(|line| is_deleted(line)).map(|line| line.id());
        let edit: Edit = document.with_statements(lines).into_iter().map(Change::Remove).collect();
        if edit.is_empty() {
            return Err(if selection.is_all_inside() { Refusal::InSubpart.into() } else { Problem::OnlyPoints });
        }
        self.edit(&edit, Select::These(Selection::default()), Step::New)
    }

    /// What was copied last.
    pub const fn clip(&self) -> &Clip {
        &self.clip
    }

    /// Adds what was copied, as far as its kinds can be selected, and selects it. Neighbours don't move from then on,
    /// unless the user wants that, so that the copy can be pulled off what it came from.
    pub fn paste(&mut self, clip: &Clip, viewing: &mut Viewing) -> Result<(), Problem> {
        self.insert(clip, viewing.kinds)?;
        viewing.handling.takes_neighbours &= !self.pasted_is_free;
        Ok(())
    }

    /// Adds what was copied in one step and selects what can be seen of it.
    pub(crate) fn insert(&mut self, clip: &Clip, kinds: Kinds) -> Result<(), Problem> {
        let lines = clip.lines(kinds, self.adds_clockwise());
        if clip.is_empty() || lines.is_empty() {
            return Err(Problem::NothingCopied);
        }
        self.edit(&Change::Insert(self.place(), lines).into(), Select::Added, Step::New)?;
        let part = self.shown()?;
        let mut selection = part.selection().clone();
        selection.lines.retain(|id| part.document().line(*id).is_some_and(|line| Drawn::of(line.meaning()).is_some()));
        self.select(selection)
    }
}
