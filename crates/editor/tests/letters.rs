//! What is written and drawn over a view: distances, angles, axes, rulers and frames.
#![allow(clippy::unwrap_used, reason = "a test may stop")]

mod common;

use common::{Bench, at};
use editor::{Adding, Addition, Form, Role, Sketch, Unit};
use ldraw::{Document, FileKey, Layer};
use mesh::Placement;
use viewport::{Area, Camera, Frame, ViewCount, Viewpoint};

const AREA: Area = Area { x: 0.0, y: 0.0, width: 400.0, height: 300.0 };

fn frame(viewpoint: Viewpoint) -> Frame {
    Frame { camera: viewpoint.camera(2.0), area: AREA }
}

fn seen(bench: &Bench, viewpoint: Viewpoint, pointer: Option<[f64; 2]>) -> Vec<Sketch> {
    bench.viewing.letters(&bench.editor, 0, frame(viewpoint), pointer)
}

/// All words, with their places.
fn words(sketches: &[Sketch]) -> Vec<(&str, [f64; 2])> {
    let words = sketches.iter().filter_map(|sketch| match &sketch.form {
        Form::Words { at, words } => Some((words.as_str(), *at)),
        _ => None,
    });
    words.collect()
}

fn lines(sketches: &[Sketch]) -> Vec<(Vec<[f64; 2]>, Role)> {
    let lines = sketches.iter().filter_map(|sketch| match &sketch.form {
        Form::Line { points, .. } => Some((points.clone(), sketch.role)),
        _ => None,
    });
    lines.collect()
}

fn texts(sketches: &[Sketch]) -> Vec<&str> {
    words(sketches).into_iter().map(|(words, _)| words).collect()
}

/// proves: RND-082 RND-083 GEB-139
#[test]
#[ignore = "needs oracle/setup"]
fn distances_and_angles_have_the_same_numbers() {
    for job in oracle::jobs("measures") {
        let part = job.part();
        for line in job.result().lines() {
            let mut theirs = line.split('\t');
            let number: usize = theirs.next().unwrap().parse().unwrap();
            let text = part.line_at(number - 1).unwrap().text();
            let sketches = seen(&Bench::new(text), Viewpoint::Front, None);
            let ours: Vec<_> = texts(&sketches).into_iter().filter(|words| *words != "*").collect();
            let theirs: Vec<_> = theirs.collect();
            assert_eq!(ours.len(), theirs.len(), "{text}");
            let pairs = ours.iter().map(|words| words.rsplit(' ').next().unwrap()).zip(theirs);
            let different = pairs.filter(|(ours, theirs)| ours != theirs);
            let different = different.map(|(ours, theirs)| format!("{ours} instead of {theirs} in line {number}"));
            assert_eq!(job.unexpected(different.collect()), [""; 0], "{text}");
        }
    }
}

/// proves: RND-082 RND-083 RND-018 GEB-139
#[test]
fn measures_stand_at_their_lines() {
    let mut bench = Bench::new("0 !LPE DISTANCE 0 0 0 0 40 20 0\n0 !LPE PROTRACTOR 0 -50 0 0 -40 0 0 -50 10 0");
    let sketches = seen(&bench, Viewpoint::Front, None);
    let found = words(&sketches);
    assert_eq!(found[0], ("*", [200.0, 150.0]), "at the first point");
    assert_eq!(found[1], ("D 44.7214", [240.0, 170.0]), "at the middle");
    let rows = ["D 44.7214", "Dmm 17.8885", "Dst 2.2361", "dX 40.0000", "dY 20.0000", "dZ 0.0000"];
    assert_eq!(texts(&sketches)[1..7], rows);
    assert_eq!(found[7], ("90.0000°", [100.0, 150.0]), "at its first point");

    // Along the axes of the handles.
    let turn = mesh::Matrix([at(0, 1, 0), at(-1, 0, 0), at(0, 0, 1)]);
    bench.editor.set_pivot(Some(Placement { matrix: turn, offset: at(0, 0, 0) })).unwrap();
    let turned = seen(&bench, Viewpoint::Front, None);
    let along = |sketches: &[Sketch]| texts(sketches)[4..7].iter().map(ToString::to_string).collect::<Vec<_>>();
    let ways = along(&turned);
    assert!(ways[0].ends_with("20.0000") && ways[1].ends_with("40.0000"), "{ways:?}");

    bench.run("lines-none");
    assert_eq!(texts(&seen(&bench, Viewpoint::Front, None)), ["90.0000°"], "a distance goes with the lines");
    bench.run("faces-real");
    assert!(seen(&bench, Viewpoint::Front, None).is_empty());
}

/// proves: RND-024 RND-073
#[test]
fn the_origin_and_the_pointer_have_lines() {
    let mut bench = Bench::new("");
    assert!(seen(&bench, Viewpoint::Front, Some([10.0, 20.0])).is_empty());
    bench.run("show-origin");
    let ends: Vec<_> = lines(&seen(&bench, Viewpoint::Top, None)).into_iter().map(|(points, _)| points).collect();
    assert_eq!(ends, [[[0.0, 150.0], [400.0, 150.0]], [[200.0, 0.0], [200.0, 300.0]]]);
    bench.run("show-origin");
    bench.viewing.adding = Some(Adding::new(Addition::Shape(ldraw::ShapeKind::Line)));
    let cross = lines(&seen(&bench, Viewpoint::Front, Some([100.0, 120.0])));
    let level = (vec![[50.0, 120.0], [150.0, 120.0]], Role::Axis(0));
    assert_eq!(cross, [level, (vec![[100.0, 70.0], [100.0, 170.0]], Role::Axis(2))]);
    assert!(seen(&bench, Viewpoint::Front, None).is_empty(), "only where the pointer is");
}

/// proves: RND-038 RND-039 RND-040 GEB-139
#[test]
fn small_axes_have_letters_and_a_place() {
    let mut bench = Bench::new("");
    let origin = |sketches: &[Sketch]| lines(sketches)[0].0[0];
    bench.run("show-axes");
    let front = seen(&bench, Viewpoint::Front, None);
    let mut letters = words(&front);
    letters.sort_by(|a, b| a.0.cmp(b.0));
    let [x, y] = origin(&front);
    assert!(x > 300.0 && y > 200.0, "in the corner on the right below");
    assert!(matches!(letters[..], [("X", right), ("Y", down)] if right[0] > x && down[1] > y), "{letters:?}");
    assert_eq!(texts(&seen(&bench, bench_corner(), None)).len(), 3);
    bench.run("show-axes-in-middle");
    assert_eq!(origin(&seen(&bench, Viewpoint::Front, None)), [200.0, 150.0]);
    bench.run("show-axis-letters");
    let plain = seen(&bench, bench_corner(), None);
    assert!(texts(&plain).is_empty() && lines(&plain).len() == 3);
}

fn bench_corner() -> Viewpoint {
    Viewpoint::FrontTopRight
}

/// proves: RND-037
#[test]
fn rulers_tell_places_in_the_chosen_unit() {
    let mut bench = Bench::new("");
    bench.run("show-rulers");
    let across = |sketches: &[Sketch], text: &str| {
        words(sketches).into_iter().find_map(|(words, [x, _])| (words == text).then_some(x)).unwrap()
    };
    let sketches = seen(&bench, Viewpoint::Front, Some([100.0, 120.0]));
    // Two pixels for one unit, so that 100 of them are at a distance of 200.
    let numbers = texts(&sketches);
    assert!(numbers.contains(&"LDU") && numbers.contains(&"0.00") && numbers.contains(&"50.00"), "{numbers:?}");
    let [zero, fifty] = ["0.00", "50.00"].map(|text| across(&sketches, text));
    // The numbers stand beside their ticks, and 50.00 is a digit longer.
    assert_eq!(fifty - zero, 103.0);
    let ticks = &lines(&sketches)[0].0;
    assert!(ticks.contains(&[200.0, 0.0]) && ticks.contains(&[300.0, 5.0]), "the origin has the longest one");
    let marks: Vec<_> = sketches.iter().filter(|sketch| matches!(sketch.form, Form::Area(_))).collect();
    assert_eq!(marks.len(), 2, "one for the pointer at each scale");
    assert!(matches!(&marks[0].form, Form::Area(corners) if corners[1] == [100.0, 16.0]));
    let from_behind = seen(&bench, Viewpoint::Back, None);
    assert!(across(&from_behind, "50.00") < 200.0, "x goes to the left there");

    bench.viewing.unit = Unit::Millimetres;
    assert!(texts(&seen(&bench, Viewpoint::Front, None)).contains(&"mm"));
    let slanted = Frame { camera: Camera::turned(20.0, 10.0), area: AREA };
    let marks = bench.viewing.letters(&bench.editor, 0, slanted, Some([100.0, 120.0]));
    assert!(marks.len() == 2 && words(&marks).is_empty(), "elsewhere only the pointer has marks");
}

/// proves: RND-041 GEB-139
#[test]
fn a_view_along_an_axis_has_a_name() {
    // The page writes it on the button that chooses the direction.
    let names =
        [Viewpoint::Front, Viewpoint::Back, Viewpoint::Top, Viewpoint::Bottom, Viewpoint::Left, Viewpoint::Right]
            .map(|viewpoint| Viewpoint::of(&viewpoint.camera(3.0)).unwrap().name());
    assert_eq!(names, ["Front", "Back", "Top", "Bottom", "Left", "Right"]);
    assert_eq!(Viewpoint::of(&Camera::turned(20.0, 10.0)), None);
}

/// proves: RND-086
#[test]
fn views_of_the_part_that_is_worked_on_have_a_frame() {
    let mut bench = Bench::new("");
    let border = |bench: &Bench, eye: usize| {
        let sketches = bench.viewing.letters(&bench.editor, eye, frame(Viewpoint::Front), None);
        lines(&sketches).first().map(|(points, role)| (points.len(), *role))
    };
    assert_eq!(border(&bench, 0), None, "a single view needs none");
    bench.viewing.arrange(ViewCount::Two);
    bench.viewing.active = 1;
    bench.viewing.follow(&bench.editor);
    assert_eq!([0, 1].map(|eye| border(&bench, eye)), [Some((5, Role::Quiet)), Some((5, Role::Held))]);

    let official = Some(FileKey::new(Layer::Official, "parts/b.dat"));
    let first = bench.editor.part().unwrap().id();
    let second = bench.editor.open("b.dat", official, Document::parse(""));
    bench.viewing.eyes.iter_mut().zip([first, second]).for_each(|(eye, part)| eye.part = Some(part));
    assert_eq!(
        [0, 1].map(|eye| border(&bench, eye)),
        [None, Some((5, Role::Ink))],
        "one that can't be saved is told apart"
    );
}
