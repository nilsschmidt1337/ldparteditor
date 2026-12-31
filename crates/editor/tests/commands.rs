//! Commands, as the page and the command line give them.
#![allow(clippy::unwrap_used, reason = "a test may stop")]

mod common;

use std::collections::BTreeSet;

use common::Bench;
use editor::{Command, Editor, Fit, Problem, Step, Viewing, commands, fit};
use ldraw::Document;
use tools::Setup;

fn values(given: &[(&str, &str)]) -> Setup {
    given.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect()
}

/// proves: GEA-013
#[test]
fn a_point_is_selected_by_typed_coordinates() {
    let mut editor = Editor::new();
    editor.open("a.dat", None, Document::parse("2 24 0 0 0 1.5 -2 3\n"));
    let mut viewing = Viewing::default();
    let mut select = |given: &[(&str, &str)]| {
        let done = editor.run_with(&mut viewing, "select-point", &values(given));
        (done.map(|done| done.message), editor.part().unwrap().selection().points.len())
    };
    assert_eq!(select(&[("x", "3 / 2.0"), ("y", "-2"), ("z", "3")]), (Ok(None), 1));
    assert_eq!(select(&[("x", "7")]), (Ok(Some("There is no point".into())), 1), "the selection stays");
    assert_eq!(select(&[]), (Ok(None), 2), "untouched fields are 0, and the point is added");
    let mut wrong = |given: &[(&str, &str)]| matches!(select(given).0, Err(Problem::Tool(_)));
    assert!([("x", "two"), ("x", "1000001"), ("w", "1")].into_iter().map(|one| [one]).all(|one| wrong(&one)));
}

#[test]
fn a_command_that_can_do_nothing_says_what_it_lacks() {
    let named = |id| Command::named(id).unwrap();
    let mut editor = Editor::new();
    for id in ["save", "undo", "paste", "delete", "toggle-comment", "only-x", "subpart-to-handles"] {
        let lacks = named(id).check(&editor).unwrap_err();
        assert_eq!(lacks, Problem::NoPart, "{id}");
    }
    assert_eq!(named("save-all").check(&editor).unwrap_err().to_string(), "There is no change to save here");
    editor.open("a.dat", None, Document::parse("2 24 0 0 0 1.5 -2 3\n"));
    for (id, words) in [
        ("save", "There is no change to save here"),
        ("undo", "There is no change to undo here"),
        ("paste", "Copy something first"),
        ("delete", "Select something first"),
        ("only-x", "There is no selection that moves here"),
    ] {
        assert_eq!(named(id).check(&editor).unwrap_err().to_string(), words, "{id}");
    }
    assert_eq!(named("select-all").check(&editor), Ok(()));
}

#[test]
fn every_command_has_a_name_of_its_own_and_a_usual_value_for_each_field() {
    let (editor, viewing) = (Editor::new(), Viewing::default());
    let mut names: Vec<_> = commands().map(|command| command.id).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), commands().count());
    for command in commands() {
        let usual = command.usual_setup(&editor, &viewing);
        assert!(command.fields().iter().all(|field| usual.contains_key(field.id)), "{}", command.id);
        assert_eq!(usual.len(), command.fields().len(), "{}", command.id);
    }
}

/// Who knows the original finds everything by the names it has there.
#[test]
fn commands_are_found_by_their_new_and_their_old_names() {
    let names = |command: &Command| [&[command.title][..], command.formerly].concat();
    let first = |typed: &str| {
        let found = commands().filter_map(|command| Some((fit(typed, &names(&command))?, command)));
        found.min_by_key(|(fit, _)| *fit).map(|(_, command)| command).unwrap()
    };
    assert_eq!((first("Top").id, first("bottom").id, first("Front").id), ("view-top", "view-bottom", "view-front"));
    for command in commands() {
        assert_eq!(first(command.title).title, command.title);
        for old in command.formerly {
            assert!(names(&first(old)).iter().any(|name| name.eq_ignore_ascii_case(old)), "{old}");
        }
    }
    let ranked = ["Sort", "Sort lines", "Now sort", "Resort", "Other"].map(|name| fit("sort", &[name]));
    let wanted = [Some((Fit::Same, 0)), Some((Fit::Beginning, 0)), Some((Fit::Words, 0)), Some((Fit::Inside, 0)), None];
    assert_eq!(ranked, wanted);
    assert_eq!(fit("above look", &["Look from above"]), Some((Fit::Words, 0)), "in any order");
}

/// Two rows of the search with the same name can't be told apart.
#[test]
fn every_command_has_its_own_name() {
    let mut names = BTreeSet::new();
    for command in commands() {
        assert!(names.insert(command.title), "two commands are called {}", command.title);
    }
}

/// The original did these at once with one key.
#[test]
fn some_tools_work_with_one_key() {
    let square = "3 16 0 0 0 9 0 0 9 9 0\n3 16 9 9 0 0 9 0 0 0 0";
    for (keys, text, selected, after) in [
        ("J", "3 16 0 0 0 9 0 0 9 9 0", &[0][..], "3 16 9 0 0 0 0 0 9 9 0"),
        ("Shift+Q", square, &[0, 1], "4 16 9 0 0 9 9 0 0 9 0 0 0 0"),
        ("Shift+T", "4 16 0 0 0 9 0 0 9 9 0 0 9 0", &[0], square),
        ("Alt+V", "2 24 0 0 0 8 0 0", &[0], "2 24 0 0 0 4 0 0\n2 24 4 0 0 8 0 0"),
        ("Shift+L", "5 24 0 0 0 8 0 0 0 1 0 0 0 1", &[0], "2 24 0 0 0 8 0 0"),
    ] {
        let mut bench = Bench::new(text);
        bench.select(selected);
        bench.press(keys);
        assert_eq!(bench.text(), after, "{keys}");
        assert!(bench.editor.part().unwrap().trial().is_none(), "{keys} needs no second step");
        bench.run("undo");
        assert_eq!(bench.text(), text, "{keys} is one step");
    }
    // Only where surfaces meet, not around a lone one.
    let mut bench = Bench::new("3 16 0 0 0 9 0 0 9 9 0\n3 16 0 0 0 9 0 0 9 0 9");
    bench.press("Shift+E");
    assert_eq!(bench.text().matches("2 24").count(), 1);
    // Where nothing is selected, the message says what is missing.
    let mut bench = Bench::new(square);
    assert!(bench.editor.run(&mut bench.viewing, "flip-now").is_err());
}

#[test]
fn a_view_too_many_is_refused_with_words() {
    let mut bench = Bench::new("");
    let messages: Vec<_> = (0..16).map(|_| bench.run("split-beside").message).collect();
    assert!(messages[..15].iter().all(Option::is_none));
    assert_eq!(messages[15].as_deref(), Some("There can't be more than 16 views"));
    assert_eq!(bench.viewing.eyes.len(), 16);
}

#[test]
fn a_picture_keeps_its_file() {
    let line = "0 !LPE PNG 0 0 0 0 0 0 1 1 a.png";
    let mut bench = Bench::new(line);
    bench.select(&[0]);
    let emptied = bench.editor.change_picture(Step::New, |picture| picture.path.clear());
    assert_eq!((emptied, bench.text()), (Err(Problem::NoPictureName), line.to_owned()));
}
