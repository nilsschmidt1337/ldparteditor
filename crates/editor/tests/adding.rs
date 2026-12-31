//! Adding shapes by pressing points in a view, as a page does it.
#![allow(clippy::unwrap_used, clippy::panic, reason = "a test may stop")]

mod common;

use common::{Bench, Table, at, number};
use decimal::Decimal;
use editor::{Adding, Addition, Problem, Status, Touch, WrongName};
use ldraw::{Document, FileKey, Layer, Point, ShapeKind};
use mesh::Vector;
use tools::{SnapSize, SnapValue};
use viewport::{Area, Camera, FaceMode, Frame, Held, Viewpoint};

/// Seen from the front, ten pixels for one unit, with the origin at 500, 500.
const FRAME: Frame = Frame {
    camera: Camera { scale: 10.0, ..Camera::FRONT },
    area: Area { x: 0.0, y: 0.0, width: 1000.0, height: 1000.0 },
};
const NOTHING: Held = Held { shift: false, control: false, alt: false };
const SHIFT: Held = Held { shift: true, ..NOTHING };
const CONTROL: Held = Held { control: true, ..NOTHING };

fn bench(text: &str, id: &str) -> Bench {
    let mut bench = Bench::new(text);
    bench.viewing.snap.set(SnapValue::Shift, number("1"));
    bench.run(id);
    bench
}

fn shown(x: f64, y: f64) -> [f64; 2] {
    [500.0 + 10.0 * x, 500.0 + 10.0 * y]
}

/// Moves the pointer to a place and says what it would start from.
fn hover(bench: &mut Bench, [x, y]: [f64; 2], held: Held) -> Vec<Point> {
    let touch = Touch {
        editor: &bench.editor,
        viewing: &bench.viewing,
        frame: &FRAME,
        points: &[],
        at: Some(shown(x, y)),
        surface: None,
        held,
    };
    let adding = bench.viewing.adding.as_ref().unwrap().hover(&touch);
    bench.viewing.adding.insert(adding).points.clone()
}

/// Presses a place or, without one, draws a rectangle around some points. Says why nothing was added.
fn press(bench: &mut Bench, place: Option<[f64; 2]>, points: &[Point]) -> Option<String> {
    let at = place.map(|[x, y]| shown(x, y));
    let touch = Touch {
        editor: &bench.editor,
        viewing: &bench.viewing,
        frame: &FRAME,
        points,
        at,
        surface: None,
        held: NOTHING,
    };
    let pressed = bench.viewing.adding.as_ref().unwrap().press(&touch);
    bench.viewing.adding = Some(pressed.adding);
    if !pressed.lines.is_empty() {
        bench.editor.add_lines(pressed.lines).unwrap();
    }
    pressed.refusal.map(|refusal| refusal.to_string())
}

fn click(bench: &mut Bench, places: &[[f64; 2]]) {
    for place in places {
        assert_eq!(press(bench, Some(*place), &[]), None, "at {place:?}");
    }
}

/// proves: GEA-050a GEA-059
#[test]
fn adding_starts_begins_anew_and_ends() {
    let mut bench = Bench::new("2 24 0 0 0 1 0 0");
    for (key, what) in [
        ("5", Addition::Shape(ShapeKind::Vertex)),
        ("6", Addition::Shape(ShapeKind::Triangle)),
        ("7", Addition::Shape(ShapeKind::Quad)),
        ("8", Addition::Shape(ShapeKind::Line)),
        ("9", Addition::Shape(ShapeKind::Conditional)),
        ("D", Addition::Shape(ShapeKind::Distance)),
        ("P", Addition::Shape(ShapeKind::Protractor)),
    ] {
        bench.select(&[0]);
        let id = bench.press(key);
        assert_eq!(bench.viewing.adding, Some(Adding::new(what)));
        assert_eq!((bench.is_on(&id), bench.selected().len()), (Some(true), 0));
    }
    click(&mut bench, &[[1.0, 1.0]]);
    bench.press("P");
    assert_eq!(bench.viewing.adding, Some(Adding::new(Addition::Shape(ShapeKind::Protractor))), "first it begins anew");
    bench.press("P");
    assert_eq!(bench.viewing.adding, None);
    assert_eq!(bench.is_on("cancel-with-right-button"), Some(false));
    bench.run("cancel-with-right-button");
    assert!(bench.viewing.mouse.cancels_adding);
}

#[test]
fn choosing_what_the_pointer_selects_ends_adding() {
    for id in ["aim-points", "aim-edges", "aim-faces", "aim-subparts"] {
        let mut bench = bench("", "add-line");
        bench.run(id);
        assert_eq!(bench.viewing.adding, None, "{id}");
    }
}

/// proves: GEA-050 GEA-012
#[test]
fn a_place_is_on_the_steps_or_a_point_that_is_there() {
    let mut bench = bench("", "add-point");
    click(&mut bench, &[[2.7, -3.6], [2.7, -3.6]]);
    assert_eq!(bench.text(), "\n0 !LPE VERTEX 2 -3 0\n0 !LPE VERTEX 2 -3 0".trim_start(), "toward zero, and twice");
    bench.viewing.snap.size = SnapSize::Plate;
    click(&mut bench, &[[27.0, 27.0]]);
    assert!(bench.text().ends_with("20 24 0"), "{}", bench.text());
    bench.run("add-line");
    press(&mut bench, Some([1.0, 1.0]), &[at(1, 1, 7)]);
    assert_eq!(bench.viewing.adding.unwrap().points, [at(1, 1, 7)]);
}

/// proves: GEA-051 GEA-052 INT-121a
#[test]
fn lines_go_on_from_the_nearer_end() {
    let mut bench = bench("", "add-line");
    click(&mut bench, &[[0.0, 0.0], [10.0, 0.0], [10.0, 5.0]]);
    assert_eq!(hover(&mut bench, [9.0, 1.0], NOTHING), [at(10, 0, 0)]);
    let status = |bench: &Bench| Status::new(&bench.editor, &bench.viewing, None, Some(&FRAME), None).length.unwrap();
    assert_eq!(status(&bench), "1.4142 LDU, .57 mm");
    click(&mut bench, &[[5.0, 0.0]]);
    assert_eq!(bench.text(), "2 24 0 0 0 10 0 0\n2 24 10 0 0 10 5 0\n2 24 10 0 0 5 0 0");
    bench.run("add-line");
    click(&mut bench, &[[10.0, 0.0]]);
    assert_eq!(press(&mut bench, Some([10.0, 0.0]), &[]).unwrap(), "This point is there already");
    assert_eq!(press(&mut bench, Some([0.0, 0.0]), &[]).unwrap(), "There is one at these points already");
    assert!(!bench.viewing.adding.as_ref().unwrap().has_begun(), "it begins anew");
    bench.run("add-distance");
    click(&mut bench, &[[0.0, 0.0], [10.0, 0.0]]);
    assert!(bench.text().ends_with("0 !LPE DISTANCE 24 0 0 0 10 0 0"), "a measure may lie on a line");
    bench.run("undo");
    assert!(!bench.text().contains("DISTANCE"), "one step");
}

/// proves: GEA-053 GEA-053a GEA-054
#[test]
fn triangles_grow_at_the_nearest_side_and_face_the_viewer() {
    let mut bench = bench("", "add-triangle");
    click(&mut bench, &[[0.0, 0.0], [10.0, 0.0], [0.0, 10.0]]);
    assert_eq!(bench.text(), "3 16 10 0 0 0 0 0 0 10 0");
    let mut side = hover(&mut bench, [8.0, 8.0], NOTHING);
    side.sort_by_key(|point| point[0]);
    assert_eq!(side, [at(0, 10, 0), at(10, 0, 0)]);
    click(&mut bench, &[[10.0, 10.0]]);
    bench.run("turn-new-surfaces");
    bench.run("add-triangle");
    click(&mut bench, &[[0.0, 0.0], [-10.0, 0.0], [0.0, -10.0]]);
    let text = bench.text();
    let fronts: Vec<_> = text.lines().map(is_front).collect();
    assert_eq!(fronts, [true, true, false], "{text}");
    bench.run("add-angle");
    click(&mut bench, &[[0.0, 0.0], [10.0, 0.0], [0.0, 10.0]]);
    assert!(bench.text().ends_with("0 !LPE PROTRACTOR 16 0 0 0 10 0 0 0 10 0"), "the first point is the corner");
}

/// The size of some triangles together, and which of them show their front.
fn sizes(lines: &[&str]) -> (f64, Vec<bool>) {
    let area = lines.iter().map(|line| {
        let [a, b, c] = corners(line)[..] else { panic!("{line} is no triangle") };
        0.5 * (b - a).cross(c - a).length()
    });
    (area.sum(), lines.iter().map(|line| is_front(line)).collect())
}

fn corners(line: &str) -> Vec<Vector> {
    let numbers: Vec<f64> = line.split(' ').skip(2).map(|number| number.parse().unwrap()).collect();
    numbers.as_chunks::<3>().0.iter().copied().map(Vector).collect()
}

/// Whether the front of a surface is seen from the front, if its corners go counter-clockwise.
fn is_front(line: &str) -> bool {
    let corners = corners(line);
    (corners[1] - corners[0]).cross(corners[2] - corners[0])[2] < 0.0
}

#[test]
fn a_part_that_goes_clockwise_stays_so() {
    let mut bench = bench("0 BFC CERTIFY CW", "add-triangle");
    click(&mut bench, &[[0.0, 0.0], [10.0, 0.0], [0.0, 10.0]]);
    assert!(!is_front(bench.text().lines().last().unwrap()));
}

/// proves: GEA-055 GEA-061
#[test]
fn quads_are_never_crossed_dented_or_bent() {
    let mut bench = bench("", "add-quad");
    // In an order in which the sides would cross.
    click(&mut bench, &[[0.0, 0.0], [10.0, 0.0], [0.0, 10.0], [10.0, 10.0]]);
    assert_eq!(bench.text(), "4 16 10 0 0 0 0 0 0 10 0 10 10 0");
    click(&mut bench, &[[20.0, 0.0], [20.0, 10.0]]);
    assert!(bench.text().ends_with("4 16 20 0 0 10 0 0 10 10 0 20 10 0"), "two more points: {}", bench.text());
    bench.run("add-quad");
    // A corner lies between the others, and the nearer one of the first two goes on.
    click(&mut bench, &[[0.0, -10.0], [10.0, -30.0], [0.0, -20.0], [-10.0, -30.0]]);
    let (area, fronts) = sizes(&bench.text().lines().skip(2).collect::<Vec<_>>());
    assert!((area - 150.0).abs() < 1e-9 && fronts == [true, true], "{}", bench.text());
    bench.run("add-quad");
    let bent = [at(0, 50, 0), at(10, 50, 0), at(10, 60, 0), at(0, 60, 2)];
    let place = |point: &Point| Some([point[0].to_f64(), point[1].to_f64()]);
    let add = |bench: &mut Bench| bent.iter().map(|point| press(bench, place(point), &[*point])).last().unwrap();
    assert_eq!(add(&mut bench).unwrap(), "This quad would be bent too much");
    assert_eq!(bench.viewing.adding.as_ref().unwrap().points.len(), 3, "the others are still there");
    bench.viewing.rules.flatness = 20.0;
    bench.run("add-quad");
    assert_eq!(add(&mut bench), None);
    bench.run("add-triangle");
    click(&mut bench, &[[0.0, 70.0], [10.0, 70.0]]);
    assert_eq!(press(&mut bench, Some([20.0, 70.0]), &[]).unwrap(), "These points lie on one line");
    bench.run("allow-invalid");
    assert_eq!(press(&mut bench, Some([20.0, 70.0]), &[]), None);
}

/// proves: GEA-061
#[test]
fn a_dent_is_cut_at_its_corner_wherever_that_is() {
    let mut arrow = [at(0, -20, 0), at(10, -30, 0), at(0, -10, 0), at(-10, -30, 0)];
    for turn in 0..8 {
        if turn == 4 {
            arrow.reverse();
        }
        arrow.rotate_left(1);
        let shapes = tools::adding::Rules::default().shapes(
            ShapeKind::Quad,
            ldraw::Colour::MAIN,
            &arrow,
            -FRAME.away(),
            false,
            &[],
        );
        let lines: Vec<_> = shapes.unwrap().iter().map(ToString::to_string).collect();
        let (area, fronts) = sizes(&lines.iter().map(String::as_str).collect::<Vec<_>>());
        assert!((area - 100.0).abs() < 1e-9 && fronts == [true, true], "{arrow:?} became {lines:?}");
    }
}

/// proves: GEA-056
#[test]
fn conditional_lines_go_on_from_the_nearer_end_with_three_points() {
    let mut bench = bench("", "add-conditional");
    click(&mut bench, &[[0.0, 0.0], [10.0, 0.0], [5.0, 5.0], [5.0, -5.0]]);
    assert_eq!(bench.text().split(' ').take(2).collect::<Vec<_>>(), ["5", "24"]);
    assert_eq!(hover(&mut bench, [12.0, 1.0], NOTHING), [at(10, 0, 0)]);
    click(&mut bench, &[[20.0, 0.0], [15.0, 5.0], [15.0, -5.0]]);
    assert_eq!(bench.text().lines().count(), 2);
    bench.run("add-conditional");
    click(&mut bench, &[[10.0, 0.0], [0.0, 0.0], [1.0, 1.0]]);
    assert!(press(&mut bench, Some([2.0, 2.0]), &[]).is_some(), "only one for each edge");
}

/// proves: GEA-057 GEA-058
#[test]
fn shift_starts_somewhere_else_and_control_stays() {
    let mut bench = bench("4 16 40 40 0 50 40 0 50 50 0 40 50 0\n2 24 -40 0 0 -40 20 0", "add-line");
    click(&mut bench, &[[0.0, 0.0]]);
    assert_eq!(hover(&mut bench, [-38.0, 18.0], SHIFT), [at(-40, 20, 0)], "the nearest end of an edge");
    click(&mut bench, &[[-30.0, 20.0]]);
    let start = hover(&mut bench, [-31.0, 20.0], NOTHING);
    assert_eq!(hover(&mut bench, [-41.0, 20.0], CONTROL), start);
    assert_eq!(bench.viewing.adding.as_ref().unwrap().next, Some(at(-41, 20, 0)), "the other end follows");
    assert_ne!(hover(&mut bench, [-41.0, 20.0], NOTHING), start);
    let hint = Status::new(&bench.editor, &bench.viewing, None, Some(&FRAME), None).guide;
    assert!(hint.iter().any(|note| note.contains("Shift") && note.contains("Ctrl")), "{hint:?}");
    for id in ["add-triangle", "add-quad", "add-angle"] {
        bench.run(id);
        click(&mut bench, &[[0.0, 0.0], [5.0, 0.0]]);
        let mut side = hover(&mut bench, [45.0, 39.0], SHIFT);
        side.sort_by_key(|point| point[0]);
        assert_eq!(side, [at(40, 40, 0), at(50, 40, 0)], "the nearest side");
    }
}

/// proves: GEA-060 GEA-012 INT-087
#[test]
fn a_rectangle_gives_all_points_in_it_at_once() {
    let mut bench = bench("", "add-triangle");
    let corners = [at(0, 0, 0), at(10, 0, 0), at(0, 10, 0)];
    assert_eq!(press(&mut bench, None, &corners), None);
    assert_eq!(bench.text().lines().count(), 1, "exactly as many as it needs");
    bench.run("add-triangle");
    press(&mut bench, None, &[]);
    assert!(!bench.viewing.adding.as_ref().unwrap().has_begun(), "an empty rectangle is nothing");
    press(&mut bench, None, &[at(30, 0, 0), at(20, 0, 0)]);
    assert_eq!(bench.viewing.adding.as_ref().unwrap().points, [at(20, 0, 0), at(30, 0, 0)], "in their order");
    click(&mut bench, &[[20.0, 10.0]]);
    assert_eq!(bench.text().lines().count(), 2);
    // Half a unit is 5 pixels, which is too near.
    bench.run("add-line");
    let near = Vector([number(".5"), number("40"), number("9")]);
    press(&mut bench, None, &[near, at(0, 40, 0), at(10, 40, 0)]);
    assert!(bench.text().ends_with("2 24 0 40 0 10 40 0"), "{}", bench.text());
    bench.viewing.merge_distance = None;
    bench.run("add-triangle");
    press(&mut bench, None, &[near, at(0, 40, 0), at(10, 40, 0)]);
    assert!(bench.text().contains(".5 40 9"), "{}", bench.text());
    bench.viewing.rules.apart = number("1");
    bench.run("add-line");
    let nearer = Vector([number(".5"), number("60"), number("0")]);
    press(&mut bench, None, &[nearer, at(0, 60, 0), at(10, 60, 0)]);
    assert!(bench.text().ends_with("2 24 0 60 0 10 60 0"), "{}", bench.text());
    let repaired = tools::adding::Rules { flatness: -3.0, apart: number("2"), ..Default::default() }.repaired();
    assert_eq!((repaired.flatness, repaired.apart), (0.01, number("1")));
    // Every tenth of a unit is a point, each of them near to the next one.
    let row: Vec<_> = (0..20_000).map(|tenths| Vector([Decimal::new(tenths, 1), number("0"), number("0")])).collect();
    bench.viewing.merge_distance = Some(7);
    press(&mut bench, None, &row);
    assert_eq!(bench.viewing.adding.as_ref().unwrap().points, [at(0, 0, 0)], "one takes the next one with it");
}

/// From below, the corners of a plate hide those of its top.
#[test]
fn of_points_behind_each_other_the_one_in_front_is_taken() {
    let bench = bench("", "add-line");
    let points = [at(1, 1, 0), at(1, 1, 9)];
    for (viewpoint, front) in [(Viewpoint::Front, points[0]), (Viewpoint::Back, points[1])] {
        let frame = Frame { camera: viewpoint.camera(10.0), ..FRAME };
        let at = Some(frame.place(front.real()));
        let touch = Touch {
            editor: &bench.editor,
            viewing: &bench.viewing,
            frame: &frame,
            points: &points,
            at,
            surface: None,
            held: NOTHING,
        };
        assert_eq!(bench.viewing.adding.as_ref().unwrap().press(&touch).adding.points, [front], "{viewpoint:?}");
    }
}

#[test]
fn a_subpart_is_put_where_the_pointer_is() {
    let mut bench = bench("", "add-point");
    bench.viewing.adding = Some(Adding::new(Addition::Subpart("stud.dat".into())));
    click(&mut bench, &[[3.0, 4.0]]);
    assert_eq!(bench.text(), "1 16 3 4 0 1 0 0 0 1 0 0 0 1 stud.dat");
    let name = |name: &str| [("file".to_owned(), name.to_owned())].into();
    let broken = bench.editor.run_with(&mut bench.viewing, "add-subpart", &name("a.dat\n0 more"));
    assert!(broken.is_err(), "a name is only a part of a line");
    assert!(bench.editor.run_with(&mut bench.viewing, "add-subpart", &name("s\\a b.dat")).is_ok());
    bench.editor.add_lines(Vec::new()).unwrap();
    bench.run("undo");
    assert_eq!(bench.text(), "", "adding nothing is no step");
}

#[test]
fn a_part_uses_neither_itself_nor_a_file_without_a_name() {
    let mut bench = Bench::new("").with_file("a.dat", "0 A").with_file("b.dat", "1 16 0 0 0 1 0 0 0 1 0 0 0 1 a.dat");
    let key = FileKey::new(Layer::Beside, "a.dat");
    let part = bench.editor.open("a.dat", Some(key), Document::default());
    bench.viewing.follow(&bench.editor);
    assert_eq!(bench.editor.current(), Some(part));
    let mut refused = |name: &str| {
        let refused = bench.editor.run_with(&mut bench.viewing, "add-subpart", &[("file".into(), name.into())].into());
        assert!(refused.is_ok() == bench.viewing.adding.is_some());
        refused.err()
    };
    assert_eq!(refused("   "), Some(Problem::Name(WrongName::Empty)));
    assert_eq!(refused(" A.dat "), Some(Problem::WouldUseItself("A.dat".into())));
    assert_eq!(refused("b.dat"), Some(Problem::WouldUseItself("b.dat".into())));
    assert_eq!(refused(" stud.dat "), None);
    assert_eq!(bench.viewing.adding.as_ref().unwrap().what, Addition::Subpart("stud.dat".into()));
    let status = Status::new(&bench.editor, &bench.viewing, None, None, None);
    assert_eq!(status.guide, ["Press the place in a view where stud.dat goes"]);
}

/// A table with one view from this direction and steps of one unit.
fn table(text: &str, viewpoint: Viewpoint, ids: &[&str]) -> Table {
    let mut bench = bench(text, ids[0]);
    ids[1..].iter().for_each(|id| drop(bench.run(id)));
    bench.viewing.eyes[0].camera = viewpoint.camera(10.0);
    Table::new(bench)
}

#[test]
fn a_line_that_is_drawn_shows_the_size_of_a_picture() {
    let mut table = table("0 !LPE PNG 0 0 0 0 0 0 40 30 a.png", Viewpoint::Front, &["measure-picture", "add-line"]);
    table.click([0.0, 0.0]);
    table.click([5.0, 0.0]);
    let bench = &mut table.bench;
    let measured = bench.editor.measured(&bench.viewing).expect("the line is what was asked for");
    assert_eq!((measured.ends, bench.viewing.adding.is_none()), ([at(0, 0, 0), at(5, 0, 0)], true));
    bench.editor.calibrate(measured, number("10")).unwrap();
    assert!(bench.text().starts_with("0 !LPE PNG 0 0 0 0 0 0 80 60 a.png"), "{}", bench.text());
}

#[test]
fn what_is_drawn_lies_on_the_surface_under_the_pointer() {
    const BOX: &str =
        "4 16 -9 -3 9 9 -3 9 9 -3 -9 -9 -3 -9\n4 16 -9 8 9 9 8 9 9 8 -9 -9 8 -9\n1 16 40 5 0 1 0 0 0 1 0 0 0 1 b.dat";
    let mut table = table(BOX, Viewpoint::Top, &["add-line"]);
    table.bench = table.bench.with_file("b.dat", "3 16 -9 0 9 9 0 9 9 0 -9");
    table.bench.viewing.eyes[0].camera.centre = at(0, 4, 0).real();
    for place in [[1.2, 2.0], [5.0, 2.0], [44.0, 1.0], [70.0, 1.0]] {
        table.click(place);
    }
    let text = table.bench.text();
    let lines: Vec<_> = text.lines().skip(3).collect();
    // From above, z goes up. Beside everything, a line goes on as deep as it began.
    assert_eq!(lines[0], "2 24 1 -3 -2 5 -3 -2", "{text}");
    assert!(lines[1].starts_with("2 24 ") && lines[1].contains("44 5 -1"), "{text}");
    assert!(lines[2].ends_with("70 5 -1"), "{text}");
    // What isn't drawn is nothing to draw on.
    table.bench.run("undo");
    table.bench.viewing.eyes[0].display.faces = FaceMode::Hidden;
    table.bench.viewing.adding = Some(Adding::new(Addition::Shape(ShapeKind::Vertex)));
    table.click([3.0, 0.0]);
    assert!(table.bench.text().ends_with("0 !LPE VERTEX 3 4 0"), "{}", table.bench.text());
}
