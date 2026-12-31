use super::Action::{Do, Page};
use super::{Command, Group, Request, has_part};
use crate::pictures::facing;

table! {
    View;
    "next-picture" "Background picture" ["Background Image", "Next"] [] has_part,
        does!(|editor, _| editor.turn_to_picture(true));
    "previous-picture" "Previous background picture" ["Background Image", "Previous"] [] has_part,
        does!(|editor, _| editor.turn_to_picture(false));
    "choose-picture" "Choose the file of the background picture" ["Background Image", "Browse"] [] has_part,
        Page(&Request::ChoosePicture);
    "face-picture" "Look straight at the background picture" ["Background Image", "Focus"] [] has_part,
        does!(|editor, viewing| {
            let camera = facing(editor.some_picture()?.1, viewing.eye().camera);
            viewing.look(viewing.active, camera);
            Ok(())
        });
    "measure-picture" "Set the size of the background picture" ["Background Image", "Calibrate"] [] has_part,
        does!(|editor, viewing| {
            viewing.begin_measuring(editor.some_picture()?.0);
            Ok(())
        });
}
