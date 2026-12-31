//! Names, kinds and categories of files, and searching for them.

#![allow(clippy::unwrap_used, reason = "a test may stop")]

use ldraw::{Document, FileKey, Kind, Layer, Library, Pattern, primitive_categories, reference_name, title};

#[test]
fn the_folder_decides_the_kind() {
    for (path, kind) in [
        ("parts/3001.dat", Kind::Part),
        ("Parts\\S\\3001s01.dat", Kind::Subpart),
        ("p/stud.dat", Kind::Primitive),
        ("somewhere/p/48/4-4edge.dat", Kind::FinePrimitive),
        ("p/8/4-4edge.dat", Kind::CoarsePrimitive),
    ] {
        assert_eq!(Kind::of_path(path), Some(kind), "{path}");
        assert_eq!(Kind::of_header(&format!("0 !LDRAW_ORG {}", kind.header())), Some(kind));
        assert_eq!(Kind::of_path(&kind.path("x.dat")), Some(kind));
    }
    assert_eq!(Kind::of_path("steps/x.dat"), None);
    assert_eq!(Kind::of_header("0 !LDRAW_ORG Subpart UPDATE 2003-02"), Some(Kind::Subpart));
    assert_eq!(reference_name("parts/s/3001s01.dat"), "s\\3001s01.dat");
    assert_eq!(reference_name("p/48/4-4edge.dat"), "48\\4-4edge.dat");
}

/// proves: INT-340
#[test]
fn a_search_takes_words_and_expressions() {
    let finds = |search: &str| Pattern::new(search).map(|pattern| pattern.finds("3001.dat - Brick  2 x  4"));
    for hit in [
        "",
        "brick",
        "2 x 4",
        "4 brick",
        "^3001",
        "3\\d+1.dat",
        "br(a|i)ck",
        "tile|4$",
        "0{2}1",
        "x{0,1}",
        "(?i)BRICK",
        ".*Bri.*4",
    ] {
        assert_eq!(finds(hit), Some(true), "{hit}");
    }
    for miss in ["tile", "^brick", "300[2-9]", "br(a|o)ck", "x$"] {
        assert_eq!(finds(miss), Some(false), "{miss}");
    }
    for wrong in ["(", "[a", "*a", "a)", "a{2", "a{3,1}"] {
        assert_eq!(finds(wrong), None, "{wrong}");
    }
}

#[test]
fn an_endless_expression_ends() {
    assert!(!Pattern::new("(a*)*(a*)*b$").unwrap().finds(&"a".repeat(200)));
    // A long text neither fills the stack nor ends the search too early.
    assert!(Pattern::new("^(a|b)*c$").unwrap().finds(&("ab".repeat(200_000) + "c")));
    let many = vec!["x"; 1_000].join("|");
    assert!(Pattern::new(&format!("^({many}|yy)$")).unwrap().finds("yy"));
    // Nor does an expression that repeats what is repeated.
    assert!(Pattern::new("((a{200}){200}){200}").is_none());
}

/// proves: FMT-099a FMT-099b
#[test]
fn basic_forms_are_in_primitive_categories() {
    let mut library = Library::default();
    for (layer, path, text) in [
        (Layer::Official, "p/4-4cyli.dat", "Cylinder 1.0"),
        (Layer::Official, "p/1-4cyli.dat", "Cylinder 0.25"),
        (Layer::Official, "p/8-8sphe.dat", "Sphere 1.0"),
        (Layer::Official, "p/x.dat", "Sphere to Cylinder"),
        (Layer::Official, "p/48/t01i3333.dat", "Torus Inside  1 x 0.3333 x 1.0"),
        (Layer::Official, "p/odd.dat", "Something odd"),
        (Layer::Project, "p/new.dat", "Hi-Res Circle"),
        (Layer::Official, "p/new.dat", "Older one of the same name"),
        (Layer::Official, "p/moved.dat", "~Moved to 4-4cyli"),
        (Layer::Official, "parts/3024.dat", "Plate  1 x  1"),
        (Layer::Official, "parts/973.dat", "Minifig Torso"),
    ] {
        library.list_titled(FileKey::new(layer, path), text.into());
    }
    let found = primitive_categories(&library);
    let names = |path: &[&str]| -> Vec<&str> {
        let category = found.iter().find(|category| category.path == path).unwrap();
        category.files.iter().map(|file| &*file.path).collect()
    };
    assert_eq!(names(&["Cylinder"]), ["p/1-4cyli.dat", "p/4-4cyli.dat", "p/x.dat"]);
    assert_eq!(names(&["Sphere"]), ["p/8-8sphe.dat"]);
    assert_eq!(names(&["Torus", "Inside"]), ["p/48/t01i3333.dat"]);
    assert_eq!(names(&["Edge/Circle"]), ["p/new.dat"]);
    assert_eq!(names(&["Standard Bricks", "Plate"]), ["parts/3024.dat"]);
    assert_eq!(names(&[]), ["p/odd.dat"]);
    let shown: usize = found.iter().map(|category| category.files.len()).sum();
    assert_eq!(shown, 8, "titles with ~ and other parts are left out, each name comes once");
}

#[test]
fn a_title_is_known_before_the_content() {
    let mut library = Library::default();
    let file = FileKey::new(Layer::Official, "parts/3001.dat");
    library.list_titled(file.clone(), "Brick  2 x  4".into());
    assert_eq!(library.title(&file), Some("Brick  2 x  4"));
    library.insert(file.clone(), Document::parse("0 Changed\r\n"));
    assert_eq!(library.title(&file), Some("Changed"));
    assert_eq!(title(&Document::parse("1 16 0 0 0 1 0 0 0 1 0 0 0 1 stud.dat")), "");
}
