//! What the fields of tools begin with and what can be put into them.
#![allow(clippy::unwrap_used, reason = "a test may stop")]

use decimal::Decimal;
use editor::{Editor, Problem, Step, Viewing, seen_from};
use ldraw::{Document, FileKey, Layer, Point};
use mesh::{Matrix, Placement, Vector};
use tools::{Field, Selection, Tool};

fn point(x: i32, y: i32, z: i32) -> Point {
    Vector([x, y, z].map(Decimal::from))
}

fn editor(text: &str) -> Editor {
    let mut editor = Editor::new();
    editor.open("part.dat", None, Document::read(text.as_bytes()));
    editor
}

/// Selects the lines at these positions.
fn select(editor: &mut Editor, at: &[usize]) {
    let document = editor.part().unwrap().document();
    let lines = at.iter().map(|at| document.line_at(*at).unwrap().id());
    editor.select(Selection::of_lines(lines)).unwrap();
}

fn field(tool: &str, id: &str) -> &'static Field {
    Tool::named(tool).unwrap().fields.iter().find(|field| field.id == id).unwrap()
}

fn setting(editor: &Editor, id: &str) -> String {
    editor.part().unwrap().trial().unwrap().setup[id].clone()
}

fn offered(editor: &Editor, viewing: &Viewing, field: &Field, from: &str) -> Option<String> {
    editor.offers(viewing, field).into_iter().find(|offer| offer.from == from).map(|offer| offer.value)
}

/// Handles that lie on their side, away from the origin: their X is the part's Y.
fn aside() -> Placement<Decimal> {
    let matrix = Matrix::from_columns([point(0, 1, 0), point(-1, 0, 0), point(0, 0, 1)]);
    Placement { matrix, offset: point(1, 2, 3) }
}

/// proves: DLG-023 DLG-080 DLG-081 DLG-092 DLG-093 DLG-099 DLG-100
#[test]
fn values_come_from_the_handles_the_selection_and_the_clipboard() {
    let (mut editor, viewing) = (editor("0 !LPE VERTEX 7 8 9\n2 24 0 0 0 1 0 0"), Viewing::default());
    editor.set_pivot(Some(aside())).unwrap();
    select(&mut editor, &[0]);
    editor.copy(&viewing).unwrap();
    editor.select(Selection::of_points([point(4, 5, 6)])).unwrap();

    let offer = |tool, id, from| offered(&editor, &viewing, field(tool, id), from).unwrap();
    assert_eq!(offer("rotate", "frame", "Handles"), "1 2 3 0 1 0 -1 0 0 0 0 1");
    assert_eq!(offer("rotate", "frame", "Part"), "0 0 0 1 0 0 0 1 0 0 0 1");
    assert_eq!(offer("move", "by", "To the handles"), "1 2 3");
    assert_eq!(offer("move", "by", "Back from the handles"), "-1 -2 -3");
    assert_eq!(offer("join-points", "direction", "X of the handles"), "0 1 0");
    assert_eq!(offer("join-points", "direction", "Y of the handles"), "-1 0 0");
    assert_eq!(offer("join-points", "direction", "Z of the handles"), "0 0 1");
    assert_eq!(offer("set-coordinates", "to", "Handles"), "1 2 3");
    assert_eq!(offer("set-coordinates", "to", "Selected point"), "4 5 6");
    assert_eq!(offer("set-coordinates", "to", "Copied point"), "7 8 9");
}

/// proves: DLG-098
#[test]
fn a_place_stays_when_other_axes_count() {
    let (mut editor, mut viewing) = (editor("2 24 0 0 0 1 0 0"), Viewing::default());
    editor.set_pivot(Some(aside())).unwrap();
    editor.run(&mut viewing, "set-coordinates").unwrap();
    editor.set(&mut viewing, "to", "4 0 0").unwrap();
    assert_eq!(setting(&editor, "axes"), "X", "what is typed counts");
    editor.set(&mut viewing, "frame", "1 2 3 0 1 0 -1 0 0 0 0 1").unwrap();
    assert_eq!(setting(&editor, "to"), "-2 -3 -3");
    assert_eq!(editor.place_in(field("set-coordinates", "to")), Some(point(4, 0, 0)));
    editor.set(&mut viewing, "frame", "0 0 0 1 0 0 0 1 0 0 0 1").unwrap();
    assert_eq!(setting(&editor, "to"), "4 0 0");
}

/// proves: GEB-034 GEA-100a GEA-101 GEA-108a
#[test]
fn tools_begin_with_the_last_settings_and_with_what_is_selected() {
    let (mut editor, mut viewing) = (editor("2 4 0 0 0 1 0 0\n2 2 0 0 0 0 1 0\n2 24 0 0 0 5 5 5"), Viewing::default());
    select(&mut editor, &[0, 1]);
    editor.run(&mut viewing, "slanted-matrix").unwrap();
    assert_eq!(
        [setting(&editor, "x"), setting(&editor, "y"), setting(&editor, "z")],
        ["0 0 0 1 0 0", "0 0 0 0 1 0", ""]
    );
    editor.set(&mut viewing, "centre", "false").unwrap();
    editor.drop_tool();

    // Even in another part or the next time the page is open.
    let mut kept: Viewing = serde_json::from_str(&serde_json::to_string(&viewing).unwrap()).unwrap();
    select(&mut editor, &[2]);
    editor.run(&mut kept, "slanted-matrix").unwrap();
    assert_eq!([setting(&editor, "centre"), setting(&editor, "x")], ["false", ""]);
}

/// A font from a file is gone when the page is opened again.
///
/// proves: GEB-135
#[test]
fn a_text_begins_with_a_font_that_is_there() {
    let (mut one, mut viewing) = (editor(""), Viewing::default());
    one.add_font("My font", include_bytes!("../../tools/fonts/JetBrainsMono-Regular.ttf").to_vec()).unwrap();
    one.run(&mut viewing, "text").unwrap();
    one.set(&mut viewing, "font", "My font").unwrap();
    one.drop_tool();
    one.run(&mut viewing, "text").unwrap();
    assert_eq!(setting(&one, "font"), "My font");
    let mut next = editor("");
    next.run(&mut viewing, "text").unwrap();
    assert_eq!(setting(&next, "font"), tools::Fonts::BUILT_IN);
}

#[test]
fn a_tool_can_work_at_once() {
    let mut editor = editor("2 24 0 0 0 1 0 0");
    select(&mut editor, &[0]);
    let setup = [("colour".to_owned(), "4".to_owned())].into();
    editor.apply_now(Tool::named("colour").unwrap(), setup).unwrap();
    assert_eq!(editor.part().unwrap().document().text(), "2 4 0 0 0 1 0 0");
    assert!(editor.part().unwrap().trial().is_none());
}

#[test]
fn a_tool_says_what_it_would_do() {
    let mut editor = editor("2 24 0 0 0 1 0 0\n2 24 0 0 0 0 1 0");
    let told = |editor: &mut Editor, tool: &str| {
        editor.run(&mut Viewing::default(), tool).unwrap();
        assert_eq!(editor.part().unwrap().told(), None, "nothing is known yet");
        editor.answer(editor.job().unwrap().run(&|_| {})).unwrap();
        let told = editor.part().unwrap().told().unwrap();
        (told.sentence, told.button, told.is_ready)
    };
    let said = |sentence: &str, button: &str, is_ready| (sentence.to_owned(), button.to_owned(), is_ready);
    let nothing = said("Select what you want to colour first.", "Nothing to do", false);
    assert_eq!(told(&mut editor, "colour"), nothing);
    select(&mut editor, &[0, 1]);
    let same = said("Nothing here to change.", "Nothing to do", false);
    assert_eq!(told(&mut editor, "move"), same, "what stays the same isn't a change");
    assert_eq!(told(&mut editor, "colour"), said("2 coloured lines.", "Change 2 lines", true));
    let mut editor = self::editor("3 16 0 0 0 10 0 0 0 0 10\n3 16 10 0 0 10 0 10 0 0 10");
    select(&mut editor, &[0, 1]);
    assert_eq!(told(&mut editor, "unify"), said("Nothing here to change.", "Nothing to do", false));
}

#[test]
fn what_a_tool_hides_is_undone_with_it() {
    let mut editor = editor("2 24 0 0 1 1 0 1\n2 24 0 0 -1 1 0 -1");
    let hidden = |editor: &Editor| {
        let part = editor.part().unwrap();
        let hidden = part.hidden().lines.iter().filter_map(|line| part.document().line(*line));
        hidden.map(|line| line.text().to_owned()).collect::<Vec<_>>()
    };
    let show = |what: &str| [("show".to_owned(), what.to_owned())].into();
    editor.apply_now(Tool::named("halve").unwrap(), show("front")).unwrap();
    assert_eq!(hidden(&editor), ["2 24 0 0 -1 1 0 -1"]);
    editor.apply_now(Tool::named("halve").unwrap(), show("behind")).unwrap();
    assert_eq!(hidden(&editor), ["2 24 0 0 1 1 0 1"]);
    editor.run(&mut Viewing::default(), "undo").unwrap();
    assert_eq!(hidden(&editor), ["2 24 0 0 -1 1 0 -1"]);
    editor.run(&mut Viewing::default(), "undo").unwrap();
    assert_eq!(hidden(&editor), [""; 0]);
}

/// proves: GEB-129 GEB-130 GEB-131 GEB-132 GEB-127
#[test]
fn a_made_file_becomes_a_part_of_its_own() {
    let (mut editor, mut viewing) = (editor("0 The first one"), Viewing::default());
    let first = editor.part().unwrap().id();
    editor.run_with(&mut viewing, "primitive", &[("detail".to_owned(), "48".to_owned())].into()).unwrap();
    assert_eq!(editor.open_made(), Err(Problem::NothingSelected), "it isn't made yet");
    editor.answer(editor.job().unwrap().run(&|_| {})).unwrap();
    let made = editor.open_made().unwrap();
    let part = editor.part().unwrap();
    assert_eq!((part.id(), part.name()), (made, "1-4edge.dat"));
    assert_eq!(part.file(), Some(&FileKey::new(Layer::Project, "p/48/1-4edge.dat")));
    assert!(part.is_changed(), "it is in no file yet");
    assert!(part.document().text().starts_with("0 Hi-Res Circle 0.25\n0 Name: 48\\1-4edge.dat"));

    // The tool is still there for the next one, and nothing has changed in its part.
    editor.show(first);
    assert!(editor.part().unwrap().trial().is_some());
    assert_eq!(editor.open_made(), Err(Problem::NameTaken("1-4edge.dat".into())));
    assert_eq!(editor.part().unwrap().id(), made, "it is shown instead");
    editor.show(first);
    editor.drop_tool();
    assert_eq!(editor.part().unwrap().document().text(), "0 The first one");
}

#[test]
fn tools_know_which_primitives_exist() {
    let mut editor = editor("0");
    editor.update_library(|library| {
        for file in ["p/4-4ring3.dat", "p/4-4ring1.dat", "p/4-4ring2.dat", "p/4-4edge.dat"] {
            library.list(FileKey::new(Layer::Official, file));
        }
    });
    let settings = [("radius1", "1"), ("radius2", "4")].map(|(name, value)| (name.to_owned(), value.to_owned()));
    editor.run_with(&mut Viewing::default(), "rings-and-cones", &settings.into()).unwrap();
    editor.answer(editor.job().unwrap().run(&|_| {})).unwrap();
    editor.apply_tool().unwrap();
    let text = editor.part().unwrap().document().text();
    assert!(text.contains("4-4ring1.dat") && !text.contains("4 16"), "{text}");
}

/// proves: DLG-004
#[test]
fn a_tried_tool_is_only_a_picture() {
    let (mut editor, mut viewing) = (editor("0 a\n2 24 0 0 0 1 0 0"), Viewing::default());
    select(&mut editor, &[1]);
    let answer = |editor: &mut Editor| {
        let result = editor.job().unwrap().run(&|_| {});
        editor.answer(result).unwrap();
    };
    editor.try_tool(&viewing, Tool::named("move").unwrap()).unwrap();
    editor.set(&mut viewing, "by", "5 0 0").unwrap();
    answer(&mut editor);
    let part = editor.part().unwrap();
    assert_eq!(part.pending().map(|tool| tool.id), Some("move"));
    assert_eq!((part.document().text().as_str(), part.is_changed()), ("0 a\n2 24 0 0 0 1 0 0", false));
    assert_eq!(part.shown().text(), "0 a\n2 24 5 0 0 6 0 0");
    // Somebody types meanwhile: that is in the part, and the tool goes on from there.
    editor.write(&[(1..2, vec!["2 24 1 0 0 2 0 0"])], editor::Step::New).unwrap();
    assert!(editor.part().unwrap().pending().is_none(), "what it showed doesn't fit any more");
    answer(&mut editor);
    assert_eq!(editor.part().unwrap().shown().text(), "0 a\n2 24 6 0 0 7 0 0");
    // Escape first leaves the tool, then what is selected.
    editor.run(&mut viewing, "cancel").unwrap();
    let part = editor.part().unwrap();
    assert!(part.trial().is_none() && !part.selection().lines.is_empty());
    editor.run(&mut viewing, "cancel").unwrap();
    assert!(editor.part().unwrap().selection().lines.is_empty());
}

#[test]
fn a_tool_makes_nothing_that_is_too_far_away() {
    let mut editor = editor("4 16 0 0 0 9 0 0 9 9 0 0 9 0");
    let mut viewing = Viewing::default();
    select(&mut editor, &[0]);
    editor.run(&mut viewing, "move").unwrap();
    editor.set(&mut viewing, "by", "999995 0 0").unwrap();
    let result = editor.job().unwrap().run(&|_| {});
    editor.answer(result).unwrap();
    assert!(matches!(editor.apply_tool(), Err(Problem::Tool(tools::Refusal::Impossible(_)))));
    assert_eq!(editor.part().unwrap().document().text(), "4 16 0 0 0 9 0 0 9 9 0 0 9 0");
}

#[test]
fn what_was_said_about_a_moment_is_only_true_then() {
    let (mut editor, mut viewing) = (editor("0 a"), Viewing::default());
    let write = |editor: &mut Editor| editor.write(&[(0..0, vec!["0 b"])], Step::New).unwrap();
    let before = editor.now();
    write(&mut editor);
    let then = editor.now();
    assert_ne!(before, then, "a step leads on");
    let first = editor.part().unwrap().id();
    editor.open("other.dat", None, Document::parse("0 a"));
    assert_ne!(editor.now(), then, "another part has other moments");
    editor.show(first);
    assert_eq!(editor.now(), then);
    editor.run(&mut viewing, "undo").unwrap();
    assert_ne!(editor.now(), then);
    editor.run(&mut viewing, "redo").unwrap();
    assert_eq!(editor.now(), then);
    editor.run(&mut viewing, "undo").unwrap();
    write(&mut editor);
    assert_ne!(editor.now(), then, "another step in the place of the one before");
}

/// proves: GEB-047 INT-209
#[test]
fn a_selected_point_is_changed_with_all_that_is_there() {
    const PART: &str =
        "4 4 -20.4 -20 0 20 -20 0 20 20 0 -20 20 0\n2 24 20 20 0 60 40 0\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 a.dat";
    let corner = |x: &str| format!("4 4 -20.4 -20 0 20 -20 0 {x} -20 20 0\n2 24 {x} 60 40 0");
    for (tool, setting, value, there) in [
        ("set-coordinates", "to", "5 0 0", "5 20 0"),
        ("move", "by", "1 0 0", "21 20 0"),
        ("rotate", "angle", "90", "20 0 20"),
        ("scale", "by", "2 1 1", "40 20 0"),
        ("swap-axes", "axes", "xz", "0 20 20"),
        ("snap-to-grid", "size", "7", "21 21 0"),
        ("round", "coordinates", "0", "20 20 0"),
    ] {
        for takes_neighbours in [false, true] {
            let mut editor = editor(PART);
            editor.update_library(|library| {
                library.insert(FileKey::new(Layer::Beside, "a.dat"), Document::parse("2 24 7 7 7 8 8 8"));
            });
            let mut viewing = Viewing::default();
            viewing.handling.takes_neighbours = takes_neighbours;
            editor.select(Selection::of_points([point(20, 20, 0)])).unwrap();
            editor.try_tool(&viewing, Tool::named(tool).unwrap()).unwrap();
            editor.set(&mut viewing, setting, value).unwrap();
            if tool == "set-coordinates" {
                editor.set(&mut viewing, "axes", "x").unwrap();
            }
            editor.answer(editor.job().unwrap().run(&|_| {})).unwrap();
            let shown = editor.part().unwrap().shown().text();
            assert!(shown.starts_with(&corner(there)), "{tool}: {shown}");
            // What belongs to a file can't be moved without it.
            editor.select(Selection::of_points([point(7, 7, 7)])).unwrap();
            editor.answer(editor.job().unwrap().run(&|_| {})).unwrap();
            let told = editor.part().unwrap().told().unwrap().sentence;
            assert_eq!(told, "This belongs to a subpart. Open the subpart to change it.", "{tool}");
        }
    }
}

/// Only the direction counts, so the form shows nothing else, and it says which side is seen.
#[test]
fn a_tool_says_from_where_it_looks() {
    let mut editor = editor("4 4 -5 -5 -20 5 -5 -20 5 5 -20 -5 5 -20\n4 16 -20 -20 0 20 -20 0 20 20 0 -20 20 0");
    select(&mut editor, &[0]);
    let mut viewing = Viewing::default();
    editor.run(&mut viewing, "view-top").unwrap();
    editor.try_tool(&viewing, Tool::named("slice").unwrap()).unwrap();
    let view = |editor: &Editor| editor.part().unwrap().trial().unwrap().setup["view"].clone();
    assert_eq!(seen_from(&view(&editor)), "Top");
    let field = editor.part().unwrap().trial().unwrap().tool.fields[0];
    let offers = editor.offers(&viewing, &field);
    let names: Vec<_> = offers.iter().map(|offer| offer.from).collect();
    assert_eq!(names, ["This view", "Front", "Back", "Left", "Right", "Top", "Bottom"]);
    for offer in &offers[1..] {
        assert_eq!(seen_from(&offer.value), offer.from);
    }
    let mut cut_from = |side: usize| {
        editor.set(&mut viewing, "view", offers[side].value.clone()).unwrap();
        editor.answer(editor.job().unwrap().run(&|_| {})).unwrap();
        editor.part().unwrap().told().unwrap().is_ready
    };
    assert_eq!([0, 1, 2, 3].map(&mut cut_from), [false, true, true, false]);
    // The top of the picture is where the right side of the part is.
    assert_eq!(seen_from("0 0 1 -1 0 0 0 1 0"), "Top, turned");
}
