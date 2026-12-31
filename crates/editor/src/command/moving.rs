use tools::Axes;

use super::Action::Do;
use super::handles::{X, XY, XZ, Y, YZ, Z};
use super::{Command, Group, needs};
use crate::{Editor, Handle, Problem};

table! {
    Moving;
    "only-x" "Only along x" [] ["X"] is_moving, does!(|editor, _| limit(editor, X));
    "only-y" "Only along y" [] ["Y"] is_moving, does!(|editor, _| limit(editor, Y));
    "only-z" "Only along z" [] ["Z"] is_moving, does!(|editor, _| limit(editor, Z));
    "not-x" "Along y and z" [] ["Ctrl+Shift+X"] is_moving, does!(|editor, _| limit(editor, YZ));
    "not-y" "Along x and z" [] ["Ctrl+Shift+Y"] is_moving, does!(|editor, _| limit(editor, XZ));
    "not-z" "Along x and y" [] ["Ctrl+Shift+Z"] is_moving, does!(|editor, _| limit(editor, XY));
}

fn is_moving(editor: &Editor) -> Result<(), Problem> {
    needs(editor, |_| editor.is_dragging(), Problem::Nothing("selection that moves"))
}

/// Lets what follows the pointer move only on some axes. Nothing can turn around two at once.
fn limit(editor: &mut Editor, axes: Axes) -> Result<(), Problem> {
    let handle = editor.instant();
    let handle = handle.filter(|handle| axes.each().count() == 1 || !matches!(handle, Handle::Turn(_)));
    handle.into_iter().for_each(|handle| editor.follow_pointer(handle.on(axes)));
    Ok(())
}
