use ldraw::ShapeKind;
use tools::{Kind, Selection, Settings, settings};

use super::Action::{Ask, Choose};
use super::{Command, Form, Group, always, has_part};
use crate::{Adding, Addition, Editor, Problem, Viewing};

/// Starts to add shapes of a kind by pressing points.
macro_rules! adds {
    ($kind:ident) => {
        Choose {
            is_on: |viewing| {
                viewing.adding.as_ref().is_some_and(|adding| adding.what == Addition::Shape(ShapeKind::$kind))
            },
            choose: |editor, viewing| start(editor, viewing, Addition::Shape(ShapeKind::$kind)),
        }
    };
}

table! {
    Add;
    "add-point" "Add points" ["Add a new vertex…"] ["5"] has_part, adds!(Vertex);
    "add-triangle" "Add triangles" ["Create a new triangle…"] ["6"] has_part, adds!(Triangle);
    "add-quad" "Add quads" ["Create a new quad…"] ["7"] has_part, adds!(Quad);
    "add-line" "Add lines" ["Create a new line…"] ["8"] has_part, adds!(Line);
    "add-conditional" "Add conditional lines" ["Create a new conditional line…"] ["9"] has_part, adds!(Conditional);
    "add-distance" "Measure distances" ["Create a new distance meter…"] ["D"] has_part, adds!(Distance);
    "add-angle" "Measure angles" ["Create a new angle protractor…"] ["P"] has_part, adds!(Protractor);
    "add-subpart" "Add a subpart" ["Create a Subpart"] [] has_part,
        Ask(form!(Subpart, |editor, viewing, Subpart { file }| {
            let file = file.trim().to_owned();
            editor.check_use(&file)?;
            start(editor, viewing, Addition::Subpart(file))
        }));
    "turn-new-surfaces" "New surfaces show their back" ["Toggle BFC Winding (for new surfaces)"] [] always,
        choose!(|viewing| viewing.rules.turns_away);
    "allow-invalid" "New surfaces may be bent or flat as a line"
        ["Allow the creation of invalid triangles and quads (3D Editor)"] [] always,
        choose!(|viewing| viewing.rules.allows_invalid);
    "cancel-with-right-button" "The right button drops the points of a new shape"
        ["The opposite mouse click cancels the action to add a line/triangle/quad"] [] always,
        choose!(|viewing| viewing.mouse.cancels_adding);
}

settings! {
    /// Which file to add.
    pub struct Subpart {
        /// Its name in a line of type 1.
        file: String = String::new(), "File", Kind::Text, "";
    }
}

/// Starts to add something. The same command again drops the points that were pressed, or ends it if there are none.
fn start(editor: &mut Editor, viewing: &mut Viewing, what: Addition) -> Result<(), Problem> {
    editor.writable()?;
    editor.release();
    editor.select(Selection::default())?;
    let ends = viewing.adding.as_ref().is_some_and(|adding| adding.what == what && !adding.has_begun());
    viewing.adding = (!ends).then(|| Adding::new(what));
    Ok(())
}
