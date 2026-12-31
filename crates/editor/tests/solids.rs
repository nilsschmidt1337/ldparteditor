//! What views show that no line of the part has: solid bodies, and round shapes with finer curves.
#![allow(clippy::unwrap_used, reason = "a test may stop")]

mod common;

use common::{Bench, Table, at};
use editor::{Aim, Stages};
use ldraw::primitive::{Form, Primitive, Quality};
use mesh::Placement;
use tools::Tool;
use viewport::Camera;

/// Two boxes with a gap between them become one body, seen from the front.
const BOXES: &str = "0 !LPE CSG_CUBOID left 4 -20 0 0 10 0 0 0 10 0 0 0 10
0 !LPE CSG_CUBOID right 16 20 0 0 10 0 0 0 10 0 0 0 10
0 !LPE CSG_UNION left right both
0 !LPE CSG_TRANSFORM both copy 16 0 0 100 1 0 0 0 1 0 0 0 1
0 !LPE CSG_COMPILE both";

fn faces(bench: &Bench) -> usize {
    let mut stages = Stages::default();
    stages.refresh(&bench.editor, &bench.viewing);
    let stage = stages.get(bench.editor.part().unwrap().id()).unwrap();
    stage.scene().instances.iter().map(|instance| instance.model.faces.len()).sum()
}

/// proves: GEB-098
#[test]
fn a_click_selects_the_body_that_a_surface_comes_from() {
    let mut table = Table::new(Bench::new(BOXES));
    table.bench.viewing.eye_mut().camera = Camera { scale: 15.0, ..Camera::turned(0.0, 0.0) };
    table.click([-20.0, 0.0]);
    assert!(table.bench.selected().is_empty(), "surfaces of bodies aren't lines of the part");
    table.bench.viewing.aim = Aim::Subparts;
    table.click([-20.0, 0.0]);
    assert_eq!(table.bench.selected(), [0]);
    table.held.control = true;
    table.click([20.0, 0.0]);
    assert_eq!(table.bench.selected(), [0, 1]);
    table.held.control = false;
    table.click([0.0, 0.0]);
    assert!(table.bench.selected().is_empty(), "there is nothing between the boxes");
}

/// proves: GEB-100
#[test]
fn a_selected_body_becomes_triangles_alone() {
    let mut bench =
        Bench::new(&format!("{BOXES}\n0 !LPE CSG_CUBOID other 4 0 50 0 1 0 0 0 1 0 0 0 1\n0 !LPE CSG_COMPILE other"));
    let setup = || [("bodies".to_owned(), "selected".to_owned())].into();
    let combine = Tool::named("combine-solids").unwrap();
    bench.select(&[1]);
    bench.editor.apply_now(combine, setup()).unwrap();
    assert!(bench.text().contains("0 // Inlined: 0 !LPE CSG_COMPILE both"));
    assert!(bench.text().ends_with("\n0 !LPE CSG_COMPILE other"));
}

/// proves: GEB-099
#[test]
fn bodies_get_colours_like_everything_else() {
    let mut bench = Bench::new(BOXES);
    bench.select(&[0, 3]);
    bench.editor.apply_now(Tool::named("colour").unwrap(), [("colour".to_owned(), "14".to_owned())].into()).unwrap();
    assert!(bench.text().starts_with("0 !LPE CSG_CUBOID left 14 -20 0 0 10 "));
    assert!(bench.text().contains("0 !LPE CSG_TRANSFORM both copy 14 0 0 100 "));
}

/// Copies go along with the body they are made of.
#[test]
fn everything_is_all_but_the_copies() {
    let mut bench = Bench::new(BOXES);
    bench.run("select-all");
    assert_eq!(bench.selected(), [0, 1]);
    bench.select(&[3]);
    bench.run("select-same-colour");
    assert_eq!(bench.selected(), [1]);
}

#[test]
fn hidden_bodies_are_not_seen() {
    let mut bench = Bench::new(BOXES);
    assert_eq!(faces(&bench), 24);
    bench.select(&[0]);
    bench.run("hide");
    assert_eq!(faces(&bench), 12);
}

#[test]
fn subparts_show_their_bodies() {
    let bench = Bench::new("1 16 0 0 0 1 0 0 0 1 0 0 0 1 boxes.dat").with_file("boxes.dat", BOXES);
    assert_eq!(faces(&bench), 24);
}

/// proves: GEB-091
#[test]
fn round_bodies_are_simpler_while_they_move() {
    let mut bench = Bench::new(
        "0 !LPE CSG_QUALITY 48\n0 !LPE CSG_CYLINDER tube 16 0 0 0 1 0 0 0 1 0 0 0 1\n0 !LPE CSG_COMPILE tube",
    );
    let full = faces(&bench);
    bench.select(&[1]);
    bench.editor.grab(&bench.viewing).unwrap();
    bench.editor.drag(&Placement { offset: at(5, 0, 0), ..Placement::IDENTITY }).unwrap();
    assert!(faces(&bench) < full / 3);
    bench.editor.release();
    assert_eq!(faces(&bench), full);
    assert!(bench.text().contains("tube 16 5 0 0 "));
}

/// proves: GEB-134
#[test]
fn round_shapes_can_look_finer_than_they_are() {
    let disc = |edges| Primitive::new(Form::Disc, edges, edges, false).unwrap();
    // The disc faces the viewer.
    let bench = Bench::new("1 4 0 0 0 10 0 0 0 0 10 0 1 0 4-4disc.dat\n1 4 90 0 0 10 0 0 0 0 10 0 1 0 8\\4-4disc.dat");
    let mut bench =
        bench.with_file("4-4disc.dat", &disc(16).file(None)).with_file("8/4-4disc.dat", &disc(8).file(None));
    let text = bench.text();
    assert_eq!(faces(&bench), 16 + 8);
    bench.run("show-finer");
    assert_eq!(faces(&bench), 56 + 8, "what is coarse on purpose stays coarse");
    bench.viewing.quality = Quality::new(80);
    assert_eq!(faces(&bench), 80 + 8);

    // Whatever is taken is a shape that the file has.
    let mut table = Table::new(bench);
    table.bench.viewing.eye_mut().camera = Camera { scale: 100.0, ..Camera::turned(0.0, 0.0) };
    table.bench.viewing.aim = Aim::Faces;
    let mut taken = std::collections::BTreeSet::new();
    for step in 0..80 {
        let angle = (f64::from(step) + 0.5).to_radians() * 360.0 / 80.0;
        table.click([9.0 * angle.cos(), 9.0 * angle.sin()]);
        let selection = table.bench.editor.part().unwrap().selection().clone();
        assert_eq!((selection.lines.len(), selection.inside.len()), (0, 1), "{step}");
        taken.extend(selection.inside.into_iter().map(|(_, place)| place));
    }
    assert_eq!(taken, (0..16).collect());
    assert_eq!(table.bench.text(), text);
}
