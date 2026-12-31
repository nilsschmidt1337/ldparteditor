use super::Action::Do;
use super::{Command, Group, Request, has_part, has_selection, needs};
use crate::{Editor, Problem, Viewing};

table! {
    Edit;
    "copy" "Copy" [] ["Ctrl+C"] has_part, does!(copy);
    "cut" "Cut" [] ["Ctrl+X"] has_selection, does!(|editor, viewing| {
        let done = copy(editor, viewing)?;
        editor.delete(viewing)?;
        Ok(done)
    });
    "paste" "Paste" [] ["Ctrl+V"] |editor| needs(editor, |_| !editor.clip().is_empty(), Problem::NothingCopied),
        does!(|editor, viewing| editor.paste(&editor.clip().clone(), viewing));
    "duplicate" "Duplicate" [] [] has_selection, does!(|editor, viewing| {
        editor.paste(&editor.selected_lines()?, viewing)?;
        Ok("Copy is on top, drag it away")
    });
}

/// Copies what is selected, here and for other programs.
fn copy(editor: &mut Editor, viewing: &mut Viewing) -> Result<Option<Request>, Problem> {
    Ok(editor.copy(viewing)?.map(Request::Copy))
}
