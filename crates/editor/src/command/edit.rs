use tools::{Axes, Kinds, Selection};

use super::Action::Do;
use super::{Command, Group, always, has_selection, needs};
use crate::history::History;
use crate::{Adding, Editor, Part, Problem, Viewing};

table! {
    Edit;
    "undo" "Undo" [] ["Ctrl+Z"] |editor| can_travel(editor, Part::can_undo, "change to undo"), does!(|editor, _| travel(editor, true));
    "redo" "Redo" [] ["Ctrl+Y", "Ctrl+Shift+Z"] |editor| can_travel(editor, Part::can_redo, "change to redo"),
        does!(|editor, _| travel(editor, false));
    "delete" "Delete" ["Delete Selection"] ["Delete"] has_selection, does!(|editor, viewing| editor.delete(viewing));
    "cancel" "Cancel" [] ["Escape"] always, does!(cancel);
}

/// Whether there is a step to go to, while nothing is held.
fn can_travel(editor: &Editor, can: fn(&Part) -> bool, step: &'static str) -> Result<(), Problem> {
    needs(editor, |part| can(part) && part.drag.is_none(), Problem::Nothing(step))
}

fn travel(editor: &mut Editor, back: bool) -> Result<Option<&'static str>, Problem> {
    let went = editor.travel(if back { History::undo } else { History::redo })?;
    let nothing = if back { "Nothing to undo" } else { "Nothing to redo" };
    Ok((!went).then_some(nothing))
}

/// Ends what is going on, and first what was begun last. Limits that could be forgotten are gone then too.
fn cancel(editor: &mut Editor, viewing: &mut Viewing) -> Result<(), Problem> {
    viewing.kinds = Kinds::ALL;
    (viewing.handling.axes, viewing.handling.touched) = (Axes::NONE, None);
    viewing.snap.length = None;
    let was_moving = editor.put_back();
    if let Some(adding) = viewing.adding.take() {
        viewing.adding = adding.has_begun().then(|| Adding::new(adding.what));
    } else if was_moving {
        // That was all that went on.
    } else if editor.part().is_some_and(|part| part.trial().is_some()) {
        editor.drop_tool();
    } else if editor.part().is_some() {
        editor.select(Selection::default())?;
    }
    Ok(())
}
