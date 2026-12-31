//! Clicks, draws rectangles and hides like the original program, and compares what is selected or hidden afterwards.
#![allow(clippy::unwrap_used, reason = "a test may stop")]

mod common;

use common::{Bench, Table};
use editor::{Aim, Editor, LineStyle, Problem, Viewing};
use ldraw::Library;
use oracle::Job;
use oracle::selection::{Case, compare};
use tools::Selection;
use viewport::{Camera, Held};

/// An editor in which the same is hidden and selected as in the original.
fn bench(case: &Case, library: &Library) -> Bench {
    let mut editor = Editor::new();
    editor.update_library(|own| *own = library.clone());
    editor.open("a.dat", None, case.document.clone());
    if !case.hidden.is_empty() {
        editor.select(case.hidden.clone()).unwrap();
        editor.hide().unwrap();
    }
    editor.select(case.selection.clone()).unwrap();
    let mut viewing = Viewing::default();
    viewing.kinds = case.kinds;
    viewing.follow(&editor);
    Bench { editor, viewing }
}

/// Two numbers of a job.
fn pair(job: &Job, name: &str) -> Option<[f64; 2]> {
    let (a, b) = job.settings.get(name)?.split_once(',')?;
    Some([a.parse().ok()?, b.parse().ok()?])
}

fn pick(job: &Job, case: &Case, library: &Library) -> Selection {
    let mut table = Table::new(bench(case, library));
    let is_on = |name| job.settings.get(name).is_some_and(|value| value == "true");
    let [yaw, pitch] = pair(job, "turn").unwrap();
    let viewing = &mut table.bench.viewing;
    // Then what is as far behind a surface as in the original counts as on it.
    viewing.eye_mut().camera = Camera { scale: 15.0, ..Camera::turned(yaw, pitch) };
    viewing.eye_mut().display.covered_points = is_on("through");
    viewing.eye_mut().display.control_points = is_on("controls");
    // The original doesn't mind whether a conditional line can be seen.
    viewing.eye_mut().display.lines = LineStyle::All;
    viewing.aim = match job.settings.get("aim").map(String::as_str) {
        None => Aim::Points,
        Some("edges") => Aim::Edges,
        Some("faces") => Aim::Faces,
        Some(_) => Aim::Subparts,
    };
    table.bench.viewing.handling.takes_neighbours = is_on("adjacent");
    let from = pair(job, "from").unwrap();
    table.held = Held { control: is_on("ctrl"), alt: is_on("alt"), ..Held::default() };
    table.drag(from, pair(job, "to").unwrap_or(from));
    table.bench.editor.part().unwrap().selection().clone()
}

/// proves: GEA-001 GEA-002 GEA-003 GEA-004 GEA-005 GEA-006 GEA-008 GEA-010 GEA-011
#[test]
#[ignore = "needs oracle/setup"]
fn clicks_and_rectangles_select_the_same() {
    compare("select-pick", pick);
}

/// proves: GEA-022
#[test]
#[ignore = "needs oracle/setup"]
fn nothing() {
    compare("select-none", |_, case, library| {
        let mut bench = bench(case, library);
        bench.run("select-nothing");
        bench.editor.part().unwrap().selection().clone()
    });
}

/// proves: GEA-080 GEA-081 GEA-082
#[test]
#[ignore = "needs oracle/setup"]
fn the_same_is_hidden() {
    let hidden = |change: fn(&mut Editor) -> Result<(), Problem>| {
        move |_: &Job, case: &Case, library: &Library| {
            let mut bench = bench(case, library);
            change(&mut bench.editor).unwrap();
            bench.editor.part().unwrap().hidden().clone()
        }
    };
    compare("select-hidden", hidden(Editor::hide));
    compare("select-showed", hidden(Editor::show_selected));
    compare("select-showed-all", hidden(Editor::show_all));
}
