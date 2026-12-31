//! Everything that can be done with the text of a part, without a page.
#![allow(clippy::unwrap_used, reason = "a test may stop")]

use decimal::Decimal;
use editor::{Editor, Keys, Problem, Query, Request, Span, Step, Tab, Viewing};
use ldraw::{Author, DataLimit, Document, FileKey, HeaderField, IssueKind, Layer, Palette, read_data};
use mesh::{Matrix, Placement, Vector};
use tools::Selection;

const EDGE: &str = "2 24 0 0 0 1 0 0";
const FACE: &str = "3 16 1 0 0 0 1 0 0 0 0";
const BOX: &str = "1 16 0 0 0 1 0 0 0 1 0 0 0 1 box.dat";

fn editor(text: &str) -> Editor {
    let mut editor = Editor::new();
    editor.author.name = "Ann".into();
    editor.author.user = "ann1".into();
    editor.today = || "2024-12-31".into();
    editor.set_palette(Palette::read("0 !COLOUR Bright_Red CODE 4 VALUE #FF0000 EDGE #000000"));
    editor.update_library(|library| {
        library
            .insert(FileKey::new(Layer::Official, "parts/box.dat"), Document::parse("0 Box\n3 16 0 0 0 1 0 0 0 1 0"));
        library.insert(FileKey::new(Layer::Official, "parts/s/box2.dat"), Document::parse(FACE));
        library.insert(FileKey::new(Layer::Official, "p/4-4box.dat"), Document::parse(FACE));
    });
    editor.open("part.dat", None, Document::parse(text));
    editor
}

fn text(editor: &Editor) -> String {
    editor.part().unwrap().document().text().replace('\r', "")
}

/// Puts the cursor somewhere, does what commands say, and gives the text.
fn after(before: &str, lines: impl IntoIterator<Item = usize>, commands: &[&str]) -> String {
    let mut editor = editor(before);
    editor.put_cursor(lines, 0).unwrap();
    commands.iter().for_each(|id| drop(editor.run(&mut Viewing::default(), id).unwrap()));
    text(&editor)
}

/// The line of the cursor may be gone after a change. The text shows the cursor elsewhere then, and commands work there.
#[test]
fn commands_work_where_the_cursor_is_after_undo() {
    let mut editor = editor("0 a\n0 b\n0 c");
    editor.put_cursor(1..2, 3).unwrap();
    // Enter behind `0 b`, which goes back again.
    editor.write(&[(1..2, vec!["0 b", ""])], Step::New).unwrap();
    editor.put_cursor(2..3, 0).unwrap();
    for id in ["undo", "toggle-comment"] {
        editor.run(&mut Viewing::default(), id).unwrap();
    }
    assert_eq!(text(&editor), "0 a\n0 // 0 b\n0 c");

    // What a file is replaced with, and that all lines are gone.
    let content = "0 // 3 16 0 0 0 1 0 0 0 1 0";
    assert_eq!(after(&format!("0 a\n{BOX}"), 1..2, &["inline-plain", "toggle-comment"]), format!("0 a\n{content}"));
    assert_eq!(after(EDGE, 0..1, &["delete", "toggle-comment"]), "0 // ");
}

/// proves: GEA-179 GEA-180 INT-377 FMT-093 FMT-093b TXT-065 TXT-066 GEB-058
#[test]
fn commands_change_whole_lines() {
    let part = [EDGE, "", FACE].join("\n");
    let commented = format!("0 // {EDGE}\n0 // \n{FACE}");
    assert_eq!(after(&part, 0..2, &["toggle-comment"]), commented);
    assert_eq!(after(&commented, 0..2, &["toggle-comment"]), part);
    assert_eq!(after(&format!("0 //{EDGE}"), 0..1, &["toggle-comment"]), EDGE);
    assert_eq!(after(EDGE, 0..1, &["toggle-texture"]), format!("0 !: {EDGE}"));
    assert_eq!(after(EDGE, 0..1, &["toggle-texture", "toggle-texture"]), EDGE);

    // The marked lines stay marked, so that a command can be repeated, and each is one step.
    assert_eq!(after("0 a\n0 b\n0 c\n0 d", 2..4, &["move-up", "move-up"]), "0 c\n0 d\n0 a\n0 b");
    assert_eq!(after("0 a\n0 b\n0 c\n0 d", 0..1, &["move-down", "move-down", "undo"]), "0 b\n0 a\n0 c\n0 d");
    assert_eq!(after("0 a\n0 b", 0..1, &["move-up"]), "0 a\n0 b");
    assert_eq!(after("0 a\n0 b", 1..2, &["move-down"]), "0 a\n0 b");

    // Several cursors: every line with one, and none between them.
    let letters = ["a", "b", "c", "d", "e"].map(|letter| format!("0 {letter}")).join("\n");
    let moved = |lines: &[usize], commands: &[&str]| {
        after(&letters, lines.iter().copied(), commands).replace("0 ", "").replace('\n', " ")
    };
    assert_eq!(moved(&[3, 1], &["toggle-comment"]), "a // b c // d e");
    assert_eq!(moved(&[3, 1], &["move-up"]), "b a d c e");
    assert_eq!(moved(&[3, 1], &["move-up", "move-up"]), "b d a c e", "the first one has arrived");
    assert_eq!(moved(&[1, 3], &["move-up", "move-down", "toggle-comment"]), "a // b c // d e");
    assert_eq!(moved(&[2, 4], &["move-down"]), "a b d c e");

    let content = "3 16 0 0 0 1 0 0 0 1 0";
    assert_eq!(after(BOX, 0..1, &["inline-plain"]), content);
    assert_eq!(after(BOX, 0..1, &["inline-deep"]), content);
    assert_eq!(
        after(BOX, 0..1, &["inline"]),
        format!("0 // Inlined: {BOX}\n0 // 0 Box\n{content}\n0 // Inlined end: box.dat")
    );
    assert_eq!(after(BOX, 0..1, &["inline-linked", "restore"]), BOX);

    let mut editor = editor(&["0 a", EDGE, "0 b", "0 BFC INVERTNEXT", BOX, "0 c", FACE].join("\n"));
    let lines = [1, 4, 6].map(|at| editor.part().unwrap().document().line_at(at).unwrap().id());
    editor.select(Selection::of_lines(lines)).unwrap();
    editor.run(&mut Viewing::default(), "join-lines").unwrap();
    assert_eq!(text(&editor), ["0 a", EDGE, "0 BFC INVERTNEXT", BOX, FACE, "0 b", "0 c"].join("\n"));
    let selected = &editor.part().unwrap().selection().lines;
    let selected: Vec<_> =
        selected.iter().map(|line| editor.part().unwrap().document().line(*line).unwrap().text()).collect();
    assert_eq!(selected, [EDGE, BOX, FACE]);
}

/// proves: TXT-043 TXT-044 WRK-067
#[test]
fn pictures_go_into_the_text_and_out_again() {
    const RED: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR42mP4z8AAAAMBAQD3A0FDAAAAAElFTkSuQmCC";
    let red = read_data(RED, DataLimit::default()).unwrap();
    let (mut editor, mut viewing) = (editor("0 a\n0 b"), Viewing::default());
    editor.put_cursor(0..1, 0).unwrap();
    assert_eq!(editor.run(&mut viewing, "embed-picture").unwrap().request, Some(Request::EmbedPicture));
    let told = editor.embed_picture(&mut viewing, "red.png", &red).unwrap().message;
    let with_picture = format!("0 a\n0 !DATA red.png\n0 !: {RED}\n\n0 b");
    assert_eq!((text(&editor), told, viewing.writing.tab), (with_picture.clone(), None, Tab::Text));

    // Several at once, from a file that can't be changed, and with names that lead to other folders.
    let two = format!("{with_picture}\n0 !DATA ../b\\../run.sh\n0 !: {RED}\n");
    editor.open("fixed.dat", Some(FileKey::new(Layer::Official, "parts/fixed.dat")), Document::parse(&two));
    editor.put_cursor(0..6, 0).unwrap();
    let taken = editor.run(&mut viewing, "save-embedded-pictures").unwrap().request;
    let named = |name: &str| (name.to_owned(), red.clone());
    assert_eq!(taken, Some(Request::SavePictures(vec![named("red.png"), named("run.sh.png")])));
    editor.put_cursor(0..1, 0).unwrap();
    assert_eq!(editor.run(&mut viewing, "save-embedded-pictures"), Err(Problem::Nothing("picture")));
    assert_eq!(editor.embed_picture(&mut viewing, "red.png", &red), Err(Problem::ReadOnly));
}

/// proves: TXT-043 TXT-044 WRK-067
#[test]
fn pictures_in_the_text_are_as_large_as_the_setting_allows() {
    let (mut editor, mut viewing) = (editor("0 a"), Viewing::default());
    let too_large = Err(Problem::PictureSize(DataLimit::default()));
    for content in [&[][..], &[7; 45_001]] {
        assert_eq!(editor.embed_picture(&mut viewing, "a.png", content), too_large);
    }
    assert_eq!(text(&editor), "0 a");
    editor.picture_limit = DataLimit::from(46);
    let told = editor.embed_picture(&mut viewing, "a.png", &[7; 45_001]).unwrap().message;
    assert!(told.is_some_and(|told| told.contains("can't be shown")), "it is no PNG");
    editor.put_cursor(1..2, 0).unwrap();
    assert_eq!(editor.run(&mut viewing, "save-embedded-pictures"), Err(Problem::NoPicture(DataLimit::from(46))));
    editor.run(&mut viewing, "undo").unwrap();
    assert_eq!(text(&editor), "0 a", "it is one step");
}

/// proves: INT-373 INT-374 INT-375 INT-376 GEA-063 GEA-065 TXT-125 TXT-126
#[test]
fn lines_are_added_at_the_cursor() {
    assert_eq!(after("0 a\n0 b", 0..1, &["insert-keywords"]), "0 a\n0 !KEYWORDS \n0 b");
    assert_eq!(after("0 a\n  \n0 b", 1..2, &["insert-history"]), "0 a\n0 !HISTORY 2024-12-31 [ann1] \n0 b");
    assert_eq!(after("0 a", 0..1, &["insert-reference"]), "0 a\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 ");
    assert_eq!(after("0 a", 0..1, &["insert-mirrored"]), "0 a\n1 16 0 0 0 -1 0 0 0 1 0 0 0 1 ");
    // Without a cursor it goes behind the last text, and the break at the end stays.
    let mut without = editor("0 a\n");
    without.run(&mut Viewing::default(), "insert-keywords").unwrap();
    assert_eq!(text(&without), "0 a\n0 !KEYWORDS \n");
    let mut editor = editor("0 a\n0 b");
    editor.author.user.clear();
    assert_eq!(editor.history_line(), "0 !HISTORY 2024-12-31 {Ann} ");
    let mut viewing = Viewing::default();
    editor.put_cursor(0..1, 0).unwrap();
    editor.run(&mut viewing, "insert-line").unwrap();
    let show = viewing.writing.show.take().unwrap();
    assert!(show.keys == Keys::Suggestions && show.spans == [Span::at(1, 0)]);

    // What other commands add goes to the end, or below the cursor, one after the other.
    let place = |editor: &Editor| editor.part().unwrap().document().clone().apply(&add(editor)).unwrap().document;
    fn add(editor: &Editor) -> ldraw::Edit {
        std::iter::once(ldraw::Change::Insert(editor.place(), vec!["0 new".into()])).collect()
    }
    editor.write(&[(1..2, vec![])], Step::New).unwrap();
    assert_eq!(place(&editor).text().replace('\r', ""), "0 a\n0 b\n0 new");
    editor.run(&mut viewing, "insert-at-cursor").unwrap();
    editor.put_cursor(0..1, 0).unwrap();
    assert_eq!(place(&editor).text().replace('\r', ""), "0 a\n0 new\n0 b");
    editor.write(&[(1..1, vec![""])], Step::New).unwrap();
    editor.put_cursor(1..2, 0).unwrap();
    assert_eq!(place(&editor).text().replace('\r', ""), "0 a\n0 new\n\n0 b");
}

/// proves: GEA-073 TXT-002 INT-014
#[test]
fn a_point_changes_in_all_lines() {
    let part = [EDGE, FACE, "0 !LPE VERTEX 1 0 0", "2 24 1 0 0 5 5 5"].join("\n");
    let mut open = editor(&part);
    let mut viewing = Viewing::default();
    // In the second point of the edge.
    open.put_cursor(0..1, EDGE.len()).unwrap();
    open.run(&mut viewing, "tie-point").unwrap();
    let mut write = |text: &str| {
        open.write(&[(0..1, vec![text])], Step::New).unwrap();
        open.put_cursor(0..1, text.len()).unwrap();
        crate::text(&open)
    };
    assert_eq!(
        write("2 24 0 0 0 1 0 0.5"),
        "2 24 0 0 0 1 0 0.5\n3 16 1 0 .5 0 1 0 0 0 0\n0 !LPE VERTEX 1 0 .5\n2 24 1 0 .5 5 5 5"
    );
    // While it is no number, and while a surface would collapse, the others wait.
    assert!(write("2 24 0 0 0 1 0 -").ends_with("2 24 1 0 .5 5 5 5"));
    assert!(write("2 24 0 0 0 0 1 0").ends_with("2 24 1 0 .5 5 5 5"));
    assert!(write("2 24 0 0 0 1 0 -7").ends_with("3 16 1 0 -7 0 1 0 0 0 0\n0 !LPE VERTEX 1 0 -7\n2 24 1 0 -7 5 5 5"));
    open.run(&mut viewing, "undo").unwrap();
    assert!(crate::text(&open).ends_with("2 24 1 0 .5 5 5 5"));
    open.run(&mut viewing, "untie-point").unwrap();
    open.write(&[(0..1, vec!["2 24 0 0 0 9 9 9"])], Step::New).unwrap();
    assert!(crate::text(&open).ends_with("2 24 1 0 .5 5 5 5"));

    // Lines in another order are other lines: the tie ends, also when going back to an order from before it.
    let mut open = editor(&part);
    open.put_cursor(0..1, EDGE.len()).unwrap();
    open.run(&mut viewing, "tie-point").unwrap();
    open.run(&mut viewing, "move-down").unwrap();
    assert!(!open.part().unwrap().ties_point());
    open.put_cursor(1..2, EDGE.len()).unwrap();
    open.run(&mut viewing, "tie-point").unwrap();
    open.run(&mut viewing, "undo").unwrap();
    assert!(!open.part().unwrap().ties_point());

    // Selecting one point is enough, and selecting something else ends it.
    let mut open = editor(&part);
    let point = Vector([Decimal::ONE, Decimal::ZERO, Decimal::ZERO]);
    open.select(Selection::of_points([point])).unwrap();
    assert_eq!(open.part().unwrap().tied_points().len(), 4);
    open.put_cursor(3..4, 6).unwrap();
    assert!(open.part().unwrap().ties_point());
    open.select(Selection::default()).unwrap();
    assert!(!open.part().unwrap().ties_point());
    // Not in a colour, not in a reference.
    open.put_cursor(0..1, 3).unwrap();
    assert_eq!(open.tie_point(None), Err(Problem::NoPoint));
}

/// proves: TXT-023
#[test]
fn formulas_are_worked_out() {
    let calculated = |lines: &str, at: usize| {
        let mut editor = editor(lines);
        editor.put_cursor(at..at + 1, 0).unwrap();
        (editor.calculate().unwrap(), text(&editor))
    };
    assert_eq!(calculated("2  24 1/2.0 7/2 0 (3+1)*2 0 0", 0), (true, "2  24 .5 3 0 8 0 0".into()));
    assert_eq!(calculated("2 24 round(100*sin(rad(30))) 0 0 0 0 0", 0), (true, "2 24 50 0 0 0 0 0".into()));
    let constant = "0 !LPE CONST w = 3\n";
    assert_eq!(calculated(&format!("{constant}2 24 w*2 0 0 0 0 0"), 1).1, format!("{constant}2 24 6 0 0 0 0 0"));
    assert!(calculated("0 !LPE VERTEX 1+1 0 0", 0).1.ends_with("VERTEX 2 0 0"));
    assert!(calculated("0 !LPE DISTANCE 24 1+1 0 0 9 9 9", 0).1.ends_with("DISTANCE 24 2 0 0 9 9 9"));
    assert!(calculated("0 !LPE CSG_CUBOID a 16 1+1 0 0 1 0 0 0 1 0 0 0 1", 0).1.contains("a 16 2 0 0"));
    for plain in [EDGE, "0 1+1", "2 24 x 0 0 0 0 0", ""] {
        assert_eq!(calculated(plain, 0), (false, plain.into()));
    }
}

/// proves: TXT-093 TXT-094 TXT-095 TXT-096 TXT-097 TXT-098 TXT-099 TXT-100
#[test]
fn text_is_found_and_replaced() {
    let mut editor = editor("0 one Two\n0 two äTWO\n0 three");
    let mut query = Query { find: "two".into(), replacement: "twotwo".into(), ..Query::default() };
    let document = editor.part().unwrap().document().clone();
    let mut places = Vec::new();
    let mut from = Span::default();
    while let Some(next) = query.next(&document, from) {
        assert!(query.is_match(&document, next));
        places.push((next.start.line, next.start.column));
        from = next;
    }
    assert_eq!(places, [(0, 6), (1, 2), (1, 8)]);
    // Behind the last one it begins again, in both directions.
    assert_eq!(query.restart(&document), Span::at(0, 0));
    query.backward = true;
    assert_eq!(query.next(&document, from).unwrap().start.column, 2);
    assert_eq!(query.next(&document, Span::at(0, 6)), None);
    assert_eq!(query.restart(&document), Span::at(2, 7));
    query.backward = false;
    query.exact_case = true;
    assert_eq!(query.next(&document, Span::default()), Some(Span::within(1, 2..5)));
    query.exact_case = false;
    let second = document.line_at(1).unwrap().id();
    query.within = Some([second].into());
    assert_eq!(query.next(&document, Span::default()), Some(Span::within(1, 2..5)));

    // Only a match in these lines is replaced, and what was put there isn't found again.
    assert_eq!(editor.replace(&query, Span::within(1, 0..3)).unwrap(), None);
    assert_eq!(editor.replace(&query, Span::within(0, 6..9)).unwrap(), None);
    let placed = editor.replace(&query, Span::within(1, 2..5)).unwrap().unwrap();
    assert_eq!(placed, Span::within(1, 2..8));
    assert_eq!(query.next(editor.part().unwrap().document(), placed), Some(Span::within(1, 11..14)));
    query.within = None;
    assert_eq!(editor.replace_all(&query).unwrap(), 4);
    assert_eq!(text(&editor), "0 one twotwo\n0 twotwotwotwo ätwotwo\n0 three");
    editor.run(&mut Viewing::default(), "undo").unwrap();
    assert_eq!(text(&editor), "0 one Two\n0 twotwo äTWO\n0 three", "all at once are one step");
    // What says the same afterwards is no step.
    let same = Query { find: "one".into(), replacement: "one".into(), ..Query::default() };
    assert_eq!(editor.replace_all(&same), Ok(1));
    editor.run(&mut Viewing::default(), "redo").unwrap();
    assert!(text(&editor).ends_with("twotwotwotwo ätwotwo\n0 three"));
    // The lines to look at are the same ones wherever they are, with what was written between them.
    let mut moving = crate::editor("0 x\n0 first x\n0 second x\n0 third x\n0 x");
    let lines = moving.part().unwrap().document().lines().map(|line| line.id()).collect::<Vec<_>>();
    let query = Query { find: "x".into(), within: Some([lines[1], lines[3]].into()), ..Query::default() };
    moving.write(&[(0..0, vec!["0 x"]), (3..3, vec!["0 new x"])], Step::New).unwrap();
    assert_eq!(moving.replace_all(&query).unwrap(), 4);
    assert_eq!(text(&moving), "0 x\n0 x\n0 first \n0 second \n0 new \n0 third \n0 x");
    moving.write(&[(2..6, vec![])], Step::New).unwrap();
    assert_eq!(query.next(moving.part().unwrap().document(), Span::default()), None);
    // Nothing is found by looking for nothing.
    let nothing = Query { replacement: "123".into(), ..Query::default() };
    assert_eq!((moving.replace(&nothing, Span::at(0, 2)), moving.replace_all(&nothing)), (Ok(None), Ok(0)));

    // A match that only appears by removing another one stays.
    let mut other = crate::editor("0 aabb");
    let query = Query { find: "ab".into(), ..Query::default() };
    assert_eq!((other.replace_all(&query).unwrap(), text(&other)), (1, "0 ab".into()));
}

/// proves: TXT-035a TXT-035
#[test]
fn library_files_can_only_be_looked_at() {
    let mut editor = editor("");
    let document = Document::parse(EDGE);
    editor.open("box.dat", Some(FileKey::new(Layer::Official, "parts/box.dat")), document);
    let query = Query { find: "24".into(), replacement: "25".into(), ..Query::default() };
    assert_eq!(editor.replace_all(&query), Err(Problem::ReadOnly));
    assert_eq!(editor.replace(&query, Span::within(0, 2..4)), Err(Problem::ReadOnly));
    assert_eq!(editor.write(&[(0..1, vec!["0"])], Step::New), Err(Problem::ReadOnly));
    editor.put_cursor(0..1, 6).unwrap();
    let mut viewing = Viewing::default();
    assert_eq!(editor.grab(&viewing), Err(Problem::ReadOnly));
    let writes = ["toggle-comment", "insert-history", "tie-point", "fix-all", "delete"];
    writes.iter().for_each(|id| {
        let _ = editor.run(&mut viewing, id);
    });
    assert_eq!(text(&editor), EDGE);
    assert_eq!(query.next(editor.part().unwrap().document(), Span::default()), Some(Span::within(0, 2..4)));
}

fn suggestions(editor: &Editor, line: &str) -> (usize, Vec<String>) {
    let found = editor.complete(1, line, line.len());
    (found.place.start, found.suggestions.into_iter().map(|suggestion| suggestion.text).collect())
}

/// proves: TXT-115 TXT-116 TXT-117 TXT-118 TXT-119 TXT-120 TXT-121 TXT-122 TXT-123 TXT-124 TXT-127
/// proves: TXT-128 TXT-129 TXT-130 TXT-131 TXT-132 TXT-133 TXT-134 TXT-135 TXT-136 TXT-137 TXT-138 TXT-139 TXT-140
/// proves: TXT-141 TXT-142 TXT-143 TXT-144 TXT-145 TXT-146 TXT-147 TXT-148 TXT-149
#[test]
fn every_line_can_be_composed() {
    let editor = editor("0 !LPE CONST width = 5\n");
    // Nothing has to be known: words that say what a line is for find it.
    for (words, line) in [
        ("author", "0 Author: Ann [ann1]"),
        ("file name", "0 Name: part.dat"),
        ("name", "0 Name: part.dat"),
        ("needs", "0 // Needs work: "),
        ("remark", "0 // "),
        ("licence", "0 !LICENSE Marked with CC0 1.0 : see CAreadme.txt"),
        ("subpart, unof", "0 !LDRAW_ORG Unofficial_Subpart"),
        ("how to", "0 !HELP "),
        ("words", "0 !KEYWORDS "),
        ("options", "0 !CMDLINE "),
        ("history", "0 !HISTORY 2024-12-31 [ann1] "),
        ("note", "0 !LPE TODO "),
        ("single", "0 !LPE VERTEX 0 0 0"),
        ("number", "0 !LPE CONST name = 1"),
        ("0 !category mini", "0 !CATEGORY Minifig Accessory"),
        ("0 bfc", "0 BFC INVERTNEXT"),
        ("0 BFC C", "0 BFC CLIP CW"),
        ("0 BFC CERT", "0 BFC CERTIFY CCW"),
        ("0 !TEXMAP N", "0 !TEXMAP NEXT SPHERICAL 0 0 0 0 0 1 1 0 0 360 180 "),
        ("0 !:", "0 !: "),
        ("background", "0 !LPE PNG 0 0 0 0 0 0 1 1 "),
        ("moved copy", "0 !LPE CSG_TRANSFORM a name 16 0 0 0 1 0 0 0 1 0 0 0 1"),
        ("0 !LPE CSG_M", "0 !LPE CSG_MESH name 16 0 0 0 1 0 0 0 1 0 0 0 1"),
        ("edges of a circle", "0 !LPE CSG_QUALITY 16"),
        ("0 !LPE CSG_U", "0 !LPE CSG_UNIFY_EPSILON 0.1"),
        ("0 !LPE CSG_EX", "0 !LPE CSG_EXTRUDE name 16 0 0 0 1 0 0 0 1 0 0 0 1"),
    ] {
        let (start, found) = suggestions(&editor, words);
        assert!(start == 0 || !words.starts_with('0'), "{words}");
        assert!(found.iter().any(|text| text == line), "{words}: {found:?}");
    }
    // Every line that calculates with solids is offered as it is written, and is read as what it says.
    for solid in ldraw::Solid::usual() {
        let line = solid.to_string();
        assert!(suggestions(&editor, &line[..line.len() - 1]).1.contains(&line), "{line}");
        let document = Document::parse(&line);
        assert!(matches!(document.line_at(0).unwrap().meaning(), ldraw::Meaning::Solid(read) if **read == solid));
    }
    // What is offered as a whole line is understood as one.
    for line in suggestions(&editor, "").1 {
        let line = if ["0 !TEXMAP", "0 !LPE PNG"].iter().any(|begin| line.starts_with(begin)) && line.ends_with(' ') {
            line + "a.png"
        } else {
            line
        };
        let line = if line.starts_with("1 ") { line + "a.dat" } else { line };
        let document = Document::parse(&line);
        assert!(!matches!(document.line_at(0).unwrap().meaning(), ldraw::Meaning::Faulty(_)), "{line}");
    }
    assert_eq!(suggestions(&editor, "4 bri"), (2, vec!["4".into()]));
    assert_eq!(suggestions(&editor, "2 24 wi"), (5, vec!["width".into()]));
    let twice = self::editor("0 !LPE CONST w = 5\n0 !LPE CONST w = 7\n").complete(2, "2 24 w", 6).suggestions;
    assert_eq!(twice.iter().map(|constant| &*constant.about).collect::<Vec<_>>(), ["7"]);
    // All of the word or line at the cursor gives way, wherever in it the cursor is.
    let written = |text: &str, wanted: &str| {
        let (before, after) = text.split_once('|').unwrap();
        let text = [before, after].concat();
        let found = editor.complete(1, &text, before.len());
        let chosen = found.suggestions.iter().find(|suggestion| suggestion.text.starts_with(wanted)).unwrap();
        let mut text = text;
        text.replace_range(found.place, &chosen.text);
        text
    };
    let reference = "1 16 0 0 0 1 0 0 0 1 0 0 0 1 ";
    assert_eq!(written(&format!("{reference}bo|xes.dat"), "box"), format!("{reference}box.dat"));
    assert_eq!(written(&format!("{reference}|boxes.dat"), "box"), format!("{reference}box.dat"));
    assert_eq!(written("2 |24 0 0 0 1 0 0", "4"), "2 4 0 0 0 1 0 0");
    assert_eq!(written("0 BFC CERTIFY |CCW", "0 BFC CERTIFY CCW"), "0 BFC CERTIFY CCW");
    assert_eq!(written("0 BFC CERT|IFY CCW", "0 BFC CERTIFY CW"), "0 BFC CERTIFY CW");
    assert_eq!(written("0 // |what is said", "0 // Needs"), "0 // Needs work: what is said");
    assert_eq!(written("0 !KEYW|ORDS tyre", "0 !KEYWORDS"), "0 !KEYWORDS tyre");
    let reference = "1 16 0 0 0 1 0 0 0 1 0 0 0 1 bo";
    assert_eq!(
        suggestions(&editor, reference),
        (29, vec!["box.dat".into(), "4-4box.dat".into(), "s\\box2.dat".into()])
    );
}

/// proves: TXT-090 TXT-086 TXT-087 INT-365 TXT-088
#[test]
fn issues_are_told_shown_and_fixed() {
    let mut editor = editor(&[EDGE, EDGE, "2 4 0 0 0 5 5 5", BOX, BOX].join("\n"));
    editor.update_library(|library| library.clear(Layer::Official));
    let issues = editor.issues();
    let copies: Vec<_> = issues.iter().filter(|issue| issue.kind == IssueKind::Copy).cloned().collect();
    assert_eq!(
        editor.describe(&copies),
        "line 2     : The same is already on line 1\r\nline 5     : The same is already on line 4\r\n"
    );
    assert!(editor.describe(&issues).starts_with(" - There is no "));
    editor.inspect(&copies).unwrap();
    assert_eq!(editor.part().unwrap().selection().lines.len(), 2);
    let missing: Vec<_> = issues.iter().filter(|issue| issue.kind == IssueKind::EdgeColour).cloned().collect();
    assert_eq!((editor.fix(&missing), editor.fix(&missing)), (Ok(1), Ok(1)));
    editor.run(&mut Viewing::default(), "undo").unwrap();
    // The missing file would be thrown away, so it stays while something else can be fixed.
    editor.run(&mut Viewing::default(), "fix-lines").unwrap();
    assert_eq!(text(&editor), [EDGE, "2 4 0 0 0 5 5 5", BOX].join("\n"));
    editor.put_cursor(1..2, 0).unwrap();
    let done = editor.run(&mut Viewing::default(), "fix-lines").unwrap();
    assert_eq!(done.message.as_deref(), Some("1 problem fixed"));
    assert!(text(&editor).contains("2 24 0 0 0 5 5 5"));
    editor.run(&mut Viewing::default(), "fix-all").unwrap();
    let left: Vec<_> = editor.issues().iter().map(|issue| issue.kind).collect();
    assert_eq!(left, [IssueKind::MissingFile]);
    editor.run(&mut Viewing::default(), "undo").unwrap();
    assert!(!text(&editor).contains("0 Title"), "one step takes back all of them");
}

/// Without the corner that it has twice, the first face is the same as the second one.
#[test]
fn fixing_all_goes_on_with_what_a_repair_brings_up() {
    let mut editor = editor(&["4 16 1 0 0 0 1 0 0 0 0 0 0 0", FACE].join("\n"));
    editor.run(&mut Viewing::default(), "fix-all").unwrap();
    assert_eq!(editor.issues().to_vec(), []);
    assert_eq!(text(&editor).matches(FACE).count(), 1);
    editor.run(&mut Viewing::default(), "undo").unwrap();
    assert!(text(&editor).starts_with("4 16"), "one step takes back all of it");
}

/// Nobody is made up: without a name the line of the author stays missing until there is one.
#[test]
fn signs_only_with_a_real_name() {
    let mut editor = editor(FACE);
    editor.author = Author::default();
    let fix_all = |editor: &mut Editor| editor.run(&mut Viewing::default(), "fix-all").map(|_| ());
    assert_eq!(fix_all(&mut editor), Ok(()));
    assert!(text(&editor).contains("0 !LICENSE") && !text(&editor).contains("0 Author:"), "{}", text(&editor));
    assert_eq!(fix_all(&mut editor), Err(Problem::NoName));
    editor.author.name = "Ann".into();
    assert_eq!(fix_all(&mut editor), Ok(()));
    assert!(text(&editor).contains("0 Author: Ann\n"), "{}", text(&editor));
}

/// proves: GEA-040 TXT-074 TXT-075
#[test]
fn text_lines_are_selected_in_the_part_and_can_be_moved() {
    let mut editor = editor(&["0 a", EDGE, FACE, "0 !LPE VERTEX 5 5 5", BOX].join("\n"));
    editor.put_cursor(0..4, 0).unwrap();
    assert_eq!(editor.part().unwrap().selection().lines.len(), 3);
    let viewing = Viewing::default();
    assert!(!viewing.handling.takes_neighbours);
    editor.put_cursor(1..2, 0).unwrap();
    let ten = Decimal::new(10, 0);
    editor.grab(&viewing).unwrap();
    editor.drag(&Placement::at(Vector([ten, Decimal::ZERO, Decimal::ZERO]))).unwrap();
    editor.release();
    assert_eq!(text(&editor).lines().nth(1), Some("2 24 10 0 0 11 0 0"));
    editor.grab(&viewing).unwrap();
    let turn = Matrix([[0, -1, 0], [1, 0, 0], [0, 0, 1]].map(|row| Vector(row.map(|value| Decimal::new(value, 0)))));
    editor.drag(&Placement { matrix: turn, offset: Vector::ZERO }).unwrap();
    editor.release();
    assert_eq!(text(&editor), ["0 a", "2 24 0 10 0 0 11 0", FACE, "0 !LPE VERTEX 5 5 5", BOX].join("\n"));
}

/// proves: GEA-177 GEA-179
#[test]
fn commands_follow_lines_that_a_tool_moved() {
    let mut editor = editor(&[FACE, "3 4 5 5 5 6 6 6 9 9 1", EDGE].join("\n"));
    editor.put_cursor(2..3, 0).unwrap();
    editor.run(&mut Viewing::default(), "sort").unwrap();
    let job = editor.job().unwrap();
    editor.answer(job.run(&|_| {})).unwrap();
    editor.apply_tool().unwrap();
    editor.run(&mut Viewing::default(), "toggle-comment").unwrap();
    assert_eq!(text(&editor), [&format!("0 // {EDGE}"), FACE, "3 4 5 5 5 6 6 6 9 9 1"].join("\n"));
}

#[test]
fn a_tool_that_refused_is_only_asked_again_once_something_changed() {
    let mut editor = editor(EDGE);
    editor.run(&mut Viewing::default(), "round").unwrap();
    let job = editor.job().unwrap();
    editor.answer(job.run(&|_| {})).unwrap();
    assert!(editor.apply_tool().is_err(), "nothing is selected");
    assert!(editor.job().is_none());
    editor.put_cursor(0..1, 0).unwrap();
    assert!(editor.job().is_some());
}

/// proves: INT-151 TXT-079 TXT-083 INT-329 TXT-101
#[test]
fn parts_and_their_lines_are_shown() {
    let mut editor = editor(&[EDGE, "0 a", FACE, "2 24 7 7 7 8 8 8"].join("\n"));
    let mut viewing = Viewing::default();
    viewing.places.text = false;
    viewing.writing.tab = Tab::Problems;
    let point = Vector([Decimal::ONE, Decimal::ZERO, Decimal::ZERO]);
    editor.select(Selection::of_points([point])).unwrap();
    let mut shown = || {
        editor.run(&mut viewing, "show-in-text").unwrap();
        assert!(viewing.places.text && viewing.writing.tab == Tab::Text);
        viewing.writing.show.take().unwrap().spans[0].start.line
    };
    assert_eq!([shown(), shown(), shown()], [0, 2, 0]);

    let first = editor.part().unwrap().id();
    let second = editor.open("second.dat", None, Document::parse(EDGE));
    let third = editor.open("third.dat", None, Document::parse(EDGE));
    let ids = |editor: &Editor| editor.parts().iter().map(editor::Part::id).collect::<Vec<_>>();
    editor.move_part(third, 0);
    assert_eq!((ids(&editor), editor.part().unwrap().id()), (vec![third, first, second], third));
    editor.show(first);
    editor.move_part(first, 2);
    assert_eq!((ids(&editor), editor.part().unwrap().id()), (vec![third, second, first], first));
    // A part with changes can be brought back with its history.
    editor.write(&[(0..1, vec!["0 changed"])], Step::New).unwrap();
    editor.close(first);
    assert_eq!(ids(&editor), [third, second]);
    editor.run(&mut viewing, "reopen").unwrap();
    assert_eq!(text(&editor).lines().next(), Some("0 changed"));
    editor.run(&mut viewing, "undo").unwrap();
    assert_eq!(text(&editor).lines().next(), Some(EDGE));
    editor.close(first);
    assert!(!editor.can_reopen());
}

/// proves: FMT-088a FMT-088
#[test]
fn typing_can_be_undone_step_by_step() {
    let mut editor = editor("0 a");
    editor.write(&[(0..1, vec!["0 ab"])], Step::New).unwrap();
    editor.write(&[(0..1, vec!["0 abc"])], Step::Same).unwrap();
    editor.write(&[(0..1, vec!["0 abc", "0 d"])], Step::New).unwrap();
    editor.set_header(HeaderField::Author, &["Ann".into()]).unwrap();
    let mut viewing = Viewing::default();
    let mut texts = Vec::new();
    while editor.part().unwrap().is_changed() {
        editor.run(&mut viewing, "undo").unwrap();
        texts.push(text(&editor));
    }
    assert_eq!(texts, ["0 abc\n0 d", "0 abc", "0 a"]);
    for _ in 0..3 {
        editor.run(&mut viewing, "redo").unwrap();
    }
    assert!(text(&editor).contains("0 Author: Ann"));
}

/// What is only for the next line goes with that line, and nothing gets between them.
#[test]
fn lines_move_with_what_is_said_about_them() {
    let inside_out = format!("0 BFC INVERTNEXT\n{BOX}");
    let mut editor = editor(&["0 a", EDGE, &inside_out, FACE].join("\n"));
    let mut run = |line: usize, command: &str| {
        editor.put_cursor(line..line + 1, 0).unwrap();
        editor.run(&mut Viewing::default(), command).unwrap();
        text(&editor)
    };
    assert_eq!(run(3, "move-up"), ["0 a", &inside_out, EDGE, FACE].join("\n"));
    assert_eq!(run(3, "move-up"), ["0 a", EDGE, &inside_out, FACE].join("\n"), "over both");
    assert_eq!(run(2, "move-down"), ["0 a", EDGE, FACE, &inside_out].join("\n"));
    assert_eq!(run(2, "move-down"), ["0 a", EDGE, &inside_out, FACE].join("\n"));
}

/// A line of the header brings an empty line around it if it needs one, and takes it along again.
#[test]
fn an_emptied_field_leaves_no_gap() {
    let part = "0 Part\n0 !LICENSE x\n\n0 !HELP one\n0 !HELP two\n\n0 BFC CERTIFY CCW\n\n0 !KEYWORDS a\n0 !CMDLINE -c1";
    let mut editor = editor(part);
    editor.set_header(HeaderField::Help, &["one".into()]).unwrap();
    assert_eq!(text(&editor), part.replace("0 !HELP two\n", ""));
    editor.set_header(HeaderField::Help, &[]).unwrap();
    assert_eq!(text(&editor), part.replace("0 !HELP one\n0 !HELP two\n\n", ""));
    editor.set_header(HeaderField::Help, &["one".into(), "two".into()]).unwrap();
    assert_eq!(text(&editor), part);
    editor.set_header(HeaderField::Keywords, &[]).unwrap();
    assert_eq!(text(&editor), part.replace("0 !KEYWORDS a\n", ""), "the others of its block stay where they are");
}
