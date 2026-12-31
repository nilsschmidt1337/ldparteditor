//! What the original can't be asked for, because it depends on its windows or on chance, and what only we do.
#![allow(clippy::unwrap_used, reason = "a test may stop")]

mod common;

use common::{change, run_on};
use ldraw::{Document, Library, Palette};
use tools::{Refusal, Selection};

/// proves: INT-209
#[test]
fn snaps_to_the_grid() {
    let part = "2 24 .74 -.75 1.3 .76 2.25 -1.4";
    let (text, _) = change("snap-to-grid", part, &[("size", ".5"), ("axes", "XY")]).unwrap();
    // A point in the middle goes towards 0.
    assert_eq!(text, "2 24 .5 -.5 1.3 1 2 -1.4");
}

/// proves: INT-147 DLG-098
#[test]
fn puts_points_onto_a_line() {
    let line = ("onto", "0 0 0 10 20 5");
    let (text, _) = change("set-coordinates", "2 24 5 1 1 2 3 3", &[line, ("axes", "YZ")]).unwrap();
    assert_eq!(text, "2 24 5 10 2.5 2 4 1", "the coordinate that stays says where on the line");
    let (text, _) = change("set-coordinates", "2 24 5 1 1 2 3 3", &[line, ("axes", "Z")]).unwrap();
    assert_eq!(text, "2 24 5 1 2.5 2 3 1");
    let turned = ("frame", "1 0 0 0 1 0 -1 0 0 0 0 1");
    let (text, _) = change("set-coordinates", "2 24 5 1 1 2 3 3", &[line, turned, ("axes", "XZ")]).unwrap();
    assert_eq!(text, "2 24 5 10 2.5 2 4 1", "X of the handle is what the part calls Y");
    let flat = ("onto", "0 0 0 0 1 0");
    let refusal = change("set-coordinates", "2 24 5 1 1 2 3 3", &[flat, ("axes", "Y")]).unwrap_err();
    assert!(matches!(refusal, Refusal::Impossible(_)));
}

/// proves: GEB-046
#[test]
fn colours_are_random_but_repeat() {
    let part = "3 16 0 0 0 1 0 0 0 1 0\n3 16 0 0 0 1 0 0 0 0 1\n2 24 0 0 0 1 0 0";
    let coloured = |variation| change("random-colours", part, &[("variation", variation)]).unwrap().0;
    let first = coloured("1");
    let mut colours: Vec<&str> = first.lines().filter_map(|line| line.split(' ').nth(1)).collect();
    assert!(colours.iter().all(|colour| colour.starts_with("0x2")));
    colours.sort_unstable();
    colours.dedup();
    assert_eq!(colours.len(), 3);
    assert_eq!(first, coloured("1"));
    assert_ne!(first, coloured("2"));
}

/// proves: DLG-111a
#[test]
fn slanting_needs_two_axes() {
    let given = [("x", "0 0 0 2 0 0"), ("y", "0 0 0 0 4 0")];
    let (_, output) = change("slanted-matrix", "", &given).unwrap();
    assert_eq!(output.text.as_deref(), Some("1 16 1 2 0 1 0 0 0 2 0 0 0 1 "));
    // Empty fields are how axes are forgotten.
    let without = [given[0], ("y", "")];
    assert!(matches!(change("slanted-matrix", "", &without), Err(Refusal::NeedsSelection(_))));
}

/// proves: GEA-170 GEB-051
#[test]
fn a_subfile_never_becomes_flat() {
    let small = "1 16 7.6 0 0 .4 0 0 0 .4 0 0 0 .4 3001.dat";
    let (text, _) = change("round", small, &[("coordinates", "0"), ("matrices", "0")]).unwrap();
    assert_eq!(text, small.replace("7.6", "8"));
    let whole = "1 16 100 0 0 1 0 0 0 1 0 0 0 1 3001.dat";
    let (text, _) = change("scale", whole, &[("by", ".009 .009 .009")]).unwrap();
    assert_eq!(text, whole.replace("100", ".9"));
}

/// proves: GEA-175 INT-195 GEB-049
#[test]
fn textured_lines_are_handled_like_others() {
    let place = "1 0 0 0 1 0 0 0 1 a.dat";
    let part = format!("3 16 0 0 0 1 0 0 0 1 0\n0 !: 3 16 5 0 0 6 0 0 5 1 0\n0 !: 1 16 9 0 0 {place}");
    let flipped = change("flip", &part, &[]).unwrap().0;
    assert_eq!(flipped, format!("3 16 1 0 0 0 0 0 0 1 0\n0 !: 3 16 6 0 0 5 0 0 5 1 0\n0 !: 1 16 9 0 0 {place}"));
    let (_, output) = change("flip", "3 16 0 0 0 1 0 0 0 1 0\n0 !LPE VERTEX 5 5 5", &[]).unwrap();
    assert_eq!(output.counts[0].number, 1, "a point has no other side");
    let aligned = change("align", &part, &[]).unwrap().0;
    assert_eq!(aligned.lines().nth(1), Some("0 !: 3 16 0 0 0 1 0 0 0 1 0"));
    let moved = change("move", &part, &[("by", "0 2 0")]).unwrap().0;
    assert_eq!(moved.lines().nth(2), Some(&*format!("0 !: 1 16 9 2 0 {place}")));
}

/// proves: INT-208
#[test]
fn gaps_are_equal_even_if_one_thing_reaches_beyond_the_last() {
    let part = "2 24 0 0 0 1 0 0\n2 24 2 0 0 100 0 0\n2 24 3 0 0 4 0 0";
    let (text, _) = change("space-evenly", part, &[]).unwrap();
    assert_eq!(text, "2 24 0 0 0 1 0 0\n2 24 -47 0 0 51 0 0\n2 24 3 0 0 4 0 0");
}

/// proves: INT-208
#[test]
fn the_outer_two_stay_however_the_distance_is_divided() {
    for count in 3..60 {
        let places = (1..count).map(|x| x.to_string()).chain(["100".to_owned()]);
        let part = places.map(|x| format!("2 24 {x} 0 0 {x} 1 0")).collect::<Vec<_>>().join("\n");
        let (text, _) = change("space-evenly", &part, &[("spacing", "left")]).unwrap();
        assert_eq!((text.lines().next(), text.lines().last()), (part.lines().next(), part.lines().last()), "{count}");
    }
}

/// proves: INT-195
#[test]
fn what_lining_up_makes_flat_goes_and_is_told() {
    let part = Document::parse("2 24 0 0 0 0 0 1\n2 24 10 0 0 10 0 1\n4 16 0 0 0 0 0 1 10 0 1 10 0 0");
    let selection = Selection::of_lines(part.lines().take(2).map(|line| line.id()));
    let setup = [("neighbours".to_owned(), "true".to_owned())].into();
    let around = (&Library::default(), &Palette::default());
    let output = run_on(&part, "align", (&selection, &Selection::default()), around, &setup).unwrap();
    let text = part.apply(&output.edit).unwrap().document.text();
    assert_eq!(text, "2 24 0 0 0 0 0 1\n2 24 0 0 0 0 0 1");
    let told: Vec<_> = output.counts.iter().map(ToString::to_string).collect();
    assert_eq!(told, ["1 moved thing", "1 shape without size removed"]);
}

/// proves: GEB-049
#[test]
fn there_can_only_be_so_many_copies() {
    let part = "2 24 0 0 0 1 0 0\n".repeat(1000);
    let refusal = change("move", &part, &[("by", "1 0 0"), ("copy", "true"), ("times", "1000")]);
    assert!(matches!(refusal, Err(Refusal::Impossible(_))));
}
