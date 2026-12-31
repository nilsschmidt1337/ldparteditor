use mesh::Vector;
use viewport::{Direction, FaceMode, USUAL_SCALE, ViewCount, Viewpoint};

use super::Action::{Choose, Do, Look, Page};
use super::{Command, Group, Request, always};
use crate::viewing::MOST_EYES;
use crate::{LineStyle, Problem, TextSide, Viewing};

/// How far a key moves the picture, in pixels.
const PAN: f64 = 100.0;

/// Shows something in the view that was used last or not, or shows it in one of several ways.
macro_rules! display {
    ($what:ident $($style:expr)?) => {
        choose!(|viewing| viewing.eyes[viewing.active].display.$what $(=> $style)?)
    };
}

table! {
    View;
    "view-front" "Look from the front" ["Front", "Viewing Angles"] ["Ctrl+Num2"] always,
        Look(|viewing| viewing.look_from(Viewpoint::Front));
    "view-back" "Look from the back" ["Back", "Viewing Angles"] ["Ctrl+Num8"] always,
        Look(|viewing| viewing.look_from(Viewpoint::Back));
    "view-left" "Look from the left" ["Left", "Viewing Angles"] ["Ctrl+Num4"] always,
        Look(|viewing| viewing.look_from(Viewpoint::Left));
    "view-right" "Look from the right" ["Right", "Viewing Angles"] ["Ctrl+Num6"] always,
        Look(|viewing| viewing.look_from(Viewpoint::Right));
    "view-top" "Look from above" ["Top", "Viewing Angles"] ["Ctrl+Num5"] always,
        Look(|viewing| viewing.look_from(Viewpoint::Top));
    "view-bottom" "Look from below" ["Bottom", "Viewing Angles"] ["Ctrl+Num0"] always,
        Look(|viewing| viewing.look_from(Viewpoint::Bottom));
    "view-corner" "Look from the next corner, three quarters" ["2/3", "Camera 2/3-Perspective", "Viewing Angles"] ["Ctrl+Num3"]
        always, Look(|viewing| viewing.look_from(Viewpoint::next_corner(Viewpoint::of(&viewing.eye().camera))));
    "zoom-in" "Larger" ["Zoom-In"] ["+", "="] always, Look(|viewing| viewing.zoom(viewing.active, 1.0));
    "zoom-out" "Smaller" ["Zoom-Out"] ["-"] always, Look(|viewing| viewing.zoom(viewing.active, -1.0));
    "fit-view" "Show the whole part" ["Zoom to Fit"] ["Home"] always,
        Look(|viewing| viewing.eye_mut().needs_fit = true);
    "reset-view" "Back to the origin at the usual size" ["Reset View"] ["Ctrl+R"] always, Look(|viewing| {
        let mut camera = viewing.eye().camera;
        (camera.centre, camera.scale) = (Vector::ZERO, USUAL_SCALE);
        viewing.look(viewing.active, camera);
    });
    "pan-left" "Move the picture left" ["Translate"] ["Alt+ArrowLeft"] always, Look(|viewing| pan(viewing, -1.0, 0.0));
    "pan-right" "Move the picture right" ["Translate"] ["Alt+ArrowRight"] always,
        Look(|viewing| pan(viewing, 1.0, 0.0));
    "pan-up" "Move the picture up" ["Translate"] ["Alt+ArrowUp"] always, Look(|viewing| pan(viewing, 0.0, -1.0));
    "pan-down" "Move the picture down" ["Translate"] ["Alt+ArrowDown"] always, Look(|viewing| pan(viewing, 0.0, 1.0));
    "one-view" "One view" [] [] always, Look(|viewing| viewing.arrange(ViewCount::One));
    "two-views" "Two views" [] [] always, Look(|viewing| viewing.arrange(ViewCount::Two));
    "four-views" "Four views" [] [] always, Look(|viewing| viewing.arrange(ViewCount::Four));
    "four-views-text-beside" "Four views, text beside" [] [] always, Look(|viewing| {
        viewing.arrange(ViewCount::Four);
        viewing.places.put_text(TextSide::Right);
    });
    "split-below" "New view below" ["Split horizontally", "View Actions"] [] always,
        does!(|_, viewing| split(viewing, Direction::Down));
    "split-beside" "New view beside" ["Split vertically", "View Actions"] [] always,
        does!(|_, viewing| split(viewing, Direction::Across));
    "turn-split" "Turn this view and its neighbour" ["Rotate clockwise", "View Actions"] [] always,
        Look(|viewing| viewing.layout.turn(viewing.active));
    "close-view" "Close the view" ["Close View"] ["Q"] always, Look(Viewing::close);
    "open-views" "Show the part" ["Open a new 3D view"] [] always, Look(|viewing| viewing.places.views = true);
    "next-unit" "Change the unit" [] [] always, Look(|viewing| viewing.unit = viewing.unit.next());
    "text-below" "Text below" [] [] always, Look(|viewing| viewing.places.put_text(TextSide::Below));
    "text-left" "Text on the left" ["Text and 3D editor arrangement"] [] always,
        Look(|viewing| viewing.places.put_text(TextSide::Left));
    "text-right" "Text on the right" ["Text and 3D editor arrangement"] [] always,
        Look(|viewing| viewing.places.put_text(TextSide::Right));
    "more-views" "More room for the views" ["Expand Area"] [] always, Look(|viewing| viewing.places.share_text(0.05));
    "more-text" "More room for the text" ["Expand Area"] [] always, Look(|viewing| viewing.places.share_text(0.95));
    "same-room" "Same room for views and text" ["Reset Area"] [] always,
        Look(|viewing| viewing.places.share_text(0.5));
    "save-layout" "Save this layout" [] [] always, Page(&Request::SaveLayout);
    "colours" "Colours of the views and the text" ["Customise colours"] [] always, Page(&Request::ChooseTones);
    "convert-units" "Unit converter" ["Unit Converter"] [] always, Page(&Request::ConvertUnits);
    "faces-own" "Faces: own colours" ["No Backface Culling"] ["Alt+Num1"] always, display!(faces FaceMode::Own);
    "faces-random" "Faces: random colours" ["Random Colours"] ["Alt+Num2"] always, display!(faces FaceMode::RandomShapes);
    "faces-sides" "Faces: front and back" ["Green Frontfaces / Red Backfaces"] ["Alt+Num3"] always,
        display!(faces FaceMode::Sides);
    "faces-marked-back" "Faces: back in red" ["Red Backfaces"] ["Alt+Num4"] always, display!(faces FaceMode::MarkedBack);
    "faces-fronts" "Faces: fronts only" ["Real Backface Culling"] ["Alt+Num5"] always, display!(faces FaceMode::FrontOnly);
    "faces-flatness" "Faces: flatness" ["Coplanarity Heatmap"] ["Alt+Num8"] always, display!(faces FaceMode::Flatness);
    "faces-bulges" "Faces: bends" ["Convexity Heatmap"] [] always, display!(faces FaceMode::Bulges);
    "faces-wireframe" "Faces: wireframe" ["Wireframe"] ["Alt+Num9"] always, display!(faces FaceMode::Hidden);
    "faces-random-subparts" "Faces: random colours for subparts" ["Random Colours"] [] always,
        display!(faces FaceMode::RandomInstances);
    "faces-real" "Faces: as in reality" ["BFC + TEXMAP / Materials (LDraw Standard)", "LDraw Standard", "Real Preview"] ["Alt+Num6"] always,
        display!(faces FaceMode::Real);
    "lines-as-seen" "Lines: as seen" ["Show Lines [Type 2]"] [] always, display!(lines LineStyle::AsSeen);
    "lines-all" "Lines: all" ["Show All"] [] always, display!(lines LineStyle::All);
    "lines-edges" "Lines: no conditional lines" ["Show Lines [Type 2]"] [] always, display!(lines LineStyle::Edges);
    "lines-conditional" "Lines: how conditional lines were seen" ["Special Cond. Line Mode", "Special Condline"] ["Alt+Num7"] always,
        display!(lines LineStyle::Conditional);
    "lines-black" "Lines: black" ["Use Always Black Lines"] [] always, display!(lines LineStyle::Black);
    "lines-none" "Lines: none" ["Hide All"] [] always, display!(lines LineStyle::Hidden);
    "left-side" "Left side" [] [] always, choose!(|viewing| viewing.places.left);
    "right-side" "Right side" [] [] always, choose!(|viewing| viewing.places.right);
    "text-panel" "Text" [] [] always, choose!(|viewing| viewing.places.text);
    "lock-direction" "Lock the direction" ["Lock Rotation"] [] always,
        choose!(|viewing| viewing.eyes[viewing.active].is_locked);
    "keep-part" "Keep this part in the view" ["Lock File on View"] [] always,
        choose!(|viewing| viewing.eyes[viewing.active].stays);
    "share-position" "Move all views together" ["Synchronise...", "Viewport Translation"] [] always,
        choose!(|viewing| viewing.shared.position);
    "share-zoom" "Zoom all views together" ["Synchronise...", "Zoom"] [] always, choose!(|viewing| viewing.shared.zoom);
    "swap-mouse-buttons" "Turn with the right mouse button" ["Mouse button layout"] [] always,
        choose!(|viewing| viewing.mouse.swaps_buttons);
    "new-controls" "New controls" ["Turntable", "Level turning", "Zoom to the pointer"] [] always,
        choose!(|viewing| viewing.mouse.is_new);
    "invert-wheel" "Other direction for the wheel" ["Invert Wheel Zoom Direction"] [] always,
        choose!(|viewing| viewing.mouse.inverts_wheel);
    "scroll-at-borders" "Move the picture at the borders"
        ["Translate the 3D view by moving the cursor to the view border"] [] always,
        choose!(|viewing| viewing.mouse.scrolls_at_borders);
    "show-finer" "Finer round shapes" ["Primitive Substitution", "Toggle Primitive Substitution"] [] always,
        choose!(|viewing| viewing.is_finer);
    "show-points" "Points" ["Vertices"] [] always, display!(points);
    "show-covered-points" "Hidden points" ["Hidden Vertices"] [] always, display!(covered_points);
    "show-control-points" "Control points" ["Conditional Control Point Vertices"] [] always, display!(control_points);
    "show-light" "Light" ["Lights"] [] always, display!(lit);
    "show-smooth" "Smooth shading" ["Smooth Shading"] [] always, display!(smooth);
    "show-borders" "Mesh lines" ["Mesh Lines"] [] always, display!(borders);
    "show-inner-borders" "Mesh lines of subparts" ["Subfile Mesh Lines"] [] always, display!(inner_borders);
    "show-logos" "Stud logo" ["Stud Logo"] [] always, display!(logos);
    "show-empty-subparts" "Subparts that can't be found" ["Empty Subfiles"] [] always, display!(empty_subparts);
    "show-pictures" "Pictures" ["Background Image"] [] always, display!(pictures);
    "show-floor" "Baseplate" [] [] always, display!(floor);
    "show-grid" "Grid" ["Toggle Grid"] ["Ctrl+G"] always, display!(grid);
    "show-space-grid" "Grid in space" ["Toggle Grid (3D)"] ["Ctrl+Shift+G"] always, display!(space_grid);
    "show-origin" "Origin" ["Origin"] [] always, display!(origin);
    "show-axes" "Axes" ["XYZ-Axis"] [] always, display!(axes);
    "show-axes-in-middle" "Axes in the middle" ["Center Axis"] [] always, display!(axes_in_middle);
    "show-axis-letters" "Letters at the axes" ["Axis Label"] [] always, display!(axis_letters);
    "show-rulers" "Rulers" ["Toggle Ruler"] ["Ctrl+L"] always, display!(rulers);
    "show-stereo" "For glasses in red and cyan" ["Anaglyph 3D"] [] always, display!(stereo);
}

/// Adds a view, or says why there is none.
fn split(viewing: &mut Viewing, direction: Direction) -> Result<Option<String>, Problem> {
    Ok((!viewing.split(direction)).then(|| format!("There can't be more than {MOST_EYES} views")))
}

fn pan(viewing: &mut Viewing, right: f64, down: f64) {
    let camera = viewing.eye().camera.panned(right * PAN, down * PAN);
    viewing.look(viewing.active, camera);
}
