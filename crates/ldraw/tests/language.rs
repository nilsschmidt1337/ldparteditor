//! What every kind of line means for the lines around it.

#![allow(clippy::unwrap_used, clippy::panic, reason = "a test may stop")]

use decimal::Decimal;
use ldraw::{
    Change, Colour, DEEPEST, Document, Edit, Fault, FileKey, Finish, Flattened, Found, Layer, Library, Meaning,
    Outline, Palette, ShapeKind, flatten,
};
use mesh::{Matrix, Placement, Vector};

const FACE: &str = "3 16 0 0 0 1 0 0 0 1 0";

fn meaning(line: &str) -> Meaning {
    Document::parse(line).line_at(0).unwrap().meaning().clone()
}

/// What a line says when it is written again, or why it can't be used.
fn written(text: &str, position: usize) -> String {
    match Document::parse(text).line_at(position).unwrap().meaning() {
        Meaning::Shape(shape) => shape.to_string(),
        Meaning::Reference(reference) => reference.to_string(),
        Meaning::Constant(constant) => constant.value.clone(),
        other => format!("{other:?}"),
    }
}

fn library(files: &[(Layer, &str, &str)]) -> Library {
    let mut library = Library::default();
    for (layer, path, text) in files {
        library.insert(FileKey::new(*layer, path), Document::parse(text));
    }
    library
}

fn flat(text: &str, library: &Library) -> Flattened {
    flatten(&Document::parse(text), None, library)
}

/// How a face behind some lines is seen: whether its corners go clockwise, and whether its back is left out.
fn face_after(lines: &str) -> (Option<bool>, bool) {
    let outline = Outline::new(&Document::parse(&format!("{lines}\n{FACE}")));
    let item = outline.items.last().unwrap();
    (item.clockwise, item.clipped)
}

/// proves: FMT-001 FMT-002 FMT-003 FMT-004 FMT-031
#[test]
fn the_first_word_tells_the_kind_of_line() {
    assert!(matches!(meaning(""), Meaning::Blank));
    assert!(matches!(meaning(" \t "), Meaning::Blank));
    for line in ["0", "0 any text", "  0 // Inlined: x", "0 !UNKNOWN 1 2", "0 BFC", "0 BFC CERTIFY", "0 bfc ccw"] {
        assert!(matches!(meaning(line), Meaning::Comment), "{line}");
    }
    assert!(matches!(meaning("0 STEP"), Meaning::Step));
    assert!(matches!(meaning("0 STEP 2"), Meaning::Comment));
    for kind in 6..=9 {
        assert!(matches!(meaning(&format!("{kind} 1 2")), Meaning::Faulty(Fault::UnknownType(is)) if is == kind));
    }
    for line in ["12 1", "x", "00 a", "-1 2", "// a"] {
        assert!(matches!(meaning(line), Meaning::Faulty(Fault::NoType)), "{line}");
    }
    // A step ends a picture, and nothing of a faulty line is drawn.
    let part = format!("0 !TEXMAP START PLANAR 0 0 0 1 0 0 0 1 0 a.png\n{FACE}\n0 STEP\n{FACE}\n7 {FACE}");
    let outline = Outline::new(&Document::parse(&part));
    assert_eq!(outline.items.iter().map(|item| item.texture.is_some()).collect::<Vec<_>>(), [true, false]);
}

/// proves: FMT-005 FMT-005a FMT-005b FMT-005c
#[test]
fn references_find_their_file() {
    let one = |x: i32| format!("2 24 {x} 0 0 {x} 1 0");
    let files = [
        (Layer::Official, "parts/a.dat", one(1)),
        (Layer::Unofficial, "p/a.dat", one(2)),
        (Layer::Project, "parts/s/a.dat", one(3)),
        (Layer::Beside, "a.dat", one(4)),
        (Layer::Official, "parts/s/only.dat", one(5)),
        (Layer::Official, "p/48/disc.dat", one(6)),
    ];
    let files: Vec<_> = files.iter().map(|(layer, path, text)| (*layer, *path, &**text)).collect();
    let mut library = library(&files);
    let place = |library: &Library, name: &str| match library.find(name) {
        Found::Here(file, _) => format!("{:?} {}", file.layer, file.path),
        other => format!("{other:?}"),
    };
    for (left, best) in [
        (Layer::Beside, "Beside a.dat"),
        (Layer::Unofficial, "Unofficial p/a.dat"),
        (Layer::Official, "Official parts/a.dat"),
    ] {
        assert_eq!(place(&library, "A.DAT"), best);
        library.clear(left);
    }
    assert_eq!(place(&library, "s\\a.dat"), "Project parts/s/a.dat");

    let library = self::library(&files);
    assert_eq!(place(&library, "S\\Only.dat"), "Official parts/s/only.dat");
    assert_eq!(place(&library, "48\\disc.dat"), "Official p/48/disc.dat");
    assert_eq!(place(&library, "nowhere.dat"), "Missing");

    // The rows of the matrix are x, y and z of the outside; the name keeps its spelling.
    let line = "1 4 10 20 30 1 0 0 0 0 -1 0 1 0 S\\Only.dat";
    let part = flat(line, &library);
    assert_eq!(part.shapes[0].shape.to_string(), "2 4 15 20 30 15 20 31".replace("2 4", "2 24"));
    assert_eq!(written(line, 0), line);
    for (line, fault) in [
        ("1 x 0 0 0 1 0 0 0 1 0 0 0 1 a.dat", Fault::Colour),
        ("1 16 0 0 0 1 0 0 0 1 0 0 0 z a.dat", Fault::Number),
        ("1 16 0 0 0 1 0 0 0 1 0 0 0 1 s/a.dat", Fault::Slash),
        ("1 16 0 0 0 1 0 0 0 1 0 0 0 0 a.dat", Fault::Flattened),
        ("1 16 0 0 0 1 0 0 0 1 0 0 0 1", Fault::WordCount { found: 14, needed: 15 }),
    ] {
        assert!(matches!(meaning(line), Meaning::Faulty(is) if is == fault), "{line}");
    }

    // What is worked on counts, not what is on the disk.
    let mut library = library;
    library.insert(FileKey::new(Layer::Official, "parts/s/only.dat"), Document::parse(&one(9)));
    assert_eq!(flat("1 16 0 0 0 1 0 0 0 1 0 0 0 1 s\\only.dat", &library).shapes[0].shape.to_string(), one(9));
}

/// proves: FMT-005e
#[test]
fn files_go_down_only_so_far() {
    let mut files = library(&[(Layer::Official, "parts/0.dat", FACE)]);
    for depth in 1..=DEEPEST {
        let text = format!("1 16 0 0 0 1 0 0 0 1 0 0 0 1 {}.dat", depth - 1);
        files.insert(FileKey::new(Layer::Official, &format!("parts/{depth}.dat")), Document::parse(&text));
    }
    let shapes = |depth: usize| flat(&format!("1 16 0 0 0 1 0 0 0 1 0 0 0 1 {depth}.dat"), &files).shapes.len();
    assert_eq!((shapes(DEEPEST - 1), shapes(DEEPEST)), (1, 0));
}

#[test]
fn numbers_too_large_to_be_drawn_take_nothing_else_along() {
    let far = "1e39";
    for line in [
        format!("2 24 0 0 0 {far} 0 0"),
        format!("3 16 0 8 0 {far} 8 0 0 8 {far}"),
        format!("1 16 0 -{far} 0 1 0 0 0 1 0 0 0 1 0.dat"),
        format!("1 16 0 0 0 1 0 0 0 {far} 0 0 0 1 0.dat"),
        format!("0 !: 2 24 0 0 0 {far} 0 0"),
        format!("0 !LPE VERTEX {far} 0 0"),
        format!("0 !LPE CSG_CUBOID a 4 0 0 0 {far} 0 0 0 10 0 0 0 10"),
    ] {
        let meaning = meaning(&line);
        let drawn = if let Meaning::Textured(inner) = &meaning { inner } else { &meaning };
        assert!(matches!(drawn, Meaning::Faulty(Fault::TooFar)), "{line}");
        assert_eq!(Document::parse(&line).text(), line);
    }
    assert!(matches!(meaning("2 24 0 0 0 -1000000 0 1e6"), Meaning::Shape(_)));
    // Files that make each other larger end where their content would be too far away.
    let mut files = library(&[(Layer::Official, "parts/0.dat", FACE)]);
    for depth in 1..4 {
        let text = format!("1 16 0 0 0 1000 0 0 0 1000 0 0 0 1000 {}.dat", depth - 1);
        files.insert(FileKey::new(Layer::Official, &format!("parts/{depth}.dat")), Document::parse(&text));
    }
    let shapes = |depth: usize| flat(&format!("1 16 0 0 0 1 0 0 0 1 0 0 0 1 {depth}.dat"), &files).shapes.len();
    assert_eq!((shapes(2), shapes(3)), (1, 0));
}

/// proves: FMT-006 FMT-007 FMT-008 FMT-009
#[test]
fn shapes_have_as_many_points_as_their_type_says() {
    for (line, kind) in [
        ("2 24 0 0 0 1 0 0", ShapeKind::Line),
        ("3 16 0 0 0 1 0 0 0 1 0", ShapeKind::Triangle),
        ("4 16 0 0 0 1 0 0 1 1 0 0 1 0", ShapeKind::Quad),
        ("5 24 0 0 0 1 0 0 0 1 0 0 -1 0", ShapeKind::Conditional),
    ] {
        assert!(matches!(meaning(line), Meaning::Shape(shape) if shape.kind() == kind), "{line}");
        for wrong in [format!("{line} 0"), line.rsplit_once(' ').unwrap().0.to_owned()] {
            assert!(matches!(meaning(&wrong), Meaning::Faulty(Fault::WordCount { .. })), "{wrong}");
        }
    }
    for line in ["2 24 1 1 1 1 1 1.00001", "5 24 0 0 0 0 0 0 1 1 1 2 2 2"] {
        assert!(matches!(meaning(line), Meaning::Faulty(Fault::SameEnds)), "{line}");
    }
    // Faces with a mistake stay, so that they can be seen and repaired.
    for line in ["3 16 0 0 0 1 0 0 2 0 0", "3 16 0 0 0 0 0 0 1 0 0", "4 16 0 0 0 1 0 0 0 1 0 1 1 0"] {
        assert!(matches!(meaning(line), Meaning::Shape(_)), "{line}");
    }
}

/// proves: FMT-010 FMT-010a FMT-010b FMT-016a
#[test]
fn numbers_are_read_exactly_and_written_short() {
    let line = "4 0x2ff00aa .5 1. +1.5 1e2 -3E-4 0.50 -0.5 -0 007 1.2300 123456.78901234567890125 -.0";
    assert_eq!(written(line, 0), "4 0x2FF00AA .5 1 1.5 100 -.0003 .5 -.5 0 7 1.23 123456.78901234567890125 0");
    // Every digit of a reference stays, and its matrix loses what rounding left there.
    let line = "1 16 1.123456789012345678901234567890123456 0 0 1.99990001 0 0 0 .99995 0 0 0 1.2345000012 a.dat";
    assert!(written(line, 0).ends_with("0 0 2 0 0 0 1 0 0 0 1.2345 a.dat"), "{}", written(line, 0));
    for word in ["1,5", "1.2.3", "x", "--1", "1e", ""] {
        let line = format!("2 24 0 0 0 1 0 {word}");
        assert!(matches!(meaning(&line), Meaning::Faulty(_)), "{line}");
    }
    // Lines that nobody changes keep their text.
    let before = Document::parse("2 24 0.500 0 0 1 0 0\n0 a");
    let edit = Edit::from_iter([Change::Replace(before.line_at(1).unwrap().id(), "0 b".into())]);
    assert_eq!(before.apply(&edit).unwrap().document.text(), "2 24 0.500 0 0 1 0 0\n0 b");
}

/// proves: FMT-010c
#[test]
fn a_moved_file_never_gets_flat() {
    let Meaning::Reference(reference) = meaning("1 16 1 2 3 1 0 0 0 1 0 0 0 1 a.dat") else { panic!("no reference") };
    let scaled = |x: &str, y: &str, z: &str| {
        let [x, y, z] = [x, y, z].map(|factor| factor.parse::<Decimal>().unwrap());
        let zero = Decimal::ZERO;
        let matrix = Matrix([Vector([x, zero, zero]), Vector([zero, y, zero]), Vector([zero, zero, z])]);
        reference.moved(&Placement { matrix, ..Placement::default() }).to_string()
    };
    assert_eq!(scaled("2", "0", "1"), "1 16 2 0 3 2 0 0 0 1 0 0 0 1 a.dat");
    assert_eq!(scaled("2", ".00001", ".001"), "1 16 2 .00002 .003 2 0 0 0 1 0 0 0 .001 a.dat");
}

/// proves: FMT-011 FMT-017 FMT-048 FMT-048a FMT-049
#[test]
fn constants_stand_for_numbers_and_colours() {
    let part =
        "0 !LPE CONST w = 1.0/4\n0 !LPE CONST red = 0x2FF0000\n0 !LPE CONST text = foo\n0 !LPE CONST v = 2*w+PI*0";
    let after = |line: &str| written(&format!("{part}\n{line}"), 4);
    assert_eq!(after("2 red w 0 0 -w 0 0"), "2 0x2FF0000 .25 0 0 -.25 0 0");
    assert_eq!(after("1 red v 0 0 1 0 0 0 1 0 0 0 1 a.dat"), "1 0x2FF0000 .5 0 0 1 0 0 0 1 0 0 0 1 a.dat");
    assert_eq!(after("0 !LPE VERTEX w -w v"), "0 !LPE VERTEX .25 -.25 .5");
    assert_eq!(after("2 24 text 0 0 1 0 0"), "Faulty(Number)");
    assert_eq!(after("2 24 unknown 0 0 1 0 0"), "Faulty(Number)");
    assert_eq!(after("2 unknown 0 0 0 1 0 0"), "Faulty(Colour)");
    assert_eq!(after("0 !TEXMAP START PLANAR w 0 0 1 0 0 0 1 0 a.png"), "Faulty(Texture)");

    let value = |formula: &str| written(&format!("0 !LPE CONST a = {formula}"), 0);
    let formulas = [
        ("1/3", "0"),
        ("7/2", "3"),
        ("1.0/3", ".3333333333333333"),
        ("(1+2)*3-4", "5"),
        ("sqrt(16)+abs(-2)", "6"),
        ("sin(rad(90))", "1"),
        ("deg(PI)", "180"),
        ("round(2.6)", "3"),
        ("foo", "foo"),
    ];
    for (formula, expected) in formulas {
        assert_eq!(value(formula), expected, "{formula}");
    }
    for line in ["0 !LPE CONST 1a = 2", "0 !LPE CONST a=2", "0 !LPE CONST a = 2 + 3", "0 !LPE CONST CCW = 2"] {
        assert!(matches!(meaning(line), Meaning::Faulty(Fault::Command)), "{line}");
    }
    // They belong to their file: neither the files it uses nor other open ones know them.
    let library = library(&[(Layer::Official, "parts/a.dat", "2 24 w 0 0 1 0 0\n2 24 0 0 0 1 0 0")]);
    let shapes = flat(&format!("{part}\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 a.dat"), &library).shapes;
    assert_eq!(shapes.len(), 1);
}

/// proves: FMT-044
#[test]
fn a_single_point_goes_along_with_its_file() {
    let library = library(&[(Layer::Official, "parts/a.dat", "0 !LPE VERTEX 1 2 3")]);
    let shapes = flat("1 16 10 0 0 1 0 0 0 1 0 0 0 1 a.dat", &library).shapes;
    assert_eq!(shapes[0].shape.to_string(), "0 !LPE VERTEX 11 2 3");
    assert!(matches!(meaning("0 !LPE VERTEX 1 2"), Meaning::Faulty(_)));
    assert!(matches!(meaning("0 !LPE VERTEX 1 2 x"), Meaning::Faulty(_)));
}

/// proves: FMT-019 FMT-020 FMT-021 FMT-022 FMT-023 FMT-024 FMT-025 FMT-026 FMT-027 FMT-028 FMT-030 FMT-031
#[test]
fn fronts_are_where_the_file_says() {
    assert_eq!(face_after("0 nothing said"), (None, true));
    for (lines, expected) in [
        ("0 BFC CERTIFY CCW", (Some(false), true)),
        ("0  BFC   CERTIFY CCW", (Some(false), true)),
        ("0 BFC CERTIFY CW", (Some(true), true)),
        ("0 BFC CERTIFY CCW\n0 BFC NOCERTIFY", (None, true)),
        ("0 BFC CERTIFY CCW\n0 BFC NOCLIP", (Some(false), false)),
        ("0 BFC CERTIFY CCW\n0 BFC NOCLIP\n0 BFC CW", (Some(true), false)),
        ("0 BFC CERTIFY CW\n0 BFC NOCLIP\n0 BFC CCW", (Some(false), false)),
        ("0 BFC CERTIFY CW\n0 BFC NOCLIP\n0 BFC CLIP", (Some(true), true)),
        ("0 BFC CERTIFY CW\n0 BFC NOCLIP\n0 BFC CLIP CCW", (Some(false), true)),
        ("0 BFC CERTIFY CW\n0 BFC NOCLIP\n0 BFC CCW CLIP", (Some(false), true)),
        ("0 BFC CERTIFY CCW\n0 BFC NOCLIP\n0 BFC CLIP CW", (Some(true), true)),
        ("0 BFC CERTIFY CCW\n0 BFC NOCLIP\n0 BFC CW CLIP", (Some(true), true)),
        // How old programs wrote it.
        ("0 BFC CERTIFY CLIP CCW", (Some(false), true)),
        ("0 BFC CERTIFY CW CLIP", (Some(true), true)),
        ("0 BFC CERTIFY CCW\n0 BFC CERTIFY NOCLIP", (Some(false), false)),
        ("0 BFC CERTIFY CCW\n0 BFC NOCLIP\n0 BFC CERTIFY CLIP", (Some(false), true)),
        ("0 BFC CERTIFY CCW\n0 BFC CERTIFY FOO", (Some(false), true)),
        ("0 BFC CERTIFY CCW\n0 BFC cw", (Some(false), true)),
    ] {
        assert_eq!(face_after(lines), expected, "{lines}");
    }
}

/// proves: FMT-024 FMT-029 FMT-022a
#[test]
fn references_turn_fronts() {
    let library = library(&[(Layer::Official, "parts/a.dat", &format!("0 BFC CERTIFY CCW\n{FACE}"))]);
    let file = "1 16 0 0 0 1 0 0 0 1 0 0 0 1 a.dat";
    let mirrored = "1 16 0 0 0 -1 0 0 0 1 0 0 0 1 a.dat";
    let seen = |lines: &str| {
        let shapes = flat(&format!("0 BFC CERTIFY CCW\n{lines}"), &library).shapes;
        shapes.iter().map(|placed| (placed.clockwise, placed.clipped)).collect::<Vec<_>>()
    };
    let (usual, turned) = ((Some(false), true), (Some(true), true));
    assert_eq!(seen(file), [usual]);
    assert_eq!(seen(&format!("0 BFC INVERTNEXT\n{file}\n{file}")), [turned, usual]);
    assert_eq!(seen(&format!("0 BFC INVERTNEXT\n\n  \n{file}")), [turned]);
    assert_eq!(seen(&format!("0 BFC CERTIFY INVERTNEXT\n{file}")), [turned]);
    // Anything else in between ends it.
    assert_eq!(seen(&format!("0 BFC INVERTNEXT\n0 a remark\n{file}")), [usual]);
    assert_eq!(seen(&format!("0 BFC INVERTNEXT\n0 BFC CLIP\n{file}")), [usual]);
    // Turned twice, by the matrix and by the line, is not turned.
    assert_eq!(seen(&format!("0 BFC INVERTNEXT\n{mirrored}")), [usual, turned][..1].to_vec());
    assert_eq!(seen(&format!("0 BFC NOCLIP\n{file}\n0 BFC CLIP\n{file}")), [(Some(false), false), usual]);

    // Changes elsewhere leave these lines as they are.
    let text = "0 BFC CCW\n0 BFC CLIP CCW\n0 BFC CW\n0 BFC CW CLIP\n0 a";
    let part = Document::parse(text);
    let edit = Edit::from_iter([Change::Replace(part.line_at(4).unwrap().id(), "0 b".into())]);
    assert_eq!(part.apply(&edit).unwrap().document.text(), text.replace("0 a", "0 b"));
}

/// proves: FMT-012 FMT-013 FMT-014 FMT-015 FMT-016 FMT-100
#[test]
fn colours_come_from_the_table_the_line_or_the_outside() {
    let table = "0 !COLOUR Black CODE 0 VALUE #1B2A34 EDGE #808080\n\
        0 !COLOUR Bright_Red CODE 4 VALUE #C91A09 EDGE #333333\n\
        0 !COLOUR Broken CODE 5 VALUE C91A09\n\
        0 !COLOUR Trans_Red CODE 36 VALUE #C91A09 EDGE #880000 ALPHA 128\n\
        0 !COLOUR Chrome_Gold CODE 334 VALUE #DFC176 EDGE #C2982E CHROME";
    let palette = Palette::read(table);
    assert_eq!(palette.iter().map(|(code, _)| code).collect::<Vec<_>>(), [0, 4, 36, 334]);
    let red = palette.get(4).unwrap();
    assert_eq!((&*red.name, red.surface, red.opacity, red.edge), ("Bright Red", [201, 26, 9], 255, [51; 3]));
    assert_eq!(palette.get(334).unwrap().finish, Finish::Chrome);

    let surface = |word: &str| palette.surface(Colour::parse(word)?);
    assert_eq!(surface("+4"), Some([201, 26, 9, 255]));
    assert_eq!(surface("036"), Some([201, 26, 9, 128]));
    assert_eq!(surface("0x2Ff00aA"), Some([255, 0, 170, 255]));
    for word in ["0X2FF00AA", "#2FF00AA", "0x2FF00A", "0x2+1-2+3", "red", "-1", "4.0"] {
        assert_eq!(Colour::parse(word), None, "{word}");
    }
    // 256 + 16 × 0 + 4 is the mean of the colours 0 and 4, without their opacity.
    assert_eq!(surface("260"), Some([114, 34, 30, 255]));
    assert!(!palette.knows(Colour::Code(257)) && palette.knows(Colour::Code(260)));
    assert_eq!(written("3 +24 0 0 0 1 0 0 0 1 0", 0), "3 24 0 0 0 1 0 0 0 1 0");
    assert_eq!(palette.edge(Colour::Code(4)), [51; 3]);

    // 16 is the colour of the reference outside, through any number of files; 24 is the edge colour that goes with it.
    let files = library(&[
        (Layer::Official, "parts/a.dat", &format!("{FACE}\n2 24 0 0 0 1 0 0\n{}", FACE.replace("16", "0"))),
        (Layer::Official, "parts/b.dat", "1 16 0 0 0 1 0 0 0 1 0 0 0 1 a.dat"),
    ]);
    let colours = |colour: &str| {
        let shapes = flat(&format!("1 {colour} 0 0 0 1 0 0 0 1 0 0 0 1 b.dat"), &files).shapes;
        shapes.iter().map(|placed| placed.shape.colour).collect::<Vec<_>>()
    };
    assert_eq!(colours("4")[0], Colour::Code(4));
    assert_eq!(colours("4")[2], Colour::Code(0));
    assert_eq!(colours("16"), [Colour::MAIN, Colour::EDGE, Colour::Code(0)]);
}
