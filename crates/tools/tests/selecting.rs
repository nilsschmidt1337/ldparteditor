//! Selects like the original program, and compares what is selected afterwards.
#![allow(clippy::unwrap_used, reason = "a test may stop")]

use decimal::Decimal;
use ldraw::Document;
use oracle::selection::Case;
use tools::{Growth, Kinds, Reach, Selecting, Selection};

/// Fails if `select` answers something else than the original in one of the jobs of `original`.
fn compare(original: &str, select: impl Fn(&Selecting<'_>, &Case) -> Selection) {
    oracle::selection::compare(original, |_, case, library| {
        select(&Selecting::new(&case.document, None, library, &case.selection, &case.hidden), case)
    });
}

/// proves: GEA-020 GEA-021
#[test]
#[ignore = "needs oracle/setup"]
fn everything() {
    compare("select-all", |part, case| part.all(case.kinds, true));
    compare("select-shown", |part, case| part.all(case.kinds, false));
}

/// proves: GEA-023
#[test]
#[ignore = "needs oracle/setup"]
fn the_rest() {
    compare("select-inverse", |part, case| part.inverse(case.kinds));
}

/// proves: GEA-024 GEA-025
#[test]
#[ignore = "needs oracle/setup"]
fn same_colours() {
    compare("select-colours", |part, case| part.same_colours(case.kinds, true));
    compare("select-shown-colours", |part, case| part.same_colours(case.kinds, false));
}

/// proves: GEA-039
#[test]
#[ignore = "needs oracle/setup"]
fn points_without_shapes() {
    compare("select-isolated", |part, _| part.isolated());
}

/// proves: GEA-026 GEA-027 GEA-028 GEA-029 GEA-030 GEA-031 GEA-032 GEA-033 GEA-034 GEA-035 GEA-036 GEA-037
#[test]
#[ignore = "needs oracle/setup"]
fn what_belongs_together() {
    compare("select-grown", |part, case| part.grown(case.reach, case.kinds, &case.growth));
}

fn grown(text: &str, start: usize, reach: Reach, growth: &Growth) -> Vec<usize> {
    let document = Document::read(text.as_bytes());
    let mut selection = Selection::default();
    selection.lines.extend(document.line_at(start).map(|line| line.id()));
    let library = ldraw::Library::default();
    let part = Selecting::new(&document, None, &library, &selection, &Selection::default());
    let result = part.grown(reach, Kinds::ALL, growth);
    result.lines.iter().filter_map(|line| document.position(*line)).collect()
}

/// The original takes everything then.
#[test]
fn without_a_surface_there_is_no_direction() {
    let growth = Growth { same_direction: true, ..Growth::default() };
    let none = grown("3 1 0 0 0 1 0 0 0 1 0\n2 1 0 0 0 1 0 0", 1, Reach::Alike, &growth);
    assert_eq!(none, Vec::<usize>::new());
}

/// The original never takes surfaces with four corners, and goes on to others in an order that is left to chance.
#[test]
fn a_direction_leads_over_surfaces_with_four_corners() {
    let growth = Growth { same_direction: true, angle: Decimal::new(10, 0), ..Growth::default() };
    let text = "4 1 0 0 0 1 0 0 1 1 0 0 1 0\n4 1 1 0 0 2 0 0 2 1 0 1 1 0\n4 1 2 0 0 3 0 0 3 1 0 2 1 0\n4 1 3 0 0 3 0 9 3 1 9 3 1 0";
    assert_eq!(grown(text, 0, Reach::Touching, &growth), [0, 1]);
    assert_eq!(grown(text, 0, Reach::Connected, &growth), [0, 1, 2]);
}

#[test]
fn points_far_away_are_joined_like_others() {
    let far = 999_999;
    let growth = Growth { joins: true, ..Growth::default() };
    let text = format!("2 1 0 0 0 {far} 0 0\n2 1 {far} 0 0 0 5 0\n2 1 -{far} 0 0 0 9 0");
    assert_eq!(grown(&text, 0, Reach::Touching, &growth), [0, 1]);
}

/// A file that isn't there has no kind, and neither has a solid body.
///
/// proves: GEA-028
#[test]
fn only_what_has_shapes_is_of_the_same_kind() {
    let growth = Growth { same_kind: true, ..Growth::default() };
    let place = "0 0 0 1 0 0 0 1 0 0 0 1";
    let text = format!("3 1 0 0 0 1 0 0 0 1 0\n1 16 {place} missing.dat\n0 !LPE CSG_CUBOID a 1 {place}");
    assert_eq!(grown(&text, 0, Reach::Alike, &growth), [0]);
    assert_eq!(grown(&text, 1, Reach::Alike, &growth), [1]);
}
