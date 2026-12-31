//! Changing the numbers of one line, as the panel for what is selected does it.
#![allow(clippy::unwrap_used, reason = "a test may stop")]

mod common;

use common::{Bench, at, number};
use editor::{Problem, Step};
use mesh::{Matrix, Placement, Vector};

const NEIGHBOURS: &str = "4 16 0 0 0 10 0 0 10 10 0 0 10 0\n2 24 10 10 0 20 10 0\n5 24 0 0 0 1 0 0 10 10 0 5 5 0";

/// proves: GEA-070 GEA-070b
#[test]
fn a_point_moves_alone_or_with_everything_that_uses_it() {
    let mut bench = Bench::new(NEIGHBOURS);
    let quad = bench.line(0);
    bench.editor.set_point(&bench.viewing, quad, 2, at(11, 10, 0), Step::New).unwrap();
    assert_eq!(bench.text(), NEIGHBOURS.replacen("10 0 0 10 10 0 0", "10 0 0 11 10 0 0", 1));
    bench.run("undo");
    bench.viewing.handling.takes_neighbours = true;
    bench.select_points(&[at(10, 10, 0)]);
    bench.editor.set_point(&bench.viewing, quad, 2, at(11, 10, 0), Step::New).unwrap();
    bench.editor.set_point(&bench.viewing, quad, 2, at(12, 10, 0), Step::Same).unwrap();
    assert_eq!(bench.text(), NEIGHBOURS.replace("10 10 0", "12 10 0"));
    assert_eq!(bench.editor.part().unwrap().selection().points.values().collect::<Vec<_>>(), [&at(12, 10, 0)]);
    bench.run("undo");
    assert_eq!(bench.text(), NEIGHBOURS, "dragging a number is one step");
    // On the way to another place it can be on a neighbour, which must not lose anything by that.
    bench.editor.set_point(&bench.viewing, quad, 2, at(10, 0, 0), Step::New).unwrap();
    bench.editor.set_point(&bench.viewing, quad, 2, at(10, 5, 0), Step::Same).unwrap();
    assert!(bench.text().starts_with("4 16 0 0 0 10 5 0 10 5 0 0 10 0"), "{}", bench.text());
}

#[test]
fn a_number_that_stays_the_same_is_no_step() {
    let mut bench = Bench::new(NEIGHBOURS);
    let quad = bench.line(0);
    bench.editor.set_point(&bench.viewing, quad, 2, at(11, 10, 0), Step::New).unwrap();
    bench.editor.set_point(&bench.viewing, quad, 2, at(11, 10, 0), Step::New).unwrap();
    bench.run("undo");
    assert_eq!(bench.text(), NEIGHBOURS);
}

/// proves: GEA-070
#[test]
fn a_single_point_goes_exactly_where_it_is_told_to() {
    let mut bench = Bench::new("2 24 1.00000001 0 0 3 3 0\n3 16 1.00000001 0 0 7 0 0 7 7 0\n2 24 7 7 0 9 9 0");
    bench.select_points(&[Vector([number("1.00000001"), number("0"), number("0")])]);
    bench.editor.move_point(at(5, 0, 0)).unwrap();
    assert_eq!(bench.text(), "2 24 5 0 0 3 3 0\n3 16 5 0 0 7 0 0 7 7 0\n2 24 7 7 0 9 9 0");
    bench.editor.move_point(at(7, 0, 0)).unwrap();
    assert_eq!(bench.text(), "2 24 7 0 0 3 3 0\n3 16 7 0 0 7 0 0 7 7 0\n2 24 7 7 0 9 9 0");
    bench.select(&[0]);
    assert_eq!(bench.editor.move_point(at(0, 0, 0)), Err(Problem::NothingSelected));
}

/// A surface that is only a line for a moment is there again when its point moves on.
#[test]
fn moving_a_point_keeps_every_shape() {
    let mut bench = Bench::new("4 4 -20 -20 0 20 -20 0 20 20 0 -20 20 0\n4 4 0 0 0 20 0 0 40 0 0 40 40 0");
    bench.select_points(&[at(-20, 20, 0)]);
    for to in [at(0, 0, 0), at(20, 20, 0), at(-20, 20, 0)] {
        bench.editor.move_point(to).unwrap();
        assert_eq!(bench.text().matches("4 4").count(), 2, "{}", bench.text());
        bench.run("undo");
    }
}

/// Joining is meant to last, so nothing broken stays.
#[test]
fn joining_two_points_leaves_whole_shapes() {
    let mut bench = Bench::new("4 4 -20 -20 0 20 -20 0 20 20 0 -20 20 0\n2 24 20 20 0 -20 20 0");
    bench.select_points(&[at(-20, 20, 0)]);
    bench.editor.join_point(at(20, 20, 0)).unwrap();
    assert_eq!(bench.text(), "3 4 -20 -20 0 20 -20 0 20 20 0");
    bench.run("undo");
    assert_eq!(bench.text().lines().count(), 2);
}

/// proves: GEA-070 GEA-070a
#[test]
fn a_subpart_gets_exactly_the_matrix_that_was_typed() {
    let text = "1 16 1 2 3 0 0 1 0 1 0 -1 0 0 stud.dat";
    let mut bench = Bench::new(text);
    let line = bench.line(0);
    let matrix = Matrix([at(0, 0, 1), at(0, 1, 0), at(-1, 0, 0)]);
    bench.editor.set_placement(line, &Placement { matrix, offset: at(5, 2, 3) }, Step::New).unwrap();
    assert_eq!(bench.text(), text.replacen("1 2 3", "5 2 3", 1), "rows stay rows");
    let flat = Placement { matrix: Matrix([Vector::ZERO; 3]), offset: at(5, 2, 3) };
    assert!(matches!(bench.editor.set_placement(line, &flat, Step::New), Err(Problem::Tool(_))));
}

/// proves: GEA-071 INT-094 INT-095
#[test]
fn lengths_and_angles_move_the_last_point() {
    let mut bench = Bench::new("0 !LPE DISTANCE 24 1 0 0 4 4 0\n0 !LPE PROTRACTOR 24 0 0 0 10 0 0 0 5 0");
    let [distance, angle] = [0, 1].map(|at| bench.line(at));
    bench.editor.set_length(&bench.viewing, distance, number("10"), Step::New).unwrap();
    bench.editor.set_length(&bench.viewing, angle, number("2"), Step::New).unwrap();
    assert_eq!(bench.text(), "0 !LPE DISTANCE 24 1 0 0 7 8 0\n0 !LPE PROTRACTOR 24 0 0 0 10 0 0 0 2 0");
    for exact in ["10.00001", "9.99999", "0.00000001"] {
        bench.editor.set_length(&bench.viewing, angle, number(exact), Step::New).unwrap();
        assert_eq!(bench.text().split(' ').rev().nth(1).map(number), Some(number(exact)), "as it was typed");
    }
    bench.editor.set_length(&bench.viewing, angle, number("10"), Step::New).unwrap();
    bench.editor.set_angle(&bench.viewing, angle, number("30"), false, Step::New).unwrap();
    assert!(
        bench.text().contains("0 0 0 10 0 0 8.660254037844386") && bench.text().ends_with(" 5 0"),
        "{}",
        bench.text()
    );
    bench.editor.set_angle(&bench.viewing, angle, number("90"), false, Step::New).unwrap();
    bench.editor.set_angle(&bench.viewing, angle, number("45"), true, Step::New).unwrap();
    assert!(bench.text().ends_with("0 0 0 10 0 0 5 5 0"), "the angle at the second point stays: {}", bench.text());
    for wrong in ["0", "180"] {
        assert!(bench.editor.set_angle(&bench.viewing, angle, number(wrong), false, Step::New).is_err());
    }
    assert!(bench.editor.set_length(&bench.viewing, distance, number("0"), Step::New).is_err());
}
