//! Copying, pasting and deleting, as with the usual keys.
#![allow(clippy::unwrap_used, reason = "a test may stop")]

mod common;

use common::{Bench, at};
use editor::{Handling, Problem, Request, Settings};
use mesh::{Matrix, Placement};
use tools::{Clip, Refusal, Selection, Unusable};

const TEXT: &str =
    "0 title\n0 BFC INVERTNEXT\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 box.dat\n2 24 0 0 0 10 0 0\n3 16 0 0 0 10 0 0 0 10 0";

fn bench(text: &str) -> Bench {
    Bench::new(text).with_file("box.dat", "0 BFC CERTIFY CCW\n4 16 0 0 0 5 0 0 5 5 0 0 5 0\n2 24 0 0 0 5 0 0")
}

/// proves: GEB-054 GEB-057
#[test]
fn what_is_copied_can_be_pasted_as_often_as_wanted() {
    let mut bench = bench(TEXT);
    bench.select(&[2, 3]);
    assert_eq!(bench.press("Ctrl+C"), "copy");
    let copied = "0 BFC INVERTNEXT\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 box.dat\n2 24 0 0 0 10 0 0";
    assert_eq!(bench.run("copy").request, Some(Request::Copy(format!("{copied}\n"))));
    bench.viewing.handling.takes_neighbours = true;
    bench.press("Ctrl+V");
    assert_eq!(bench.text(), format!("{TEXT}\n{copied}"));
    assert_eq!(
        (bench.selected(), bench.viewing.handling.takes_neighbours),
        (vec![6, 7], false),
        "they can be pulled off"
    );
    bench.run("undo");
    assert_eq!(bench.text(), TEXT);
    bench.editor.pasted_is_free = false;
    bench.viewing.handling.takes_neighbours = true;
    bench.viewing.kinds.lines = false;
    bench.press("Ctrl+V");
    assert!(bench.viewing.handling.takes_neighbours);
    assert_eq!(bench.text().lines().count(), 7, "kinds that can't be selected are left out");
    bench.run("undo");
    bench.select(&[4]);
    bench.run("copy");
    bench.viewing.kinds.triangles = false;
    assert_eq!(bench.editor.run(&mut bench.viewing, "paste"), Err(Problem::NothingCopied));
    bench.run("select-nothing");
    assert_eq!(bench.run("copy").request, None);
    assert_eq!(bench.editor.run(&mut bench.viewing, "paste"), Err(Problem::NothingCopied));
}

#[test]
fn a_duplicate_lies_on_top_and_leaves_what_was_copied() {
    let mut bench = bench(TEXT);
    bench.select(&[4]);
    bench.run("copy");
    bench.select(&[3]);
    bench.run("duplicate");
    assert_eq!(bench.text(), format!("{TEXT}\n2 24 0 0 0 10 0 0"));
    assert_eq!(bench.selected(), [5]);
    bench.run("paste");
    assert_eq!(bench.text().lines().last(), TEXT.lines().last());
}

/// proves: GEB-054
#[test]
fn shapes_count_if_all_their_points_do_and_subparts_give_theirs() {
    let mut bench = bench(TEXT);
    let box_ = bench.line(2);
    let selection = Selection { inside: [(box_, 0)].into(), ..Selection::default() };
    bench.editor.select(selection).unwrap();
    assert_eq!(bench.run("copy").request, Some(Request::Copy("4 16 0 0 0 0 5 0 5 5 0 5 0 0\n".into())));
    bench.select_points(&[at(0, 0, 0), at(10, 0, 0), at(7, 7, 7)]);
    let text = "2 24 0 0 0 10 0 0\n0 !LPE VERTEX 7 7 7\n";
    assert_eq!(bench.run("copy").request, Some(Request::Copy(text.into())));
}

#[test]
fn what_cannot_be_deleted_or_moved_says_why() {
    let mut bench = bench(TEXT);
    let selection = Selection { inside: [(bench.line(2), 0)].into(), ..Selection::default() };
    bench.editor.select(selection).unwrap();
    for command in ["delete", "cut", "move-now"] {
        let refused = bench.editor.run(&mut bench.viewing, command);
        assert_eq!(refused, Err(Refusal::InSubpart.into()), "{command}");
    }
    bench.run("subdivide");
    bench.editor.answer(bench.editor.job().unwrap().run(&|_| {})).unwrap();
    let told = bench.editor.part().unwrap().told().unwrap();
    assert_eq!(told.sentence, "This belongs to a subpart. Open the subpart to change it.");
    bench.select_points(&[at(7, 7, 7)]);
    assert_eq!(bench.editor.run(&mut bench.viewing, "delete"), Err(Problem::OnlyPoints));
    assert_eq!(bench.text(), TEXT);
}

/// proves: GEB-055
#[test]
fn measures_tell_other_programs_what_they_show() {
    let mut bench = Bench::new("0 !LPE DISTANCE 24 1 2 3 1 5 7\n0 !LPE PROTRACTOR 24 0 0 0 1 0 0 0 2 0");
    bench.select(&[0, 1]);
    let turned = mesh::Matrix::from_columns([at(0, 1, 0), at(-1, 0, 0), at(0, 0, 1)]);
    bench.editor.set_pivot(Some(Placement { matrix: turned, offset: at(0, 0, 0) })).unwrap();
    let notes = |bench: &mut Bench| {
        let Some(Request::Copy(text)) = bench.run("copy").request else { panic!("a text") };
        text.lines().filter(|line| line.starts_with("0 //~")).map(str::to_owned).collect::<Vec<_>>()
    };
    let angle = "0 //~  ANGLE: 90 LENGTH: 2";
    assert_eq!(notes(&mut bench), ["0 //~  DIST: 5 DX: -3 DY: 0 DZ: -4", angle], "along the handles");
    bench.run("global-axes");
    assert_eq!(notes(&mut bench), ["0 //~  DIST: 5 DX: 0 DY: -3 DZ: -4", angle]);
    let Some(Request::Copy(text)) = bench.run("copy").request else { panic!("a text") };
    let clip = Clip::read(&text).unwrap();
    bench.editor.paste(&clip, &mut bench.viewing).unwrap();
    assert_eq!(bench.text().lines().count(), 4, "the notes don't come back");
}

/// proves: GEA-197 WRK-114
#[test]
fn a_single_point_is_copied_as_coordinates() {
    let mut bench = Bench::new(TEXT);
    bench.select_points(&[at(10, 0, 0)]);
    bench.run("copy");
    let point = bench.editor.clip().point();
    assert_eq!(point, Some(at(10, 0, 0)));
    bench.select_points(&[at(0, 10, 0)]);
    bench.editor.move_point(point.unwrap()).unwrap();
    assert!(bench.text().contains("3 16"), "the triangle stays, even if two of its points are at one place");
    bench.run("undo");
    bench.select(&[3]);
    bench.run("copy");
    assert_eq!(bench.editor.clip().point(), None);
    assert_eq!(Clip::read("0 !LPE VERTEX 1 2 3\n").unwrap().point(), Some(at(1, 2, 3)));
}

/// proves: GEA-064 GEA-064a GEA-074
#[test]
fn deleting_and_cutting_take_the_same() {
    for id in ["delete", "cut"] {
        let mut bench = bench(TEXT);
        bench.select(&[2]);
        bench.run(id);
        assert_eq!(bench.text(), "0 title\n2 24 0 0 0 10 0 0\n3 16 0 0 0 10 0 0 0 10 0", "with the line before it");
        bench.run("undo");
        bench.select_points(&[at(0, 0, 0), at(10, 0, 0)]);
        bench.run(id);
        assert!(!bench.text().contains("2 24") && bench.text().contains("3 16"), "a shape with all its points");
        bench.run("undo");
        bench.select_points(&[at(0, 10, 0)]);
        bench.viewing.handling.takes_neighbours = true;
        bench.run(id);
        assert!(bench.text().contains("2 24") && !bench.text().contains("3 16"), "one point is enough for neighbours");
    }
    let far = "0 BFC INVERTNEXT\n2 24 0 0 0 1 0 0\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 box.dat";
    let mut bench = Bench::new(far);
    bench.select(&[2]);
    bench.press("Delete");
    assert_eq!(bench.text(), "0 BFC INVERTNEXT\n2 24 0 0 0 1 0 0", "a line that belongs to nothing stays");
    let mut bench = Bench::new("0 title\n0 !LPE PNG 0 0 0 0 0 0 1 1 a.png");
    bench.select(&[1]);
    bench.press("Delete");
    assert_eq!(bench.text(), "0 title", "a background picture too");
    let next = "0 !TEXMAP NEXT PLANAR 0 0 0 1 0 0 0 1 0 a.png";
    let mut bench = Bench::new(&format!("{next}\n3 16 0 0 0 9 0 0 0 9 0\n3 16 0 0 0 9 0 0 0 0 9"));
    bench.select(&[1]);
    let Some(Request::Copy(text)) = bench.run("copy").request else { panic!("nothing was copied") };
    assert!(text.starts_with(next), "it has the picture everywhere");
    bench.press("Delete");
    assert_eq!(bench.text(), "3 16 0 0 0 9 0 0 0 0 9", "the next one doesn't get its picture");
    let file = "1 16 0 0 0 1 0 0 0 1 0 0 0 1 box.dat";
    let mut bench = Bench::new(&format!("0 BFC INVERTNEXT\n\n{file}\n{file}"));
    bench.select(&[2]);
    bench.press("Delete");
    assert_eq!(bench.text().trim_start(), file, "across an empty line, so that the next file isn't turned");
}

/// proves: GEB-054 GEB-057
#[test]
fn copies_say_the_same_in_another_part() {
    let front = "3 16 0 0 0 0 10 0 10 0 0";
    let back = "3 16 0 10 0 0 0 0 10 0 0";
    let copy = |from: &str, line: usize| {
        let mut bench = bench(from);
        bench.select(&[line]);
        bench.run("copy");
        bench
    };
    let paste = |bench: &mut Bench, into: &str| {
        let clip = bench.editor.clip().clone();
        let mut other = Bench::new(into);
        other.editor.paste(&clip, &mut other.viewing).unwrap();
        other.text().lines().last().unwrap().to_owned()
    };
    let mut clockwise = copy(&format!("0 BFC CERTIFY CW\n{front}"), 1);
    assert_eq!(paste(&mut clockwise, "0 BFC CERTIFY CCW"), back, "its front stays the front");
    assert_eq!(paste(&mut clockwise, "0 BFC CERTIFY CW"), front);
    let mut named = copy("0 !LPE CONST a = 5\n2 24 a 0 0 9 0 0", 1);
    assert_eq!(paste(&mut named, ""), "2 24 5 0 0 9 0 0", "a name means nothing there");
    let mut inverted = Bench::new(TEXT);
    inverted.select(&[1, 2]);
    assert!(
        matches!(inverted.run("copy").request, Some(Request::Copy(text)) if text.matches("INVERTNEXT").count() == 1)
    );
}

#[test]
fn only_lines_of_parts_can_be_pasted() {
    assert!(Clip::read("0 a note\n\n2 24 0 0 0 1 0 0\n").is_ok());
    for (text, wrong) in [
        ("Try this:\n2 24 0 0 0 1 0 0", Unusable::Line(1)),
        ("0 //~ a note about a measure\n2 24 0 0 0 1 0 0\n4 16 nonsense", Unusable::Line(3)),
        ("4 16 nonsense", Unusable::Line(1)),
        ("0 only a note", Unusable::Foreign),
        ("Some text", Unusable::Foreign),
        ("7 apples", Unusable::Foreign),
        ("", Unusable::Foreign),
    ] {
        assert_eq!(Clip::read(text).map(|clip| clip.text(&Matrix::IDENTITY)), Err(wrong), "{text}");
    }
}

/// proves: GEA-074 INT-191a GEB-061
#[test]
fn neighbours_follow_or_stay() {
    let mut bench = Bench::new(TEXT);
    let usual = Settings::default().viewing.handling;
    assert!(!usual.takes_neighbours);
    let chosen = Handling { takes_neighbours: true, ..usual };
    let stored = serde_json::to_string(&chosen).unwrap();
    assert_eq!(serde_json::from_str::<Handling>(&stored).unwrap(), chosen, "it is still so the next time");
    bench.select(&[3]);
    let by = Placement::at(at(0, 0, 1));
    bench.press("B");
    assert_eq!(bench.is_on("move-neighbours"), Some(true));
    bench.editor.transform(&by, &bench.viewing).unwrap();
    assert!(bench.text().ends_with("2 24 0 0 1 10 0 1\n3 16 0 0 1 10 0 1 0 10 0"), "{}", bench.text());
    bench.run("undo");
    bench.press("B");
    bench.editor.transform(&by, &bench.viewing).unwrap();
    assert!(bench.text().ends_with("2 24 0 0 1 10 0 1\n3 16 0 0 0 10 0 0 0 10 0"), "{}", bench.text());
    bench.run("undo");
    bench.press("B");
    bench.editor.transform_copy(&by, &mut bench.viewing).unwrap();
    assert_eq!(bench.text(), format!("{TEXT}\n2 24 0 0 1 10 0 1"), "copies come off");
}
