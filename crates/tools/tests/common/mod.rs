//! What all proofs of tools share: they do the jobs that the original program did and compare what came out.
#![allow(clippy::unwrap_used, clippy::panic, reason = "a test may stop")]

use std::collections::BTreeMap;
use std::fmt::Write;
use std::sync::Arc;

use ldraw::{Document, Drawn, Library, Line, Meaning, Palette, Place, flatten};
use oracle::Job;
use tools::{Fonts, Input, Output, Refusal, Select, Selection, Setup, Tool, keyed};

/// The settings of a job, by their names in the original.
pub type Given = BTreeMap<String, String>;

/// What was selected in a job, for us. The original can't select lines for programs that show pictures.
pub fn selection(job: &Job, document: &Document) -> Selection {
    let is_selected = |(at, line): &(usize, &Arc<Line>)| {
        !matches!(line.meaning(), Meaning::Textured(_))
            && Drawn::of(line.meaning()).is_some()
            && job.lines.as_ref().is_none_or(|numbers| numbers.contains(&(at + 1)))
    };
    let lines = document.lines().enumerate().filter(is_selected).map(|(_, line)| line.id()).collect();
    Selection { lines, points: keyed(job.points.iter().copied()), ..Selection::default() }
}

/// Runs a tool on a part of a job.
pub fn run(tool: &str, job: &Job, library: &mut Library, setup: &Setup) -> (Document, Result<Output, Refusal>) {
    let document = job.part();
    oracle::add_neighbours(library, job);
    oracle::load(library, &document);
    let selection = selection(job, &document);
    let hidden = job.settings.get("hidden").map(|lines| oracle::marked(lines).0).unwrap_or_default();
    let hidden = hidden.into_iter().filter_map(|number| Some(document.line_at(number - 1)?.id()));
    let hidden = Selection::of_lines(hidden);
    let output = run_on(&document, tool, (&selection, &hidden), (library, &oracle::palette()), setup);
    (document, output)
}

/// Runs a tool on a part, of which some is selected and some hidden.
pub fn run_on(
    document: &Document,
    tool: &str,
    (selection, hidden): (&Selection, &Selection),
    (library, palette): (&Library, &Palette),
    setup: &Setup,
) -> Result<Output, Refusal> {
    let (fonts, progress, place) = (&Fonts::default(), &|_| {}, Place::End);
    let input = Input { document, file: None, library, palette, selection, hidden, place, fonts, progress };
    Tool::named(tool).unwrap().run(&input, setup)
}

/// What we made of a job, written like the original's result. A tool that refuses leaves the part as it is.
fn ours(tool: &str, job: &Job, library: &mut Library, setup: &Setup) -> String {
    let (before, output) = run(tool, job, library, setup);
    let output = match output {
        Ok(output) => output,
        Err(Refusal::Setting(wrong)) => panic!("{}: {wrong}", job.name),
        Err(_) => Output::default(),
    };
    let applied = before.apply(&output.edit).unwrap();
    if job.shows == oracle::Shows::Part {
        return applied.document.text();
    }
    let selection = match output.select {
        Select::Same => selection(job, &before),
        Select::Added => Selection::of_lines(applied.inserted),
        Select::These(selection) => selection,
    };
    report(&selection, &applied.document, library)
}

/// A selection as `oracle/java/Oracle.java` writes it.
fn report(selection: &Selection, document: &Document, library: &Library) -> String {
    let mut text = String::new();
    for number in selection.lines.iter().filter_map(|line| document.position(*line)) {
        writeln!(text, "line {}", number + 1).unwrap();
    }
    if !selection.inside.is_empty() {
        for placed in flatten(document, None, library).shapes {
            if placed.inside.is_some_and(|at| selection.inside.contains(&(placed.line, at))) {
                writeln!(text, "inside {}", placed.shape).unwrap();
            }
        }
    }
    for point in selection.points.values() {
        let [x, y, z] = point.0.map(|value| value.stripped().to_string());
        writeln!(text, "point {x} {y} {z}").unwrap();
    }
    text
}

/// Runs a tool with everything selected on a part without files. Gives the part afterwards, and what the tool answered.
#[allow(dead_code, reason = "not every file of tests needs it")]
pub fn change(tool: &str, part: &str, setup: &[(&str, &str)]) -> Result<(String, Output), Refusal> {
    let document = Document::read(part.as_bytes());
    let selection = Selection::of_lines(document.lines().map(|line| line.id()));
    let setup = setup.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
    let around = (&Library::default(), &Palette::default());
    let output = run_on(&document, tool, (&selection, &Selection::default()), around, &setup)?;
    Ok((document.apply(&output.edit).unwrap().document.text(), output))
}

/// Fails if a tool doesn't make the same lines as the original in one of its jobs. `translate` gives the settings of a
/// job in our words.
#[allow(dead_code, reason = "not every file of tests needs it")]
pub fn compare(tool: &str, original: &str, tolerance: f64, translate: impl Fn(&Given) -> Vec<(&'static str, String)>) {
    compare_some(tool, original, tolerance, |_| true, translate);
}

/// Like [`compare`], for a tool that does only `some` of the original tool's jobs.
#[allow(dead_code, reason = "not every file of tests has such a tool")]
pub fn compare_some(
    tool: &str,
    original: &str,
    tolerance: f64,
    some: impl Fn(&Given) -> bool,
    translate: impl Fn(&Given) -> Vec<(&'static str, String)>,
) {
    let mut library = oracle::library();
    let mut failed = Vec::new();
    let mut jobs = oracle::jobs(original);
    jobs.retain(|job| some(&job.settings));
    assert!(!jobs.is_empty(), "there are no jobs for {original}");
    for job in jobs {
        let setup = translate(&job.settings).into_iter().map(|(name, value)| (name.to_owned(), value)).collect();
        let differences = job.differences(&ours(tool, &job, &mut library, &setup), tolerance);
        if !differences.is_empty() {
            let first: Vec<_> = differences.iter().take(6).map(String::as_str).collect();
            failed.push(format!("{}: {} differences\n  {}", job.name, differences.len(), first.join("\n  ")));
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}
