//! Tools that do their work at once and with one key, as people who come from the original program are used to.

use tools::Tool;

use super::Action::Do;
use super::{Command, Group, has_selection};
use crate::{Editor, Problem, Viewing};

/// Lets a tool do its work with the settings that it had last, but for these.
macro_rules! now {
    ($tool:literal $(, $setting:literal = $value:literal)*) => {
        does!(|editor, viewing| now(editor, viewing, $tool, &[$(($setting, $value)),*]))
    };
}

table! {
    Tool;
    "flip-now" "Flip direction at once" ["Swap BFC winding", "Swap winding"] ["J"] has_selection, now!("flip");
    "turn-diagonal-now" "Turn diagonal at once" ["Flip/Rotate vertices"] ["F"] has_selection, now!("turn-diagonal");
    "join-triangles-now" "Join triangles into quads at once" ["Merge triangles into quad", "Triangle to quad"] ["Shift+Q"] has_selection,
        now!("join-rectangles", "scope" = "selection", "triangles" = "true", "rectangles" = "false", "angle" = "90");
    "split-quads-now" "Split quads into triangles at once" ["Split quads", "Quad to triangle"] ["Shift+T"] has_selection,
        now!("split-triangles", "scope" = "selection", "quads" = "true", "primitives" = "false");
    "split-lines-now" "Split lines at once" ["Split edges", "Split"] ["Alt+V"] has_selection, now!("split-lines");
    "make-conditional-now" "Lines to conditional lines at once" ["Line to condline"] ["Shift+C"] has_selection,
        now!("convert-lines", "to" = "conditional");
    "make-plain-now" "Conditional lines to lines at once" ["Condline to line"] ["Shift+L"] has_selection,
        now!("convert-lines", "to" = "plain");
    "add-edges-now" "Add edges at once" ["Edger2"] ["Shift+E"] super::has_part, now!("add-edges");
    "join-at-last-now" "Join points where the last one is" ["Merge to last selected", "Merge to last"] ["Ctrl+E"] has_selection,
        now!("join-points", "to" = "place");
    // Browsers keep the keys that these had, Ctrl+W and Ctrl+N, for themselves.
    "join-in-middle-now" "Join points in their middle" ["Merge to average"] ["Alt+M"] has_selection,
        now!("join-points", "to" = "middle");
    "join-to-nearest-now" "Join points with the nearest ones" ["Merge to nearest vertex"] ["Alt+Shift+M"] has_selection,
        now!("join-points", "to" = "point");
}

/// Says what was done.
pub(super) fn now(
    editor: &mut Editor,
    viewing: &Viewing,
    tool: &str,
    settings: &[(&str, &str)],
) -> Result<String, Problem> {
    let tool = Tool::named(tool).ok_or_else(|| Problem::UnknownCommand(tool.to_owned()))?;
    let mut setup = editor.begin(viewing, tool);
    setup.extend(settings.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())));
    Ok(editor.apply_now(tool, setup)?.sentence())
}
