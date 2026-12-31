//! Selecting by hand and by command, and hiding, in small parts.
#![allow(clippy::unwrap_used, reason = "a test may stop")]

mod common;

use common::{Bench, Table, at};
use editor::{Aim, Editor, Hand, Problem, Sight, Stage, Stages, Step, Viewing};
use ldraw::{Colour, Document, Palette};
use mesh::Vector;
use tools::{Kinds, Selection, Setup};
use viewport::{Area, Camera, Frame, Held, Viewpoint};

/// Seen from the front: a square with an edge and a conditional line on its left side, a triangle to the right of it,
/// an angle in front of nothing, and a file with a line and a triangle below.
const PART: &str = "\
4 1 -10 -10 0 -10 10 0 10 10 0 10 -10 0
2 24 -10 -10 0 -10 10 0
5 24 -10 -10 0 -10 10 0 20 0 0 10 0 5
3 2 20 -10 0 20 10 0 40 10 0
0 !LPE PROTRACTOR 4 60 0 0 80 0 0 60 20 0
0 !LPE DISTANCE 4 60 -10 0 80 -10 0
1 4 0 40 0 1 0 0 0 1 0 0 0 1 two.dat";
const TWO: &str = "2 24 -10 0 0 10 0 0\n3 16 -10 5 0 0 15 0 10 5 0";

fn table() -> Table {
    front(Bench::new(PART).with_file("two.dat", TWO))
}

fn front(mut bench: Bench) -> Table {
    bench.viewing.look_from(Viewpoint::Front);
    bench.viewing.eye_mut().camera.scale = 10.0;
    Table::new(bench)
}

const CONTROL: Held = Held { control: true, shift: false, alt: false };
const CONTROL_ALT: Held = Held { control: true, shift: false, alt: true };

impl Table {
    /// The selected lines, the single shapes of files and the number of points, after a rectangle.
    fn picked(&mut self, aim: &str, from: [f64; 2], to: [f64; 2]) -> (Vec<usize>, Vec<u32>, usize) {
        self.bench.run(aim);
        self.drag(from, to);
        self.now()
    }

    fn now(&self) -> (Vec<usize>, Vec<u32>, usize) {
        let selection = self.bench.editor.part().unwrap().selection();
        (self.bench.selected(), selection.inside.iter().map(|(_, place)| *place).collect(), selection.points.len())
    }

    /// Selects one shape that comes with a line.
    fn select_inside(&mut self, line: usize, place: u32) {
        let inside = [(self.bench.line(line), place)].into();
        self.bench.editor.select(Selection { inside, ..Selection::default() }).unwrap();
    }

    /// The positions of the hidden lines.
    fn hidden(&self) -> Vec<usize> {
        let part = self.bench.editor.part().unwrap();
        let mut lines: Vec<_> =
            part.hidden().lines.iter().map(|line| part.document().position(*line).unwrap()).collect();
        lines.sort_unstable();
        lines
    }
}

/// proves: INT-105 INT-106 INT-107 INT-108
#[test]
fn the_pointer_takes_what_it_looks_for() {
    let mut table = table();
    let (from, to) = ([-30.0, -30.0], [90.0, 70.0]);
    assert_eq!(table.picked("aim-points", from, to), (vec![], vec![], 4 + 3 + 3 + 2 + 5));
    assert_eq!(table.picked("aim-faces", from, to), (vec![0, 3, 4], vec![1], 0));
    assert_eq!(table.picked("aim-edges", from, to), (vec![1, 2, 5], vec![0], 0));
    assert_eq!(table.picked("aim-subparts", from, to), (vec![6], vec![], 0));
    assert_eq!(table.picked("aim-faces", [70.0, 0.0], [70.0, 0.0]), (vec![4], vec![], 0));
    assert_eq!(table.picked("aim-faces", [55.0, -5.0], [85.0, 5.0]).0, [0; 0], "only one leg of the angle is inside");
}

#[test]
fn a_point_that_belongs_to_nothing_hides_nothing_behind_it() {
    let mut table = front(Bench::new("4 1 -10 -10 0 -10 10 0 10 10 0 10 -10 0\n0 !LPE VERTEX 0 0 -5"));
    assert_eq!(table.picked("aim-faces", [0.0, 0.0], [0.0, 0.0]).0, [0]);
    assert_eq!(table.picked("aim-points", [0.0, 0.0], [0.0, 0.0]).2, 1);
}

/// proves: INT-005a
#[test]
fn a_rectangle_with_one_point_takes_what_meets_there_and_an_empty_one_nothing() {
    let mut table = table();
    assert_eq!(table.picked("aim-faces", [18.0, -12.0], [24.0, -8.0]), (vec![3], vec![], 0));
    assert_eq!(table.picked("aim-edges", [-12.0, -12.0], [-8.0, -8.0]), (vec![1, 2], vec![], 0));
    assert_eq!(table.picked("aim-faces", [-3.0, -3.0], [3.0, 3.0]), (vec![], vec![], 0), "it is in a surface");
}

/// proves: INT-007
#[test]
fn control_and_alt_let_go_of_what_is_selected_in_a_rectangle() {
    let mut table = table();
    let (from, to) = ([-12.0, -12.0], [12.0, 12.0]);
    assert_eq!(table.picked("aim-edges", [-10.0, 0.0], [-10.0, 0.0]).0, [1, 2]);
    table.bench.select(&[1, 5]);
    table.held = CONTROL;
    assert_eq!(table.picked("aim-edges", from, to).0, [1, 2, 5]);
    table.bench.select(&[1, 5]);
    table.held = CONTROL_ALT;
    assert_eq!(table.picked("aim-edges", from, to).0, [2, 5]);
}

#[test]
fn a_single_shape_can_be_taken_out_of_a_file() {
    let mut table = table();
    table.bench.select(&[6]);
    table.held = CONTROL;
    assert_eq!(table.picked("aim-faces", [0.0, 50.0], [0.0, 50.0]), (vec![], vec![0], 0));
    assert_eq!(table.picked("aim-faces", [0.0, 50.0], [0.0, 50.0]), (vec![], vec![0, 1], 0));
}

/// proves: INT-012
#[test]
fn a_press_lets_go_of_a_background_picture() {
    let picture = "0 !LPE PNG 0 0 0 0 0 0 1 1 a.png";
    let mut table = Table::new(Bench::new(&format!("{picture}\n3 1 20 -10 0 20 10 0 40 10 0")));
    table.bench.select(&[0]);
    table.held = CONTROL;
    table.click([-30.0, 0.0]);
    assert!(table.bench.selected().is_empty());
}

/// proves: GEA-007
#[test]
fn the_pointer_can_go_through_transparent_surfaces() {
    let mut table = table();
    let glass = "4 36 -10 -10 -5 -10 10 -5 10 10 -5 10 -10 -5";
    let behind_file = "3 1 -10 45 5 0 55 5 10 45 5";
    let mut bench = Bench::new(&format!("{glass}\n{PART}\n{behind_file}")).with_file("two.dat", TWO);
    let colour = "0 !COLOUR Glass CODE 36 VALUE #C91A09 EDGE #880000 ALPHA 128";
    bench.editor.set_palette(Palette::read(colour));
    table.bench.editor = bench.editor;
    let mut taken = |at| table.picked("aim-faces", at, at);
    assert_eq!([[2.0, 0.0], [0.0, 50.0]].map(&mut taken), [(vec![0], vec![], 0), (vec![], vec![1], 0)]);
    table.bench.run("select-through");
    let mut taken = |at| table.picked("aim-faces", at, at);
    assert_eq!([[2.0, 0.0], [0.0, 50.0]].map(&mut taken), [(vec![1], vec![], 0), (vec![8], vec![], 0)]);
}

/// proves: GEA-038
#[test]
fn only_some_kinds_can_be_selected() {
    let mut table = table();
    let (from, to) = ([-30.0, -30.0], [90.0, 70.0]);
    let picked = |table: &mut Table, aim| table.picked(aim, from, to);
    table.bench.run("select-kind-quads");
    assert_eq!(picked(&mut table, "aim-faces"), (vec![3, 4], vec![1], 0));
    table.bench.run("select-kind-triangles");
    assert_eq!(picked(&mut table, "aim-faces"), (vec![3, 4], vec![1], 0), "nothing can be taken, so nothing changes");
    table.bench.run("select-kind-lines");
    assert_eq!(picked(&mut table, "aim-edges").0, [2]);
    table.bench.run("select-kind-points");
    table.bench.run("select-all");
    assert_eq!(table.now(), (vec![2], vec![], 0));
    table.bench.run("select-kind-conditionals");
    assert_eq!(table.bench.viewing.kinds, Kinds::NONE);
    table.bench.run("select-any-kind");
    assert_eq!(table.bench.viewing.kinds, Kinds::ALL);
    table.bench.run("select-no-kind");
    table.bench.run("cancel");
    assert_eq!(table.bench.viewing.kinds, Kinds::ALL);
}

/// proves: INT-109
#[test]
fn one_kind_can_be_let_go() {
    let mut table = table();
    let all: Vec<_> = (0..7).collect();
    let mut left = |aim: &str, keeps: &str| {
        let bench = &mut table.bench;
        bench.select(&all);
        bench.run(aim);
        let values = Setup::from([("keeps_subparts".to_owned(), keeps.to_owned())]);
        bench.editor.run_with(&mut bench.viewing, "deselect-kind", &values).unwrap();
        table.now()
    };
    assert_eq!(left("aim-faces", "false"), (vec![1, 2, 5], vec![0], 0));
    assert_eq!(left("aim-faces", "true"), (vec![1, 2, 5, 6], vec![], 0));
    assert_eq!(left("aim-edges", "false"), (vec![0, 3, 4], vec![1], 0));
    assert_eq!(left("aim-subparts", "false"), (vec![0, 1, 2, 3, 4, 5], vec![], 0));
    assert_eq!(left("aim-subparts", "true"), (all.clone(), vec![], 0));
}

/// proves: GEA-072
#[test]
fn next_and_previous_follow_the_text() {
    let mut bench = Bench::new("0 a\n2 24 0 0 0 1 0 0\n0 b\n2 24 0 0 0 2 0 0\n2 24 0 0 0 3 0 0");
    let mut go = |id: &str| {
        bench.run(id);
        bench.selected()
    };
    assert_eq!(["select-next", "select-next", "select-next", "select-next"].map(&mut go), [[1], [3], [4], [1]]);
    assert_eq!(["select-previous", "select-previous"].map(&mut go), [[4], [3]]);
    bench.run("hide");
    bench.select(&[1]);
    bench.run("select-next");
    assert_eq!(bench.selected(), [4], "what is hidden is left out");
}

/// proves: GEA-041
#[test]
fn new_shapes_take_the_colour_of_the_first_selected_one() {
    let mut table = table();
    let mut colour = |lines: &[usize]| {
        table.bench.select(lines);
        table.bench.run("take-colour");
        table.bench.editor.colour
    };
    assert_eq!(colour(&[6, 3]), Colour::parse("2").unwrap());
    assert_eq!(colour(&[6]), Colour::parse("4").unwrap());
    assert_eq!(colour(&[]), Colour::parse("4").unwrap(), "it stays");
    let mut bench = Bench::new("0 a comment\n2 2 0 0 0 1 0 0");
    bench.select(&[0, 1]);
    bench.run("take-colour");
    assert_eq!(bench.editor.colour, Colour::parse("2").unwrap(), "a comment has none");
}

/// proves: GEA-083 GEA-084 GEA-085
#[test]
fn only_some_lines_are_shown_until_undo() {
    let mut table = table();
    let text = table.bench.text();
    table.bench.select(&[3, 6]);
    table.bench.run("show-only");
    assert_eq!((table.hidden(), table.bench.selected()), (vec![0, 1, 2, 4, 5], vec![3, 6]));
    assert_eq!(table.picked("aim-faces", [-30.0, -30.0], [90.0, 70.0]), (vec![3], vec![1], 0));
    table.bench.run("show-all");
    assert!(table.hidden().is_empty());
    table.bench.select(&[4, 3]);
    table.bench.run("show-until");
    assert_eq!((table.hidden(), table.bench.selected()), (vec![4, 5, 6], vec![0, 1, 2, 3]));
    table.bench.select(&[0]);
    table.bench.run("hide");
    assert_eq!((table.hidden(), table.bench.selected()), (vec![0, 4, 5, 6], vec![]));
    table.bench.run("undo");
    assert_eq!((table.hidden(), table.bench.selected()), (vec![4, 5, 6], vec![0]));
    table.bench.run("undo");
    assert_eq!(table.hidden(), [0; 0]);
    table.bench.run("redo");
    assert_eq!(table.hidden(), [4, 5, 6]);
    assert_eq!(table.bench.text(), text, "it is never in the file");
    assert!(!table.bench.editor.part().unwrap().is_changed());
}

#[test]
fn hiding_needs_more_than_points() {
    let mut bench = Bench::new("2 24 0 0 0 1 0 0");
    bench.select_points(&[at(0, 0, 0)]);
    assert!(matches!(bench.editor.hide(), Err(Problem::NothingSelected)));
}

#[test]
fn what_belongs_to_the_selection_is_one_command_away() {
    let mut table = table();
    let mut after = |id: &str, values: &[(&str, &str)]| {
        let bench = &mut table.bench;
        bench.select(&[1]);
        let values = values.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
        bench.editor.run_with(&mut bench.viewing, id, &values).unwrap();
        bench.selected()
    };
    assert_eq!(after("select-touching", &[]), [0, 1, 2]);
    assert_eq!(after("select-connected", &[("same_kind", "true")]), [1]);
    assert_eq!(after("select-same-kind", &[]), [1, 5]);
    assert_eq!(after("select-same-colour", &[]), [1, 2]);
    assert_eq!(after("select-inverse", &[]), [0, 2, 3, 4, 5, 6]);
    assert_eq!(after("select-options", &[("by_edges", "true"), ("same_colour", "true")]), [1]);
    assert_eq!(after("select-touching", &[]), [1, 2], "the options stay");
    table.bench.select(&[0]);
    table.bench.run("select-same-plane");
    assert_eq!(table.now(), (vec![0, 3], vec![1], 0));
    table.bench.run("undo");
    assert_eq!(table.bench.selected(), [0], "selecting is a step");
}

#[test]
fn selecting_after_undo_keeps_what_was_undone() {
    let mut bench = Bench::new("2 24 0 0 0 1 0 0\n2 24 0 0 0 2 0 0");
    bench.select(&[1]);
    bench.run("delete");
    bench.run("undo");
    bench.run("select-next");
    bench.run("redo");
    assert_eq!(bench.text(), "2 24 0 0 0 1 0 0");
}

/// proves: GEA-084
#[test]
fn one_shape_of_a_file_stands_for_its_line() {
    let mut table = table();
    table.select_inside(6, 1);
    table.bench.run("show-until");
    assert_eq!(table.hidden(), [0; 0]);
    assert_eq!(table.bench.selected(), [0, 1, 2, 3, 4, 5, 6]);
    table.select_inside(6, 1);
    table.bench.run("select-previous");
    assert_eq!(table.bench.selected(), [5]);
}

#[test]
fn a_shape_of_another_file_does_not_stay_hidden() {
    let mut table = table();
    table.select_inside(6, 1);
    table.bench.run("hide");
    let rewrite = |table: &mut Table, text: &str| {
        table.bench.editor.rewrite(table.bench.line(6), text, Step::New).unwrap();
        table.bench.editor.part().unwrap().hidden().inside.len()
    };
    assert_eq!(rewrite(&mut table, "1 7 0 50 0 1 0 0 0 1 0 0 0 1 TWO.dat"), 1);
    assert_eq!(rewrite(&mut table, "1 7 0 50 0 1 0 0 0 1 0 0 0 1 three.dat"), 0);
}

/// proves: GEA-011
#[test]
fn hidden_shapes_are_not_completed() {
    let mut table = front(Bench::new("2 24 0 0 0 10 0 0\n2 24 0 0 0 0 10 0\n2 24 10 0 0 0 10 0"));
    table.bench.viewing.handling.takes_neighbours = true;
    table.bench.select(&[0]);
    table.bench.run("hide");
    assert_eq!(table.picked("aim-points", [-5.0, -5.0], [15.0, 15.0]), (vec![1, 2], vec![], 3));
}

#[test]
fn lines_that_are_not_drawn_are_not_found_at_their_ends() {
    let mut table = table();
    let corner = [-10.0, -10.0];
    assert_eq!(table.picked("aim-edges", corner, corner).0, [1, 2]);
    table.bench.run("lines-edges");
    assert_eq!(table.picked("aim-edges", corner, corner).0, [1]);
    table.bench.run("lines-none");
    assert_eq!(table.picked("aim-edges", corner, corner).0, [0; 0]);
}

#[test]
fn a_file_is_found_beside_shapes_of_the_part() {
    let around = "3 1 -30 30 5 30 30 5 0 90 5\n2 24 -30 39.7 0 30 39.7 0";
    let mut table = front(Bench::new(&format!("{around}\n{PART}")).with_file("two.dat", TWO));
    let near = [0.0, 39.5];
    assert_eq!(table.picked("aim-subparts", near, near).0, [8]);
}

#[test]
fn a_point_that_is_too_far_away_is_no_harm_to_others() {
    let far = format!("2 24 1{} 0 0 20 0 0", "0".repeat(39));
    let mut table = front(Bench::new(&format!("2 24 -10 0 0 -5 0 0\n{far}")));
    assert_eq!(table.picked("aim-edges", [-7.0, 0.0], [-7.0, 0.0]).0, [0]);
}

#[test]
fn points_that_a_tool_would_move_are_not_taken() {
    let mut table = front(Bench::new("2 24 0 0 0 10 0 0\n2 24 70 0 0 70 20 0"));
    let bench = &mut table.bench;
    bench.select(&[0]);
    let values = Setup::from([("by".to_owned(), "50 0 0".to_owned())]);
    bench.editor.run_with(&mut bench.viewing, "move", &values).unwrap();
    let job = bench.editor.job().unwrap();
    bench.editor.answer(job.run(&|_| {})).unwrap();
    bench.viewing.aim = Aim::Points;
    let mut points = |x: f64| {
        table.click([x, 0.0]);
        table.bench.editor.part().unwrap().selection().points.values().copied().collect::<Vec<_>>()
    };
    assert_eq!(points(60.0), []);
    assert_eq!(points(70.0), [at(70, 0, 0)]);
}

#[test]
fn helpers_and_points_count_for_the_size_of_a_part() {
    let bench = Bench::new("0 !LPE VERTEX 500 0 0\n0 !LPE DISTANCE 4 500 10 0 600 10 0");
    let mut stage = Stage::default();
    stage.refresh(&bench.editor, &bench.viewing);
    assert_eq!(stage.fitting(Camera::FRONT, [100.0; 2], &[]).centre, Vector([550.0, 5.0, 0.0]));
}

#[test]
fn a_missing_file_counts_for_the_size_of_a_part() {
    let bench = Bench::new("4 4 -10 0 -10 -10 0 10 10 0 10 10 0 -10\n1 16 200 0 0 1 0 0 0 1 0 0 0 1 nothere.dat");
    let mut stage = Stage::default();
    stage.refresh(&bench.editor, &bench.viewing);
    let camera = stage.fitting(Camera::FRONT, [100.0; 2], &[]);
    let area = Area { width: 100.0, height: 100.0, ..Area::default() };
    let [x, y] = Frame { camera, area }.place(Vector([200.0, 0.0, 0.0]));
    assert!(area.contains(x, y), "its mark is at {x}, {y}");
}

#[test]
fn a_part_keeps_clear_of_what_covers_the_picture() {
    let bench = Bench::new("4 4 -10 -10 0 -10 10 0 10 10 0 10 -10 0");
    let mut stage = Stage::default();
    stage.refresh(&bench.editor, &bench.viewing);
    let area = Area { width: 400.0, height: 200.0, ..Area::default() };
    // Where the corners of the square are.
    let seen = |covers: &[Area]| {
        let frame = Frame { camera: stage.fitting(Camera::FRONT, [400.0, 200.0], covers), area };
        [-10.0, 10.0].map(|at| frame.place(Vector([at, at, 0.0])))
    };
    let free = seen(&[]);
    assert_eq!(free.map(|[_, y]| y.round()), [28.0, 172.0]);
    let beside = Area { x: 0.0, y: 150.0, width: 40.0, height: 50.0 };
    assert_eq!(seen(&[beside]), free, "what is beside it changes nothing");
    let below = Area { x: 100.0, y: 130.0, width: 200.0, height: 60.0 };
    assert_eq!(seen(&[below]).map(|[_, y]| y.round()), [28.0, 122.0]);
    assert_eq!(seen(&[area]), free, "there is no room at all");
}

/// Line ids are only different within one part.
#[test]
fn a_view_of_another_part_finds_what_it_shows() {
    let mut editor = Editor::new();
    let line = |y: i32| Document::parse(&format!("2 24 -10 {y} 0 10 {y} 0"));
    let [first, second] = [("a.dat", 0), ("b.dat", 8)].map(|(name, y)| editor.open(name, None, line(y)));
    editor.show(first);
    let mut viewing = Viewing::default();
    viewing.aim = Aim::Points;
    viewing.follow(&editor);
    editor.run(&mut viewing, "split-beside").unwrap();
    viewing.eyes[1].part = Some(second);
    viewing.eyes.iter_mut().for_each(|eye| eye.camera = Viewpoint::Front.camera(10.0));
    let room = Area { x: 0.0, y: 0.0, width: 800.0, height: 800.0 };
    let mut stages = Stages::default();
    stages.refresh(&editor, &viewing);
    let (eye, frame) =
        viewing.frames(room).into_iter().find(|(eye, _)| viewing.eyes[*eye].part == Some(second)).unwrap();
    let Vector([x, y, _]) = frame.project(Vector([10.0, 8.0, 0.0]));
    let sight = Sight { editor: &editor, viewing: &viewing, stages: &stages, room };
    let (aimed, picked) = Hand::default().aims_at(&sight, [frame.area.x + x, frame.area.y + y]).unwrap();
    assert_eq!((aimed, picked.points.into_values().collect()), (eye, vec![at(10, 8, 0)]));
}
