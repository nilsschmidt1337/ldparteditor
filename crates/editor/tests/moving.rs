//! Moving what is selected with commands, and the pivot around which that happens.
#![allow(clippy::unwrap_used, reason = "a test may stop")]

mod common;

use common::{Bench, at, number};
use decimal::{Decimal, Tidy};
use editor::{Act, Adding, Addition, Handle, Problem, Settings, Step};
use ldraw::{Document, FileKey, Layer, Point, ShapeKind};
use mesh::{Matrix, Placement, Vector};
use tools::{Axes, Selection, SnapSize, SnapValue};
use viewport::Viewpoint;

const LINE: &str = "2 24 1 0 0 3 0 0";
const SQUARE: &str = "4 16 0 0 0 10 0 0 10 10 0 0 10 0";

fn columns(x: Point, y: Point, z: Point) -> Matrix<Decimal> {
    Matrix::from_columns([x, y, z])
}

/// A bench on which one line of `text` is selected.
fn holding(text: &str) -> Bench {
    let mut bench = Bench::new(text);
    bench.select(&[0]);
    bench
}

/// proves: GEB-062 INT-039 INT-040 INT-041 GEB-063
#[test]
fn a_mode_ends_what_was_going_on() {
    let mut bench = holding(LINE);
    assert_eq!(bench.viewing.act, Act::Select);
    for (key, id, act) in [
        ("2", "act-move", Act::Move),
        ("3", "act-rotate", Act::Rotate),
        ("4", "act-scale", Act::Scale),
        ("C", "act-all", Act::All),
        ("1", "act-select", Act::Select),
    ] {
        bench.viewing.adding = Some(Adding::new(Addition::Shape(ShapeKind::Line)));
        assert_eq!(bench.press(key), id);
        assert_eq!((bench.viewing.act, bench.viewing.adding.is_some()), (act, false));
        assert_eq!(bench.is_on(id), Some(true));
    }
    bench.run("move-now");
    bench.editor.drag(&Placement::at(at(0, 0, 5))).unwrap();
    bench.run("act-rotate");
    assert!(!bench.editor.is_dragging());
    assert_eq!(bench.text(), "2 24 1 0 5 3 0 5", "what was moved stays there");
}

/// proves: GEB-067 GEB-068
#[test]
fn arrow_keys_go_one_step_on_the_chosen_axes() {
    let mut bench = holding(LINE);
    bench.press("2");
    bench.press("ArrowUp");
    assert_eq!(bench.text(), LINE, "no axis is chosen");
    bench.viewing.handling.touched = Some(Handle::Move(Axes::only(2)));
    bench.press("ArrowRight");
    assert_eq!(bench.text(), "2 24 1 0 .01 3 0 .01", "the handle that was touched last counts");
    bench.press("F6");
    bench.press("ArrowDown");
    assert_eq!(bench.text(), "2 24 .99 0 .01 2.99 0 .01");
    bench.run("undo");
    bench.run("undo");
    assert_eq!(bench.text(), LINE, "one step for undo each");
    let axes = [("F6", 'x'), ("F7", 'y'), ("F8", 'z'), ("F9", '2'), ("F10", '2'), ("F11", '2'), ("F12", '3')];
    for (key, _) in axes {
        let id = bench.press(key);
        assert_eq!(bench.is_on(&id), Some(true));
    }
    bench.press("1");
    bench.press("ArrowUp");
    assert_eq!(bench.text(), LINE, "nothing moves while selecting");
}

/// proves: GEB-067 GEB-069 GEB-074
#[test]
fn arrow_keys_turn_and_scale_about_the_pivot() {
    let mut bench = holding(LINE);
    bench.run("snap-coarse");
    bench.press("3");
    bench.press("F8");
    bench.press("ArrowUp");
    assert_eq!(bench.text(), "2 24 2 -1 0 2 1 0", "exact quarter turns about the middle");
    bench.run("undo");
    bench.viewing.look_from(Viewpoint::Right);
    bench.press("F12");
    bench.press("ArrowUp");
    assert_eq!(bench.text(), LINE, "around the direction to the viewer, along which the line goes");
    bench.press("4");
    bench.press("F6");
    bench.press("ArrowUp");
    assert_eq!(bench.text(), "2 24 0 0 0 4 0 0");
    bench.press("ArrowDown");
    assert_eq!(bench.text(), LINE);
    bench.viewing.snap.set(SnapValue::Length, number("2"));
    bench.press("ArrowUp");
    assert_eq!((bench.text().as_str(), bench.viewing.snap.length), ("2 24 .5 0 0 3.5 0 0", Some(number("3"))));
    bench.press("ArrowDown");
    bench.press("ArrowDown");
    bench.press("ArrowDown");
    assert_eq!(bench.viewing.snap.length, Some(Decimal::ONE), "it never becomes nothing");
    assert!(bench.text().starts_with("2 24 1.5"), "{}", bench.text());
    assert_eq!(bench.viewing.snap.steps().scale, Decimal::TWO, "the own step stays");
}

/// proves: GEB-061
#[test]
fn copies_move_in_one_step() {
    let mut bench = holding(LINE);
    bench.viewing.handling.takes_neighbours = true;
    bench.run("snap-coarse");
    bench.press("2");
    bench.press("F7");
    bench.press("Ctrl+ArrowUp");
    assert_eq!(bench.text(), format!("{LINE}\n2 24 1 1 0 3 1 0"));
    assert_eq!((bench.selected(), bench.viewing.handling.takes_neighbours), (vec![1], false));
    bench.run("undo");
    assert_eq!(bench.text(), LINE);
    let mut bench = holding("0 a note");
    bench.press("2");
    bench.press("F7");
    assert_eq!(bench.editor.run(&mut bench.viewing, "copy-forward"), Err(Problem::NothingMoves));
    assert_eq!(bench.text(), "0 a note", "nothing is done by half");
}

/// proves: INT-050
#[test]
fn a_change_ends_a_movement_and_going_back_leaves_no_trace() {
    let moved = "2 24 1 0 5 3 0 5";
    let mut bench = holding(LINE);
    bench.run("move-now");
    let by = Placement::at(at(0, 0, 5));
    bench.editor.drag(&by).unwrap();
    bench.editor.write(&[(1..1, vec!["0 typed"])], Step::New).unwrap();
    assert_eq!(bench.editor.drag(&Placement::at(at(0, 0, 9))), Err(Problem::NothingMoves));
    assert_eq!(bench.text(), format!("{moved}\n0 typed"));
    bench.run("undo");
    assert_eq!(bench.text(), moved);
    bench.run("undo");
    assert_eq!(bench.text(), LINE, "both are steps of their own");
    bench.run("redo");
    bench.editor.grab(&bench.viewing).unwrap();
    bench.editor.drag(&by).unwrap();
    assert!(bench.editor.put_back());
    bench.run("redo");
    assert_eq!(bench.text(), format!("{moved}\n0 typed"), "what was undone can still be done again");
    bench.editor.grab(&bench.viewing).unwrap();
    bench.run("delete");
    assert!(bench.editor.drag(&by).is_err() && bench.text() == "0 typed");
}

/// proves: GEB-075
#[test]
fn global_axes_count_for_steps_and_leave_the_pivot_as_it_is() {
    let mut bench = holding(LINE);
    let pivot = Placement { matrix: columns(at(0, 1, 0), at(-1, 0, 0), at(0, 0, 1)), offset: at(1, 0, 0) };
    bench.editor.set_pivot(Some(pivot)).unwrap();
    bench.run("snap-coarse");
    bench.press("2");
    bench.press("F6");
    bench.press("ArrowUp");
    assert_eq!(bench.text(), "2 24 1 1 0 3 1 0", "along the pivot");
    bench.run("undo");
    bench.editor.set_pivot(Some(pivot)).unwrap();
    bench.run("global-axes");
    bench.press("ArrowUp");
    assert_eq!(bench.text(), "2 24 2 0 0 4 0 0", "along the part");
    assert_eq!(bench.editor.pivot(), Placement { offset: at(2, 0, 0), ..pivot });
    bench.press("4");
    bench.press("ArrowUp");
    assert_eq!(bench.text(), "2 24 2 0 0 6 0 0", "about the pivot");
}

/// proves: INT-047 INT-048 INT-049 INT-050 INT-051
#[test]
fn what_is_selected_follows_the_pointer_at_once() {
    let mut bench = holding(LINE);
    bench.run("global-axes");
    let turned = columns(at(0, 1, 0), at(-1, 0, 0), at(0, 0, 1));
    bench.editor.set_pivot(Some(Placement { matrix: turned, offset: Point::ZERO })).unwrap();
    for (key, act, handle) in [
        ("G", Act::Move, Handle::Move(Axes::ALL)),
        ("R", Act::Rotate, Handle::Turn(Axes::ALL)),
        ("S", Act::Scale, Handle::Scale(Axes::ALL)),
    ] {
        bench.viewing.adding = Some(Adding::new(Addition::Shape(ShapeKind::Line)));
        bench.press(key);
        assert_eq!((bench.viewing.act, bench.editor.instant()), (act, Some(handle)));
        assert!(bench.editor.is_dragging() && bench.viewing.adding.is_none());
    }
    assert!(!bench.viewing.handling.is_global);
    assert_eq!(bench.editor.pivot(), Placement::IDENTITY, "the axes of the part, for good");
    // Keys that do something else otherwise.
    for (key, axes) in [("X", [true, false, false]), ("Y", [false, true, false]), ("Z", [false, false, true])] {
        bench.press(key);
        assert_eq!(bench.editor.instant(), Some(Handle::Scale(Axes(axes))));
        bench.press(&format!("Ctrl+Shift+{key}"));
        assert_eq!(bench.editor.instant(), Some(Handle::Scale(Axes(axes.map(|is_on| !is_on)))));
    }
    bench.press("R");
    bench.press("Y");
    bench.press("Ctrl+Shift+Y");
    assert_eq!(bench.editor.instant(), Some(Handle::Turn(Axes::only(1))), "nothing turns around two axes");
    bench.editor.drag(&Placement::at(at(0, 9, 0))).unwrap();
    bench.press("Escape");
    assert_eq!((bench.text().as_str(), bench.editor.instant()), (LINE, None));
    assert_eq!(bench.selected(), [0], "it stays selected");
    assert_eq!(bench.press("Ctrl+Shift+Z"), "redo", "nothing is held any more");
    assert_eq!(Bench::new(LINE).editor.run(&mut bench.viewing, "move-now"), Err(Problem::NothingSelected));
}

/// proves: GEA-059a GEA-059 GEB-068 GEB-074
#[test]
fn escape_ends_one_thing_after_the_other() {
    let mut bench = holding(LINE);
    let begin = |bench: &mut Bench| {
        bench.viewing.kinds.quads = false;
        bench.press("F9");
        bench.viewing.snap.set(SnapValue::Length, number("5"));
        bench.viewing.snap.set(SnapValue::Scale, number("1.25"));
    };
    let is_free = |bench: &Bench| {
        let viewing = &bench.viewing;
        viewing.kinds.quads && viewing.handling.working_axes() == Axes::NONE && viewing.snap.length.is_none()
    };
    begin(&mut bench);
    bench.press("Escape");
    assert!(is_free(&bench) && bench.selected().is_empty());
    assert_eq!(bench.viewing.snap.steps().scale, number("1.25"), "the own step stays");
    begin(&mut bench);
    bench.press("8");
    bench.viewing.adding.as_mut().unwrap().points.push(Point::ZERO);
    bench.press("Escape");
    assert_eq!(bench.viewing.adding, Some(Adding::new(Addition::Shape(ShapeKind::Line))), "first only the points");
    bench.press("Escape");
    assert!(is_free(&bench) && bench.viewing.adding.is_none());
}

/// proves: INT-054 INT-055 INT-056 INT-058 INT-059 INT-060 INT-061 INT-062 INT-063
#[test]
fn the_pivot_is_reset_turned_and_reversed() {
    let mut bench = holding(LINE);
    let [x, y, z] = Vector::AXES;
    let pivot = Placement { matrix: columns(y, z, x), offset: at(4, 5, 6) };
    let mut after = |id: &str| {
        bench.editor.set_pivot(Some(pivot)).unwrap();
        bench.run(id);
        bench.editor.pivot()
    };
    assert_eq!(after("handles-to-origin"), Placement { offset: Point::ZERO, ..pivot });
    assert_eq!(after("handles-to-axes"), Placement::at(pivot.offset));
    for (id, matrix) in [
        ("reverse-x", columns(-y, z, x)),
        ("reverse-y", columns(y, -z, x)),
        ("reverse-z", columns(y, z, -x)),
        ("swap-xy", columns(z, y, x)),
        ("swap-xz", columns(x, z, y)),
        ("swap-yz", columns(y, x, z)),
    ] {
        assert_eq!(after(id), Placement { matrix, ..pivot }, "{id}");
    }
    bench.press("Shift+R");
    assert_eq!(bench.editor.pivot(), Placement::at(at(2, 0, 0)), "it follows the selection again");
    bench.press("Escape");
    assert_eq!(bench.editor.pivot(), Placement::IDENTITY);
}

/// proves: GEA-191 GEA-192 GEA-192a GEA-193 GEA-194 INT-072 INT-074 INT-075
#[test]
fn the_pivot_finds_what_is_near() {
    let mut bench = Bench::new(SQUARE);
    let start = Placement { matrix: columns(at(0, 1, 0), at(-1, 0, 0), at(0, 0, 1)), offset: at(9, 7, 2) };
    let mut after = |id: &str| {
        bench.editor.set_pivot(Some(start)).unwrap();
        bench.run(id);
        bench.editor.pivot()
    };
    assert_eq!(after("handles-to-point"), Placement { offset: at(10, 10, 0), ..start });
    assert_eq!(after("handles-to-face"), Placement { offset: at(9, 7, 0), ..start });
    let edge = after("handles-to-edge");
    assert_eq!((edge.offset, edge.matrix.columns()[2]), (at(10, 7, 0), at(0, 1, 0)));
    for id in ["handles-like-point", "handles-like-edge", "handles-like-face"] {
        let pivot = after(id);
        // From the front of the square, which is on the side of z, to its back.
        assert_eq!((pivot.offset, pivot.matrix.columns()[2]), (start.offset, at(0, 0, -1)), "{id}");
        assert_eq!(pivot.matrix.determinant(), Decimal::ONE);
    }
    let toward = after("handles-toward-point").matrix.columns()[2].real();
    assert!((toward - Vector([1.0, 1.0, 0.0]).unit().unwrap()).length() < 1e-9);
    bench.select(&[0]);
    bench.press("A");
    assert_eq!(bench.editor.pivot().offset, at(5, 5, 0), "the middle");
    // Without anything around, nothing changes, and there is no crash.
    let mut empty = Bench::new("0 nothing");
    for id in ["handles-to-point", "handles-to-edge", "handles-to-face", "handles-like-point", "handles-like-edge"] {
        assert_eq!(empty.editor.run(&mut empty.viewing, id), Err(Problem::NothingNear));
        assert_eq!(empty.editor.pivot(), Placement::IDENTITY);
    }
}

/// proves: GEB-053 GEB-076 INT-068 GEA-190a
#[test]
fn subparts_and_the_pivot_go_to_each_other() {
    let text = "1 16 5 0 0 0 0 2 0 1 0 -1 0 0 stud.dat\n1 16 5 0 3 1 0 0 0 1 0 0 0 1 stud.dat";
    let mut bench = Bench::new(text);
    bench.select(&[0, 1]);
    bench.run("handles-to-subpart");
    let pivot = Placement { matrix: Matrix([at(0, 0, 1), at(0, 1, 0), at(-1, 0, 0)]), offset: at(5, 0, 0) };
    assert_eq!(bench.editor.pivot(), pivot, "the axes of the first one, without its scale");
    bench.editor.set_pivot(Some(Placement::IDENTITY)).unwrap();
    bench.run("subpart-to-handles");
    let kept = "1 16 0 0 0 1 0 0 0 1 0 0 0 2 stud.dat\n1 16 -3 0 0 0 0 -1 0 1 0 1 0 0 stud.dat";
    assert_eq!(bench.text(), kept, "the other one keeps its place beside it");
    assert_eq!((bench.selected(), bench.editor.pivot()), (vec![0, 1], Placement::IDENTITY));
    let told = "The subpart in line 1 is on the handles now. The others moved along with it";
    assert_eq!(bench.run("subpart-to-handles").message.as_deref(), Some(told));
    bench.run("undo");
    assert_eq!(bench.text(), text, "one step");
    bench.select(&[0, 1]);
    bench.editor.set_pivot(Some(Placement::IDENTITY)).unwrap();
    bench.run("unscaled-subpart-to-handles");
    let unscaled = "1 16 0 0 0 1 0 0 0 1 0 0 0 1 stud.dat\n1 16 -3 0 0 0 0 -1 0 1 0 .5 0 0 stud.dat";
    assert_eq!(bench.text(), unscaled, "the other one changes in the same way");
}

/// proves: RND-056 GEA-190
#[test]
fn views_go_to_the_pivot_and_to_what_is_behind_it() {
    let mut bench = Bench::new(&format!("{SQUARE}\n4 16 0 0 5 10 0 5 10 10 5 0 10 5"));
    bench.run("split-beside");
    bench.viewing.eyes[1].is_locked = true;
    let locked = bench.viewing.eyes[1].camera;
    let pivot = Placement { matrix: columns(at(0, 1, 0), at(-1, 0, 0), at(0, 0, 1)), offset: at(2, 3, 9) };
    bench.editor.set_pivot(Some(pivot)).unwrap();
    bench.run("look-along-handles");
    let camera = bench.viewing.eyes[0].camera;
    assert_eq!((camera.orientation[0], camera.orientation[2]), (at(0, -1, 0).real(), at(0, 0, -1).real()));
    assert_eq!((camera.centre, bench.viewing.eyes[1].camera), (at(2, 3, 9).real(), locked));
    bench.press("2");
    bench.run("turn-around-surface");
    assert!(bench.viewing.eyes.iter().all(|eye| eye.camera.centre == at(2, 3, 5).real()), "the first one that is seen");
    let there = bench.editor.pivot();
    assert_eq!((there.offset, there.matrix.columns()[2]), (at(2, 3, 5), at(0, 0, -1)));
    bench.editor.set_pivot(Some(Placement::at(at(50, 0, 0)))).unwrap();
    assert_eq!(bench.editor.run(&mut bench.viewing, "turn-around-surface"), Err(Problem::NothingNear));
}

/// proves: GEB-070 GEB-071 GEB-072 GEB-073 INT-081 INT-082 INT-083 INT-084
#[test]
fn every_size_has_its_own_steps() {
    let mut bench = Bench::new(LINE);
    let steps = |bench: &Bench| {
        let steps = bench.viewing.snap.steps();
        [steps.shift, steps.turn, steps.scale].map(|value| value.to_string())
    };
    assert_eq!((bench.viewing.snap.size, steps(&bench)), (SnapSize::Medium, [".01", "11.25", "1.1"].map(String::from)));
    for (id, usual) in [
        ("snap-fine", [".0001", "1", "1.001"]),
        ("snap-coarse", ["1", "90", "2"]),
        ("snap-plate", ["10", "90", "1"]),
        ("snap-medium", [".01", "11.25", "1.1"]),
    ] {
        bench.run(id);
        assert_eq!((steps(&bench), bench.is_on(id)), (usual.map(String::from), Some(true)));
    }
    let snap = &mut bench.viewing.snap;
    for (which, wrong, right) in [
        (SnapValue::Shift, "0", "0.0001"),
        (SnapValue::Shift, "101", "100"),
        (SnapValue::Turn, "400", "360"),
        (SnapValue::Scale, "0.001", "0.01"),
        (SnapValue::Scale, "101", "100"),
    ] {
        snap.set(which, number(wrong));
        let steps = snap.steps();
        let now = match which {
            SnapValue::Shift => steps.shift,
            SnapValue::Turn => steps.turn,
            _ => steps.scale,
        };
        assert_eq!(now, number(right));
    }
    snap.set(SnapValue::Shift, number("0.0005"));
    assert_eq!(snap.tidy(), Tidy::Fine, "at once");
    snap.size = SnapSize::Plate;
    snap.set(SnapValue::Shift, number("3"));
    snap.set(SnapValue::Turn, number("45"));
    assert_eq!(steps(&bench), ["10", "45", "1"].map(String::from), "plates have one size");
    let settings = Settings { viewing: bench.viewing.clone(), ..Settings::default() };
    let stored = serde_json::to_string(&settings).unwrap();
    let again: Settings = serde_json::from_str(&stored.replace("\"45\"", "\"4500\"")).unwrap();
    assert_eq!(again.viewing.snap.size, SnapSize::Medium);
    assert_eq!(again.viewing.snap.steps().shift, number("0.0005"), "own numbers are still there");
    assert_eq!(again.viewing.snap.steps[SnapSize::Plate as usize].turn, number("360"), "as far as they are allowed");
    bench.run("usual-steps");
    assert_eq!(steps(&bench), ["10", "90", "1"].map(String::from));
    bench.select(&[0]);
    for id in ["act-move", "step-xy", "step-forward"] {
        bench.run(id);
    }
    assert_eq!(bench.text(), "2 24 11 8 0 13 8 0", "a plate is 8 high");
    let area = viewport::Area { x: 0.0, y: 0.0, width: 600.0, height: 600.0 };
    let frame = viewport::Frame { camera: viewport::Camera { scale: 1.0, ..viewport::Camera::FRONT }, area };
    let handles = editor::Handles::new(Placement::IDENTITY, Act::Move, frame, &bench.viewing.handling);
    for (to, by) in [([0.0, 25.0], at(0, 24, 0)), ([25.0, 0.0], at(20, 0, 0)), ([25.0, 25.0], at(20, 24, 0))] {
        let motion = handles.motion(Handle::Pan, [0.0; 2], to, &bench.viewing.snap);
        assert_eq!(motion.placement(handles.pivot()).offset, by, "across the picture too");
    }
}

#[test]
fn a_full_turn_leaves_no_trace() {
    let part = "4 16 -20 0 -20 20 0 -20 20 .125 20 -20 0 20\n1 16 .3 0 0 1 0 0 0 1 0 0 0 1 stud.dat";
    let mut bench = Bench::new(part).with_file("stud.dat", "2 24 10 0 0 10 4 0");
    bench.select(&[0, 1]);
    bench.viewing.snap.set(SnapValue::Turn, number("15"));
    for id in ["act-rotate", "step-z"] {
        bench.run(id);
    }
    for _ in 0..24 {
        bench.run("step-forward");
    }
    assert_eq!(bench.text(), part);
}

#[test]
fn nothing_stays_held_in_a_part_that_is_left() {
    let mut bench = holding(LINE);
    let first = bench.editor.part().unwrap().id();
    let second = bench.editor.open("b.dat", None, Document::parse(LINE));
    bench.select(&[0]);
    bench.editor.show(first);
    bench.press("G");
    bench.editor.drag(&Placement::at(at(0, 0, 5))).unwrap();
    bench.editor.show(second);
    assert!(!bench.editor.is_dragging() && bench.editor.instant().is_none());
    bench.editor.show(first);
    assert_eq!((bench.editor.is_dragging(), bench.editor.instant()), (false, None));
    bench.press("Escape");
    assert_eq!(bench.text(), "2 24 1 0 5 3 0 5", "it was moved for good");
    bench.run("undo");
    bench.select(&[0]);
    bench.press("G");
    bench.editor.close(first);
    bench.editor.reopen().unwrap();
    assert!(!bench.editor.is_dragging());
}

#[test]
fn nothing_begins_to_move_in_a_part_that_can_only_be_looked_at() {
    let mut bench = holding(LINE);
    let file = FileKey::new(Layer::Official, "parts/b.dat");
    bench.editor.open("b.dat", Some(file), Document::parse(LINE));
    bench.select(&[0]);
    bench.viewing.handling.is_global = true;
    assert_eq!(bench.editor.run(&mut bench.viewing, "move-now"), Err(Problem::ReadOnly));
    assert_eq!((bench.viewing.act, bench.viewing.handling.is_global), (Act::Select, true));
}

#[test]
fn the_handles_go_to_the_middle_once_a_file_is_there() {
    let bench = holding("1 16 0 0 0 1 0 0 0 1 0 0 0 1 later.dat");
    assert_eq!(bench.editor.middle(), Point::ZERO);
    assert_eq!(bench.with_file("later.dat", "2 24 10 0 0 10 4 0").editor.middle(), at(10, 2, 0));
}

#[test]
fn the_pivot_goes_to_nothing_that_is_hidden() {
    let mut bench = Bench::new("2 24 1 0 0 1 4 0\n2 24 9 0 0 9 4 0");
    bench.select(&[0]);
    bench.run("hide");
    bench.run("select-nothing");
    bench.run("handles-to-point");
    assert_eq!(bench.editor.pivot().offset, at(9, 0, 0));
}

#[test]
fn a_selected_point_moves_with_all_that_is_there() {
    let mut bench = Bench::new("4 4 -20.4 -20 0 20 -20 0 20 20 0 -20 20 0\n2 24 20 20 0 60 40 0\n2 24 60 40 0 90 40 0");
    assert!(!bench.viewing.handling.takes_neighbours);
    bench.editor.select(Selection::of_points([at(20, 20, 0)])).unwrap();
    bench.press("2");
    bench.press("F6");
    bench.press("ArrowRight");
    let moved = "4 4 -20.4 -20 0 20 -20 0 20.01 20 0 -20 20 0\n2 24 20.01 20 0 60 40 0\n2 24 60 40 0 90 40 0";
    assert_eq!(bench.text(), moved);
    let points = &bench.editor.part().unwrap().selection().points;
    assert_eq!(points.values().copied().collect::<Vec<_>>(), [Vector(["20.01", "20", "0"].map(number))]);
    // A line of which both points are selected moves alone, as if the line itself were selected.
    bench.editor.select(Selection::of_points([at(60, 40, 0), at(90, 40, 0)])).unwrap();
    bench.press("ArrowRight");
    assert_eq!(bench.text().lines().nth(1), Some("2 24 20.01 20 0 60 40 0"));
    assert_eq!(bench.text().lines().nth(2), Some("2 24 60.01 40 0 90.01 40 0"));
}

#[test]
fn the_handles_of_a_missing_file_are_at_its_place() {
    let mut bench = holding("1 7 90 40 0 1 0 0 0 1 0 0 0 1 missing.dat\n2 24 -60 -30 0 60 -30 0");
    assert_eq!(bench.editor.pivot(), Placement::at(at(90, 40, 0)));
    bench.press("4");
    bench.press("F6");
    bench.press("ArrowRight");
    assert!(bench.text().starts_with("1 7 90 40 0 1.1 0"), "{}", bench.text());
}
