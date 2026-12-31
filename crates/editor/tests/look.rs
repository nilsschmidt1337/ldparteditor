//! Colours as they are typed and listed, and the small pictures of basic forms.

use std::collections::BTreeSet;

use editor::{Cell, Editor, Gallery, Problem, Settings, Theme, TypedColour, Viewing, colour_table, read_colour};
use ldraw::{Colour, Document, FileKey, Layer, Palette};
use tools::Selection;
use viewport::{Area, Camera, Frame, Scene};

const COLOURS: &str = "\
0 !COLOUR Black CODE 0 VALUE #1B2A34 EDGE #808080
0 !COLOUR Red CODE 4 VALUE #B40000 EDGE #333333
0 !COLOUR Blue CODE 1 VALUE #1E5AA8 EDGE #333333
0 !COLOUR red CODE 21 VALUE #B40001 EDGE #333333
0 !COLOUR Trans_Clear CODE 47 VALUE #FCFCFC EDGE #C3C3C3 ALPHA 128";

/// proves: INT-304
#[test]
fn three_digits_name_a_colour() {
    let palette = Palette::read(COLOURS);
    let mut typed = TypedColour::default();
    let mut press = |digits: &str| digits.chars().filter_map(|digit| typed.press(digit, &palette)).collect::<Vec<_>>();
    assert_eq!(press("004"), [4]);
    assert_eq!(press("0470"), [47], "the next number begins at once");
    assert_eq!(press("99"), [0_u32; 0], "099 is no colour");
    assert_eq!(press("00"), [0_u32; 0]);
    assert!(typed.clear(), "Esc forgets both digits");
    assert!(!typed.clear());
    assert_eq!("001".chars().filter_map(|digit| typed.press(digit, &palette)).collect::<Vec<_>>(), [1]);
}

/// proves: ADD-002
#[test]
fn any_mixture_is_a_colour() {
    assert_eq!(read_colour("#1a2B3c"), Some(Colour::Direct([0x1A, 0x2B, 0x3C])));
    assert_eq!(read_colour(" 0x21A2B3C"), read_colour("#1a2b3c"));
    assert_eq!(read_colour("4"), Some(Colour::Code(4)));
    assert_eq!(read_colour("#12"), None);

    let mut editor = Editor::new();
    let part = editor.open("a.dat", None, Document::parse("0 Title\n  1  16 0 0 0 1 0 0 0 1 0 0 0 1 a.dat\n0 4 5"));
    editor.show(part);
    let lines: BTreeSet<_> =
        editor.part().into_iter().flat_map(|part| part.document().lines()).map(|line| line.id()).collect();
    assert!(editor.select(Selection::of_lines(lines)).is_ok());
    assert!(editor.colour_selection(Colour::Direct([0x1A, 0x2B, 0x3C])).is_ok());
    let texts: Vec<_> =
        editor.part().into_iter().flat_map(|part| part.document().lines()).map(|line| line.text()).collect();
    assert_eq!(texts, ["0 Title", "  1  0x21A2B3C 0 0 0 1 0 0 0 1 0 0 0 1 a.dat", "0 4 5"]);
}

/// proves: TXT-076 TXT-078
#[test]
fn the_lines_of_the_text_cursor_get_a_colour() {
    let mut editor = Editor::new();
    let text = "0 Title\n2 24 0 0 0 1 0 0\n0 // between\n3 16 0 0 0 1 0 0 0 0 1\n3 16 0 0 0 1 0 0 0 1 0";
    editor.open("a.dat", None, Document::parse(text));
    let texts = |editor: &Editor| -> Vec<String> {
        let lines = editor.part().into_iter().flat_map(|part| part.document().lines());
        lines.map(|line| line.text().to_owned()).collect()
    };
    assert!(editor.put_cursor(1..4, 3).is_ok());
    assert!(editor.colour_selection(Colour::Code(4)).is_ok());
    let red = ["0 Title", "2 4 0 0 0 1 0 0", "0 // between", "3 4 0 0 0 1 0 0 0 0 1", "3 16 0 0 0 1 0 0 0 1 0"];
    assert_eq!(texts(&editor), red);
    assert!(editor.colour_selection(Colour::Direct([255, 136, 0])).is_ok(), "the same lines are still selected");
    assert_eq!(texts(&editor)[1], "2 0x2FF8800 0 0 0 1 0 0");
    assert!(editor.run(&mut Viewing::default(), "undo").is_ok());
    assert_eq!(texts(&editor), red, "each colour is one step");
    assert!(editor.run(&mut Viewing::default(), "undo").is_ok());
    assert_eq!(texts(&editor).join("\n"), text);

    let official = FileKey::new(Layer::Official, "parts/b.dat");
    editor.open("b.dat", Some(official), Document::parse("4 16 0 0 0 1 0 0 1 1 0 0 1 0"));
    assert!(editor.put_cursor(0..1, 0).is_ok());
    assert_eq!(editor.colour_selection(Colour::Code(4)), Err(Problem::ReadOnly));
}

/// proves: ADD-004
#[test]
fn the_table_has_every_name_once() {
    let palette = Palette::read(COLOURS);
    let table: Vec<_> =
        colour_table(&palette).into_iter().map(|(code, paint)| (code, paint.name.replace('_', " "))).collect();
    let expected = [(0, "Black"), (1, "Blue"), (4, "Red"), (47, "Trans Clear")];
    assert_eq!(table, expected.map(|(code, name)| (code, name.to_owned())));
}

/// proves: RND-110 RND-112
#[test]
fn pictures_are_turned_and_zoomed_together() {
    let mut settings = Settings::default();
    let apart = settings.thumbnail_distance();
    assert!((apart - 110.3).abs() < 0.1, "about 110 points at the usual size, not {apart}");
    settings.thumbnail_turn = [0.0, 0.0];
    settings.turn_thumbnails(-apart / 2.0, apart / 4.0);
    let [across, up] = settings.thumbnail_turn;
    assert!((across - 90.0).abs() < 1e-9 && (up - 45.0).abs() < 1e-9, "{across} {up}");
    settings.turn_thumbnails(-3.0 * apart, 0.0);
    assert!((settings.thumbnail_turn[0] + 90.0).abs() < 1e-9, "one and a half turns more");

    settings.zoom_thumbnails(1);
    assert!((settings.thumbnail_distance() / apart - 10_f64.powf(0.1)).abs() < 1e-12);
    settings.zoom_thumbnails(100);
    assert_eq!(settings.thumbnail_zoom, 20);
    settings.zoom_thumbnails(-100);
    assert_eq!(settings.thumbnail_zoom, 3);
}

/// proves: RND-110
#[test]
fn every_picture_stays_in_its_cell_however_it_is_turned() {
    let mut editor = Editor::new();
    editor.set_palette(Palette::read(COLOURS));
    let file = |name: &str| FileKey::new(Layer::Official, &format!("p/{name}"));
    editor.update_library(|library| {
        library.insert(file("far.dat"), Document::parse("0 Far\n4 16 900 0 0 1000 0 0 1000 70 9 900 70 9"));
        library.insert(file("near.dat"), Document::parse("0 Near\n1 16 5 5 5 .01 0 0 0 .01 0 0 0 .01 far.dat"));
        library.list(file("later.dat"));
    });
    let cells: Vec<Cell> = ["far.dat", "near.dat", "later.dat", "nowhere.dat"]
        .iter()
        .enumerate()
        .map(|(at, name)| Cell { name: (*name).into(), middle: [50.0 + 100.0 * at as f64, 40.0], size: 60.0 })
        .collect();
    let mut gallery = Gallery::default();
    for turn in [[0.0, 0.0], [30.0, 25.0], [-120.0, 80.0]] {
        let area = Area { width: 400.0, height: 100.0, ..Area::default() };
        let frame = Frame { camera: Camera::turned(turn[0], turn[1]), area };
        let missing = gallery.refresh(&cells, &frame, &editor, Colour::Code(4));
        assert_eq!(missing, BTreeSet::from([file("later.dat")]));
        let seen: Vec<_> = gallery.scene().points(&Scene::SHAPES).map(|point| frame.project(point)).collect();
        assert_eq!(seen.len(), 8);
        for (at, points) in seen.chunks(4).enumerate() {
            let middle = 50.0 + 100.0 * at as f64;
            let reach = points.iter().map(|point| (point[0] - middle).hypot(point[1] - 40.0)).fold(0.0, f64::max);
            assert!(reach < 30.0, "{turn:?}: picture {at} reaches {reach}");
        }
        let view = gallery.view(frame, &Theme::LIGHT);
        assert!(view.look.patterns.is_empty() && view.own.is_empty(), "nothing is around the pictures");
    }
}
