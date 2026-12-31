//! What happens with files, compared with the original where it does the same (`oracle/files`).

use std::collections::BTreeSet;
use std::error::Error;
use std::path::Path;
use std::task::{Context, Poll, Waker};

use editor::{
    Command, Editor, Group, Home, KeyInUse, News, OwnColours, Part, Preference, Problem, Recent, Request, Settings,
    Shelves, Step, Viewing, WrongName, WrongStl, commands, extract, file_content, needed_files, read_stl,
    shortcut_target, users,
};
use ldraw::{
    Author, Colour, Document, FileKey, Kind, LICENCES, Layer, Library, LineId, Pattern, Spread, flatten, spread,
};
use store::{Memory, Store, StoreError};
use tools::{Selection, Setup};

type Outcome = Result<(), Box<dyn Error>>;

fn case(name: &str) -> Result<Vec<u8>, std::io::Error> {
    std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/files").join(name))
}

/// The line of a header with one of the licences.
fn licence(at: usize) -> String {
    format!("0 !LICENSE {}", LICENCES[at])
}

fn ann() -> Author {
    Author { name: "Ann Example".into(), user: "annex".into(), ..Author::default() }
}

fn setup<const N: usize>(values: [(&str, &str); N]) -> Setup {
    values.into_iter().map(|(id, value)| (id.to_owned(), value.to_owned())).collect()
}

fn texts(document: &Document) -> Vec<&str> {
    document.lines().map(|line| line.text()).collect()
}

fn at(document: &Document, positions: &[usize]) -> BTreeSet<LineId> {
    positions.iter().filter_map(|at| document.line_at(*at)).map(|line| line.id()).collect()
}

fn home(layer: Layer, path: &str) -> Home {
    Home { layer, path: path.into() }
}

/// proves: FMT-090 TXT-009b
#[test]
fn files_are_read_and_written_like_the_original() -> Outcome {
    for name in ["endings", "empty", "umlauts"] {
        let file = case(&format!("{name}.txt"))?;
        let document = Document::read(&file);
        let lines = String::from_utf8(case(&format!("original/{name}.lines"))?)?;
        // The original also takes a mark for the byte order as text; it belongs to no line.
        let lines: Vec<&str> = lines.trim_start_matches('\u{FEFF}').lines().collect();
        let own: Vec<&str> = texts(&document);
        let own = own.strip_suffix(&[""]).filter(|_| own.len() > lines.len()).unwrap_or(&own);
        assert_eq!(own, lines, "{name}");

        // Lines behind the last text stay here, while the original loses one each time a file is saved.
        assert_eq!(file_content(&document), file_content(&Document::read(&file_content(&document))));
        let written = file_content(&Document::parse(&lines.join("\n")));
        let expected = case(&format!("original/{name}.dat"))?;
        assert_eq!(written, expected.trim_prefix(b"\xEF\xBB\xBF"), "{name}");
    }
    Ok(())
}

/// proves: GEB-140
#[test]
fn stl_files_become_the_same_triangles() -> Outcome {
    for name in ["text", "numbers"] {
        let imported = read_stl(&case(&format!("{name}.stl"))?, &format!("{name}.dat"), &ann())?;
        let original = Document::read(&case(&format!("original/{name}.stl.dat"))?);
        let triangles = |document: &Document| -> Vec<Vec<f32>> {
            let words = |line: &str| line.split(' ').map(str::parse).collect::<Result<_, _>>().unwrap_or_default();
            texts(document).into_iter().filter(|line| line.starts_with('3')).map(words).collect()
        };
        assert_eq!(triangles(&imported.document), triangles(&original), "{name}");
        assert_eq!((imported.facets, imported.faulty), (2, 0));
        let header = texts(&imported.document);
        assert_eq!(header[0], "0 STL-Import");
        // The original leaves out the name of the file and what it is.
        assert_eq!(
            header[1..4],
            [&*format!("0 Name: {name}.dat"), "0 Author: Ann Example [annex]", "0 !LDRAW_ORG Unofficial_Part"]
        );
        assert_eq!(header[4..8], [&*licence(0), "", "0 BFC CERTIFY CCW", ""]);
    }
    Ok(())
}

/// proves: GEB-140
#[test]
fn an_stl_file_that_holds_less_than_it_says_is_refused() -> Outcome {
    let read = |bytes: &[u8]| read_stl(bytes, "a.dat", &ann());
    let text = "solid a\nfacet\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendfacet\nfacet\nvertex 0 0\nvertex 1 0 0\nendfacet\nendsolid";
    assert_eq!(read(text.as_bytes())?.summary(), "1 triangle, 1 more couldn't be read");
    let numbers = |begin: &[u8], said: u32, facets: &[[f32; 3]]| {
        let mut file = begin.to_vec();
        file.resize(80, b' ');
        file.extend(said.to_le_bytes());
        for corner in facets {
            let numbers = [[0.0; 3], *corner, [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
            file.extend(numbers.as_flattened().iter().flat_map(|number| number.to_le_bytes()).chain([0; 2]));
        }
        file
    };
    let two = numbers(b"solid, but numbers", 2, &[[0.0; 3], [f32::NAN; 3]]);
    assert_eq!(read(&two)?.summary(), "1 triangle, 1 more couldn't be read");
    assert_eq!(read(&[&*two, b"\n"].concat())?.facets, 1, "what comes behind means nothing");
    assert_eq!(read(&numbers(b"", 0, &[[0.0; 3]; 3]))?.facets, 3, "some don't say how many");
    let wrong = |bytes: &[u8]| read(bytes).err();
    assert_eq!(wrong(&two[..two.len() - 1]), Some(WrongStl::CutOff { said: 2, there: 1 }));
    let letters = "hello, I am not a model\n".repeat(20);
    assert!(matches!(wrong(letters.as_bytes()), Some(WrongStl::CutOff { .. })));
    for empty in [&b""[..], b"solid", b"\x89PNG", &numbers(b"", 0, &[])] {
        assert_eq!(wrong(empty), Some(WrongStl::Empty));
    }
    Ok(())
}

/// proves: GEB-059 DLG-110
#[test]
fn a_selection_becomes_a_file_with_the_same_lines() -> Outcome {
    let whole = Document::read(&case("whole.dat")?);
    // The original writes the lines before the piece from the last to the first, here a comment and an empty line.
    let piece = String::from_utf8(case("original/piece.dat")?)?.replacen("piece\n\n", "piece\n", 1);
    let rest = String::from_utf8(case("original/rest.dat")?)?;
    let kinds = [
        (Kind::Subpart, "0 ~", "s\\", "Unofficial_Subpart"),
        (Kind::Primitive, "0 ", "", "Unofficial_Primitive"),
        (Kind::CoarsePrimitive, "0 ", "8\\", "Unofficial_8_Primitive"),
        (Kind::FinePrimitive, "0 ", "48\\", "Unofficial_48_Primitive"),
    ];
    for (kind, title, prefix, header) in kinds {
        let extracted = extract(&whole, &at(&whole, &[8, 12]), &ann(), kind, "piece.dat")?;
        let made = texts(&extracted.document);
        let expected = [
            title,
            &format!("0 Name: {prefix}piece.dat"),
            "0 Author: Ann Example [annex]",
            &format!("0 !LDRAW_ORG {header}"),
            &licence(0),
            "",
            "0 BFC CERTIFY CCW",
            "",
        ];
        assert_eq!(made[..8], expected);
        assert_eq!(made[8..made.len() - 1], piece.lines().collect::<Vec<_>>());

        let left = whole.apply(&extracted.edit)?.document;
        let mut left = texts(&left);
        let reference = format!("1 16 0 0 0 1 0 0 0 1 0 0 0 1 {prefix}piece.dat");
        assert_eq!(left.remove(6), reference);
        assert_eq!(left, [rest.lines().collect::<Vec<_>>(), vec![""]].concat());
    }
    Ok(())
}

/// proves: GEB-059
#[test]
fn the_subfile_command_opens_the_new_file_and_uses_it() -> Outcome {
    let mut editor = Editor::new();
    editor.author = ann();
    let whole = Document::read(&case("whole.dat")?);
    let part = editor.open_at(home(Layer::Project, "parts/example.dat"), whole);
    let lines = at(editor.parts()[0].document(), &[8, 12]);
    editor.select(Selection::of_lines(lines))?;
    editor.run_with(&mut Viewing::default(), "subfile", &setup([("name", "piece")]))?;
    let made = editor.part().ok_or("no part")?;
    assert_eq!(made.home(), &home(Layer::Project, "parts/s/piece.dat"));
    assert!(made.is_new() && !made.is_untouched(), "it is all there is of the lines that were taken");
    editor.show(part);
    let main = editor.part().ok_or("no part")?;
    assert!(main.document().text().contains("s\\piece.dat"));
    // One step takes it back.
    editor.run(&mut Viewing::default(), "undo")?;
    assert_eq!(editor.part().ok_or("no part")?.document().len(), 16);
    // Without a selection there is nothing to take.
    editor.select(Selection::default())?;
    let refused = editor.run_with(&mut Viewing::default(), "subfile", &setup([("name", "other")]));
    assert_eq!(refused, Err(Problem::NothingSelected));
    Ok(())
}

/// proves: INT-140
#[test]
fn blocks_of_subfiles_become_the_same_files() -> Outcome {
    let library = Library::default();
    let (files, wrong) = spread(&Document::read(&case("blocks.dat")?), &library);
    assert_eq!(wrong, Vec::<usize>::new());
    // The original puts a form with 48 segments into `parts/48`, where nothing finds it.
    let expected = [
        ("p/inner.dat", "p/inner.dat"),
        ("parts/s/outer.dat", "parts/s/outer.dat"),
        ("p/48/fine.dat", "parts/48/fine.dat"),
    ];
    assert_eq!(files.len(), expected.len());
    for (Spread { path, document }, (own, original)) in files.iter().zip(expected) {
        assert_eq!(path, own);
        let original = Document::read(&case(&format!("original/spread/{original}"))?);
        assert_eq!(texts(document), texts(&original), "{path}");
    }
    let faulty =
        Document::parse("0 !LPE INLINE 1 4 x 0 0 1 0 0 0 1 0 0 0 1 a.dat\n2 24 0 0 0 1 0 0\n0 !LPE INLINE_END");
    let (files, wrong) = spread(&faulty, &library);
    assert_eq!((files.len(), wrong), (0, vec![1]));
    Ok(())
}

/// proves: INT-140
#[test]
fn a_block_without_an_end_takes_no_line_of_the_part() {
    let block = |name: &str| format!("0 !LPE INLINE 1 16 0 0 0 1 0 0 0 1 0 0 0 1 {name}.dat\n2 24 0 0 0 1 0 0");
    let part = format!("{}\n{}\n0 !LPE INLINE_END\n2 24 0 0 0 2 0 0", block("open"), block("closed"));
    let (files, wrong) = spread(&Document::parse(&part), &Library::default());
    let paths: Vec<_> = files.iter().map(|file| &*file.path).collect();
    assert_eq!((paths, wrong), (vec!["parts/closed.dat"], vec![1]));
}

/// proves: INT-140
#[test]
fn compiled_subfiles_are_open_and_not_saved() -> Outcome {
    let mut editor = Editor::new();
    let old = "0 Old\n0 text";
    editor.update_library(|library| library.insert(FileKey::new(Layer::Project, "p/inner.dat"), Document::parse(old)));
    let part = editor.open_at(home(Layer::Project, "parts/example.dat"), Document::read(&case("blocks.dat")?));
    let done = editor.run(&mut Viewing::default(), "compile-subfiles")?;
    assert_eq!(done.message.as_deref(), Some("3 subfiles updated, not saved yet"));
    assert_eq!(editor.part().map(Part::id), Some(part));
    let changed: Vec<(&str, bool)> =
        editor.parts().iter().filter(|part| part.is_changed()).map(|part| (part.name(), part.is_new())).collect();
    assert_eq!(changed, [("inner.dat", false), ("outer.dat", true), ("fine.dat", true)]);
    // What is equal already stays as it is.
    assert_eq!(editor.update_subfiles(true), Ok((0, Vec::new())));
    // While somebody types a name, no files with half of it appear.
    let mut editor = Editor::new();
    editor.open_at(home(Layer::Project, "parts/example.dat"), Document::read(&case("blocks.dat")?));
    assert_eq!(editor.update_subfiles(false), Ok((0, Vec::new())));
    assert_eq!(editor.parts().len(), 1);
    Ok(())
}

/// proves: RND-116
#[test]
fn the_search_finds_what_the_original_finds() -> Outcome {
    let names = String::from_utf8(case("names.txt")?)?;
    for line in String::from_utf8(case("original/found.tsv")?)?.lines() {
        let (text, hits) = line.split_once('\t').ok_or("no tab")?;
        let pattern = Pattern::new(text);
        if hits == "wrong" {
            assert!(pattern.is_none(), "{text}");
            continue;
        }
        let Some(pattern) = pattern else { return Err(format!("{text} can't be read").into()) };
        let found: BTreeSet<usize> =
            names.lines().enumerate().filter(|(_, name)| pattern.finds(name)).map(|(at, _)| at).collect();
        let expected: BTreeSet<usize> = hits.split_whitespace().map(str::parse).collect::<Result<_, _>>()?;
        // Words with a space between them may be anywhere here, in any order.
        let is_right = if text.contains(' ') { found.is_superset(&expected) } else { found == expected };
        assert!(is_right, "{text}: {found:?} instead of {expected:?}");
    }
    Ok(())
}

/// proves: FMT-095
#[test]
fn a_shortcut_leads_to_its_file() {
    let link = |flags: u32, texts: &[&str]| {
        let mut bytes = vec![0_u8; 0x4C];
        bytes[0] = 0x4C;
        bytes[20..24].copy_from_slice(&flags.to_le_bytes());
        for text in texts {
            bytes.extend((text.encode_utf16().count() as u16).to_le_bytes());
            bytes.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
        }
        bytes
    };
    let (unicode, path, folder, title) = (1 << 7, 1 << 3, 1 << 4, 1 << 2);
    let target = shortcut_target(&link(unicode | path | folder, &[".\\tür.dat", "C:\\Parts"]));
    assert_eq!(target.as_deref(), Some("C:\\Parts\\tür.dat"));
    let target = shortcut_target(&link(unicode | title | path, &["A part", "..\\a.dat"]));
    assert_eq!(target.as_deref(), Some("..\\a.dat"));
    assert_eq!(shortcut_target(&link(path, &["a.dat"])), None);
    assert_eq!(shortcut_target(&link(unicode | path, &[])), None);
    assert_eq!(shortcut_target(b"0 A part"), None);
}

/// proves: INT-310 WRK-037 WRK-038 WRK-039
#[test]
fn a_new_part_has_a_header_and_no_file() -> Outcome {
    let mut settings = Settings::default();
    for (name, value) in [("name", "Ann Example"), ("user", "annex"), ("licence", LICENCES[1])] {
        Preference::named(name)?.write(&mut settings, value)?;
    }
    let settings = Settings::read(settings.write().as_bytes()).ok_or("unreadable")?;
    let mut editor = Editor::new();
    editor.author = settings.author;
    editor.update_library(|library| library.list(FileKey::new(Layer::Official, "parts/3001.dat")));
    let mut create = |kind, name, title| {
        let setup = setup([("kind", kind), ("name", name), ("title", title)]);
        editor.run_with(&mut Viewing::default(), "new", &setup).map(|_| {
            let part = editor.part().map(|part| (part.home().path.clone(), part.document().text()));
            part.unwrap_or_default()
        })
    };
    let (path, text) = create("subpart", "piece", "Piece of something")?;
    assert_eq!(path, "parts/s/piece.dat");
    let header = [
        "0 ~Piece of something",
        "0 Name: s\\piece.dat",
        "0 Author: Ann Example [annex]",
        "0 !LDRAW_ORG Unofficial_Subpart",
        &licence(1),
        "",
        "0 BFC CERTIFY CCW",
    ];
    assert_eq!(text.lines().take(7).collect::<Vec<_>>(), header);
    assert_eq!(create("fine-primitive", "ring.dat", "Ring")?.0, "p/48/ring.dat");
    assert_eq!(create("part", "3001.DAT", "Brick"), Err(Problem::NameTaken("3001.DAT".into())));
    assert_eq!(create("subpart", "PIECE.dat", ""), Err(Problem::NameTaken("PIECE.dat".into())));
    assert_eq!(create("part", "", ""), Err(Problem::Name(WrongName::Empty)));
    assert!(matches!(create("part", "../evil", ""), Err(Problem::Name(WrongName::NotAllowed(_)))));
    assert!(matches!(create("nonsense", "a", ""), Err(Problem::Tool(_))));
    assert_eq!(create("part", ".dat", ""), Err(Problem::Name(WrongName::Empty)));
    assert_eq!(create("part", "..", ""), Err(Problem::Name(WrongName::Empty)));
    // Somebody typed their names, so they are worth saving.
    assert!(editor.parts().iter().all(|part| part.is_new() && part.is_unsaved()));
    let all = editor.parts().iter().map(Part::id).collect();
    assert_eq!(editor.run(&mut Viewing::default(), "save-all")?.request, Some(Request::Save(all)));
    Ok(())
}

#[test]
fn a_part_whose_file_is_gone_is_worth_saving() -> Outcome {
    let mut editor = Editor::new();
    let notes = editor.open_at(home(Layer::Project, "parts/notes.dat"), Document::parse("0 // nothing to see"));
    let filed = editor.filed();
    assert!(editor.note_file(&filed[0], None)?);
    let part = editor.part().ok_or("no part")?;
    assert!(part.is_new() && part.is_changed() && !part.is_untouched());
    // One that never had a file has nothing to lose.
    let mut viewing = Viewing::default();
    editor.run(&mut viewing, "draft")?;
    let new = editor.part().ok_or("no part")?.id();
    assert_eq!(editor.filed().len(), 1, "only the other one may come back");
    editor.note_gone(new);
    assert!(editor.part().is_some_and(Part::is_untouched));
    assert_eq!(editor.run(&mut viewing, "save-all")?.request, Some(Request::Save(vec![notes])));
    Ok(())
}

/// proves: INT-311
#[test]
fn drafts_get_the_first_free_number() -> Outcome {
    let mut editor = Editor::new();
    let mut viewing = Viewing::default();
    editor.update_library(|library| library.list(FileKey::new(Layer::Project, "parts/draft-2.dat")));
    for _ in 0..2 {
        editor.run(&mut viewing, "draft")?;
    }
    let names: Vec<&str> = editor.parts().iter().map(Part::name).collect();
    assert_eq!(names, ["draft-1.dat", "draft-3.dat"]);
    // Nobody chose that name, so saving asks for one.
    assert_eq!(editor.run(&mut viewing, "save")?.request, Some(Request::Ask(editor::command!("save-as"))));
    editor.update_library(|library| {
        (1..=1000).for_each(|at| library.list(FileKey::new(Layer::Project, &format!("parts/draft-{at}.dat"))));
    });
    assert!(editor.run(&mut viewing, "draft").is_err());
    Ok(())
}

/// proves: INT-315 INT-312
#[test]
fn saving_under_another_name_makes_a_second_part() -> Outcome {
    let text = "0 Hinge\n0 Name: hinge.dat\n0 !LDRAW_ORG Unofficial_Part\n2 24 0 0 0 1 0 0";
    let mut editor = Editor::new();
    let mut viewing = Viewing::default();
    let old = editor.open_at(home(Layer::Project, "parts/hinge.dat"), Document::parse(text));
    // Opening it once more only shows it.
    editor.open_at(home(Layer::Project, "parts/s/other.dat"), Document::parse("0 x"));
    assert_eq!(editor.open_at(home(Layer::Project, "parts/HINGE.dat"), Document::parse("0 different")), old);
    let mut save_as = |kind, name| {
        let done = editor.run_with(&mut viewing, "save-as", &setup([("kind", kind), ("name", name)]))?;
        let part = editor.part().ok_or(Problem::NoPart)?;
        assert_eq!(done.request, Some(Request::Save(vec![part.id()])));
        let (path, header) = (part.home().path.clone(), texts(part.document())[1..3].join(" | "));
        editor.show(old);
        Ok::<_, Problem>((path, header))
    };
    let named = |name: &str, kind: &str| format!("0 Name: {name} | 0 !LDRAW_ORG {kind}");
    assert_eq!(save_as("part", "hinge2")?, ("parts/hinge2.dat".into(), named("hinge2.dat", "Unofficial_Part")));
    assert_eq!(save_as("subpart", "a.dat")?, ("parts/s/a.dat".into(), named("s\\a.dat", "Unofficial_Subpart")));
    assert_eq!(save_as("coarse-primitive", "b")?, ("p/8/b.dat".into(), named("8\\b.dat", "Unofficial_8_Primitive")));
    // The same name is a usual save.
    assert_eq!(save_as("part", "hinge.dat")?, ("parts/hinge.dat".into(), named("hinge.dat", "Unofficial_Part")));
    assert_eq!(save_as("subpart", "other"), Err(Problem::NameTaken("other.dat".into())));
    let part = editor.parts().iter().find(|part| part.id() == old).ok_or("closed")?;
    assert_eq!((part.document().text(), part.is_changed()), (Document::parse(text).text(), false));

    let flexible = "0 Hose\n0 Name: hose.dat\n0 !LDRAW_ORG Unofficial_Part Flexible_Section\n";
    editor.open_at(home(Layer::Project, "parts/hose.dat"), Document::parse(flexible));
    editor.run_with(&mut viewing, "save-as", &setup([("name", "hose2")]))?;
    let copy = editor.part().ok_or("no part")?.document();
    assert_eq!(texts(copy)[2], "0 !LDRAW_ORG Unofficial_Part Flexible_Section");
    Ok(())
}

/// proves: INT-315
#[test]
fn a_file_of_the_device_stays_there_under_another_name() -> Outcome {
    let mut editor = Editor::new();
    let mut viewing = Viewing::default();
    let old = editor.open_at(home(Layer::Beside, "2/brick.dat"), Document::parse("0 a"));
    assert_eq!(editor.part().ok_or("no part")?.home().label(), "brick.dat (2)");
    let mut run = |editor: &mut Editor, command, name| {
        let done = editor.run_with(&mut viewing, command, &setup([("name", name)]))?;
        let part = editor.part().ok_or(Problem::NoPart)?;
        let saving = editor.saving(part.id()).ok_or(Problem::NoPart)?;
        Ok::<_, Problem>((part.id(), part.home().path.clone(), saving.needs_place(), done.message))
    };
    // Its own name means its own file.
    assert_eq!(run(&mut editor, "save-as", "Brick")?, (old, "2/brick.dat".into(), false, None));
    let (copy, path, asks, _) = run(&mut editor, "save-as", "copy")?;
    assert_eq!((copy == old, path.as_str(), asks), (false, "copy.dat", true));
    assert_eq!(editor.part().ok_or("no part")?.home().layer, Layer::Beside);
    editor.show(old);
    // Another file of the device may be called like one that is open.
    assert_eq!(run(&mut editor, "rename", "copy"), Err(Problem::NameTaken("copy.dat".into())));
    let (renamed, path, asks, message) = run(&mut editor, "rename", "stone")?;
    assert_eq!((renamed, path.as_str(), asks), (old, "stone.dat", true));
    assert_eq!(message.as_deref(), Some("Choose where it goes when you save. The old file stays"));
    Ok(())
}

/// proves: WRK-030 WRK-044
#[test]
fn no_name_leads_out_of_the_project() -> Outcome {
    let mut editor = Editor::new();
    let mut viewing = Viewing::default();
    editor.open_at(home(Layer::Project, "parts/a.dat"), Document::parse("0 a"));
    for name in ["../a", "a/b", "C:\\a", "con", "lpt3.x", "a ", "what?", "a|b", "\u{7}", "x.", &"x".repeat(250)] {
        let renamed = editor.run_with(&mut viewing, "rename", &setup([("name", name)]));
        // Spaces around a name are taken away, a full stop at its end is followed by the ending.
        assert_eq!(renamed.is_ok(), matches!(name, "a " | "x."), "{name}");
        let project = editor.run_with(&mut viewing, "new-project", &setup([("name", name)]));
        assert_eq!(project.is_ok(), name == "a ", "{name}");
    }
    for name in ["parts", "S", "p", "48", ""] {
        assert!(editor.run_with(&mut viewing, "new-project", &setup([("name", name)])).is_err(), "{name}");
    }
    let done = editor.run_with(&mut viewing, "new-project", &setup([("name", "Hinges 2")]))?;
    assert_eq!(done.request, Some(Request::NewProject("Hinges 2".into())));
    Ok(())
}

/// proves: INT-339 INT-339a
#[test]
fn everything_a_part_needs_is_found() {
    let mut editor = Editor::new();
    let files = [
        (
            Layer::Project,
            "parts/s/a.dat",
            "0 a\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 b.dat\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 gone.dat",
        ),
        (
            Layer::Project,
            "parts/b.dat",
            "0 b\n0 !TEXMAP START PLANAR 0 0 0 1 0 0 0 1 0 face.png GLOSSMAP shine.png\n0 !TEXMAP END",
        ),
        (Layer::Project, "parts/user.dat", "0 u\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 s\\a.dat"),
        (Layer::Official, "p/box.dat", "0 box"),
    ];
    editor.update_library(|library| {
        files.iter().for_each(|(layer, path, text)| library.insert(FileKey::new(*layer, path), Document::parse(text)));
    });
    let part = "0 p\n0 !LPE PNG 0 0 0 0 0 0 1 1 sketch.png\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 s\\a.dat\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 box.dat";
    let needed = needed_files("p.dat", &Document::parse(part), editor.library(), |layer| layer == Layer::Project);
    let paths: Vec<&str> = needed.files.keys().map(|file| &*file.path).collect();
    assert_eq!(paths, ["parts/b.dat", "parts/s/a.dat"]);
    assert_eq!(needed.pictures.into_iter().collect::<Vec<_>>(), ["face.png", "shine.png", "sketch.png"]);
    // Each missing file is named once, with a file that needs it.
    assert_eq!(needed.missing.into_iter().collect::<Vec<_>>(), [("gone.dat".into(), "parts/s/a.dat".into())]);
    let used_by = users(editor.library(), Layer::Project, &FileKey::new(Layer::Project, "parts/s/a.dat"));
    assert_eq!(used_by.iter().map(|(file, _)| &*file.path).collect::<Vec<_>>(), ["parts/user.dat"]);
}

/// proves: INT-322
#[test]
fn looking_again_tells_what_is_new_and_what_is_gone() -> Outcome {
    let store = Memory::from_iter([("parts/a.dat", "0 a"), ("parts/B.dat", "0 b"), ("parts/c.dat", "0 c")]);
    pollster::block_on(async {
        let mut editor = Editor::new();
        let mut shelves = Shelves::default();
        let first = shelves.append(&Shelves::with(Layer::Project, store, true).await?);
        let store = shelves.writable(Layer::Project).ok_or("not there")?;
        editor.note_news(&first);
        assert_eq!((first.new.len(), first.gone.len()), (3, 0));
        // Names are found in any spelling and read as they are spelled.
        let file = FileKey::new(Layer::Project, "PARTS\\b.dat");
        let (from, path) = shelves.find(&file).ok_or(StoreError::Missing("b".into()))?;
        let known = Document::read(&from.read(&path).await?);
        editor.open_at(home(Layer::Project, &path), known);
        editor.write(&[(0..1, vec!["0 mine"])], Step::New).map_err(|error| StoreError::Failed(error.to_string()))?;

        store.write("parts/d.dat", b"0 d").await?;
        store.remove("parts/B.dat").await?;
        store.remove("parts/c.dat").await?;
        let news = shelves.look(None).await;
        let key = |path| FileKey::new(Layer::Project, path);
        assert_eq!(news.new.keys().collect::<Vec<_>>(), [&key("parts/d.dat")]);
        assert_eq!(news.gone, [key("parts/b.dat"), key("parts/c.dat")]);
        editor.note_news(&news);
        let changed = shelves.changed(editor.filed()).await;
        assert!(matches!(&changed[..], [(_, None)]));
        for (file, there) in &changed {
            editor.note_file(file, there.as_ref())?;
        }
        // The open part is still there, but in no file.
        assert!(editor.part().is_some_and(|part| part.is_new() && part.document().text().starts_with("0 mine")));
        assert!(editor.library().title(&key("parts/b.dat")).is_some());
        assert_eq!(editor.library().title(&key("parts/c.dat")), None);
        Ok::<_, Box<dyn Error>>(())
    })
}

/// proves: INT-239 INT-240 INT-241 INT-242 WRK-124
#[test]
fn own_colours_go_to_a_file_and_back() -> Outcome {
    let usual = OwnColours::default();
    let codes: Vec<String> = usual.0.iter().map(ToString::to_string).collect();
    assert_eq!(codes.join(" "), "0 1 2 3 4 5 6 7 72 9 10 11 12 13 14 15 16");
    let mut own = OwnColours(vec![Colour::Code(4), Colour::Direct([1, 2, 255])]);
    let file = String::from_utf8(own.to_file())?;
    assert_eq!(file, "1 4 0 0 0 1 0 0 0 1 0 0 0 1 rect.dat\r\n1 0x20102FF 2 0 0 1 0 0 0 1 0 0 0 1 rect.dat\r\n");
    assert_eq!(OwnColours::of(OwnColours::in_file(file.as_bytes())), own);
    // Whatever else is in the file doesn't count.
    assert_eq!(OwnColours::in_file(b"0 title\n1 red 0 0 0 1 0 0 0 1 0 0 0 1 rect.dat\n2 24 0 0 0 1 0 0"), Vec::new());
    own.resize(19);
    assert_eq!(own.0[2..], [&usual.0[2..], &[Colour::MAIN; 2]].concat());
    own.resize(1);
    assert_eq!(own.0, [Colour::Code(4)]);
    let settings = Settings { palette: own.clone(), ..Settings::default() };
    assert_eq!(Settings::read(settings.write().as_bytes()).ok_or("unreadable")?.palette, own);
    let mut editor = Editor::new();
    let done = editor.run_with(&mut Viewing::default(), "resize-palette", &setup([("size", "100")]))?;
    assert_eq!(done.request, Some(Request::ResizePalette(100)));
    assert!(editor.run_with(&mut Viewing::default(), "resize-palette", &setup([("size", "101")])).is_err());
    Ok(())
}

/// proves: INT-362 WRK-073a
#[test]
fn a_key_does_only_one_thing() -> Outcome {
    let command = |id: &str| commands().find(|command| command.id == id).ok_or("no such command");
    let mut settings = Settings::default();
    let (save, open) = (command("save")?, command("open")?);
    assert!(settings.set_keys(&save, vec!["Ctrl+O".into()]).is_err_and(|error| error.to_string().contains("Open")));
    assert_eq!(settings.command("Ctrl+O", &Editor::new()).map(|command| command.id), Some("open"));
    for fixed in ["Num5", "ArrowUp", "Alt+ArrowLeft", "Ctrl+C"] {
        assert!(settings.set_keys(&save, vec![fixed.into()]).is_err(), "{fixed}");
    }
    // The same keys may do something else in the text, where letters and the cursor need theirs.
    let comment = command("toggle-comment")?;
    settings.set_keys(&comment, vec!["Ctrl+O".into()])?;
    assert_eq!(settings.text_command("Ctrl+O").map(|command| command.id), Some("toggle-comment"));
    assert_eq!(settings.command("Ctrl+O", &Editor::new()).map(|command| command.id), Some("open"));
    for fixed in ["a", "Shift+ArrowUp", "Enter", "Ctrl+V", "Alt+F"] {
        assert!(settings.set_keys(&comment, vec![fixed.into()]).is_err(), "{fixed}");
    }
    settings.set_keys(&open, vec!["Ctrl+F9".into()])?;
    settings.set_keys(&save, vec!["Ctrl+O".into()])?;
    assert_eq!(settings.command("Ctrl+O", &Editor::new()).map(|command| command.id), Some("save"));
    assert!(settings.command("Ctrl+S", &Editor::new()).is_none());
    // The usual keys come back, also when another command has them now.
    settings.reset_keys(&open);
    assert_eq!(settings.command("Ctrl+O", &Editor::new()).map(|command| command.id), Some("open"));
    assert_eq!(settings.keys(&save), ["Ctrl+S"], "a command that loses its keys has its usual ones again");
    let close = command("close")?;
    settings.set_keys(&save, vec!["F9".into()]).err().ok_or("F9 belongs to a command")?;
    settings.set_keys(&save, vec!["Ctrl+O".into()]).err().ok_or("so does Ctrl+O")?;
    settings.set_keys(&open, vec!["Ctrl+F9".into()])?;
    settings.set_keys(&save, vec!["Ctrl+O".into()])?;
    settings.set_keys(&close, vec!["Ctrl+S".into()])?;
    settings.reset_keys(&open);
    assert_eq!([&open, &save, &close].map(|command| settings.keys(command)), [["Ctrl+O"], ["Ctrl+S"], ["Alt+W"]]);
    let refused = settings.set_keys(&save, vec!["Ctrl+W".into()]);
    assert!(matches!(refused, Err(KeyInUse::ByBrowser(_))), "it would never be heard");

    // Stored keys that collide go back to the usual ones, and unknown commands are forgotten.
    settings.keys.insert("save".into(), vec!["Ctrl+Z".into()]);
    settings.keys.insert("gone".into(), vec!["F8".into()]);
    let settings = Settings::read(settings.write().as_bytes()).ok_or("unreadable")?;
    assert_eq!(settings.command("Ctrl+Z", &Editor::new()).map(|command| command.id), Some("undo"));
    assert_eq!(settings.command("Ctrl+S", &Editor::new()).map(|command| command.id), Some("save"));
    // Commands for the text have keys of their own, and so have those for what is moved.
    let place = |group| [Group::Text, Group::Moving].into_iter().position(|alone| alone == group);
    let own = |command: Command| command.keys.iter().map(move |key| (place(command.group), *key));
    let all: Vec<_> = commands().flat_map(own).collect();
    assert_eq!(all.iter().collect::<BTreeSet<_>>().len(), all.len());
    assert!(all.iter().all(|(_, key)| !["Ctrl+N", "Ctrl+T", "Ctrl+W"].contains(key)));
    Ok(())
}

/// proves: INT-237 WRK-057 WRK-067 WRK-175 WRK-173 WRK-123 INT-348
#[test]
fn settings_of_the_original_are_taken_over() -> Outcome {
    let settings = Settings::read(&case("original/settings.gz")?).ok_or("unreadable")?;
    let read = |name| Preference::named(name).map(|preference| preference.read(&settings));
    let expected = [
        ("name", "Ann Example"),
        ("user", "annex"),
        ("licence", LICENCES[0]),
        ("theme", "dracula"),
        ("icons", "24"),
        ("sharpness", "1.5"),
        ("autosave", "5"),
        ("palette", "0 1 2 3 4 5 6 7 72 9 10 11 12 13 14 15 16 4 0x2336699 72"),
        ("pasted-free", "true"),
        ("review-views", "2"),
        ("keep-reviews", "true"),
        ("live-subfiles", "false"),
        ("picture-limit", "45"),
    ];
    for (name, value) in expected {
        assert_eq!(read(name)?, value, "{name}");
    }
    assert!(settings.is_set_up);
    // The program that wrote the file had another key for undo.
    assert_eq!(settings.command("Ctrl+Shift+X", &Editor::new()).map(|command| command.id), Some("undo"));
    // It names some keys in the language of its user, the page always like browsers do.
    assert_eq!(settings.command("Delete", &Editor::new()).map(|command| command.id), Some("delete"));
    // What only that program has is left out: the places of its windows and buttons, its cache of basic forms, and a
    // choice that nothing ever looked at.
    let own = settings.write();
    for unknown in ["Window", "toolItem", "Cache", "RelativePaths"] {
        assert!(!own.contains(unknown), "{unknown}");
    }
    let file = case("original/settings.gz")?;
    for damaged in [&file[..200], &b"\x1F\x8B\x08 nonsense"[..], &b"{\"theme\""[..], &[]] {
        assert_eq!(Settings::read(damaged), None);
    }
    Ok(())
}

/// proves: INT-321 WRK-057
#[test]
fn settings_only_take_what_fits() -> Outcome {
    let mut settings = Settings::default();
    for (name, wrong) in [
        ("autosave", "11"),
        ("icons", "17"),
        ("sharpness", "0"),
        ("theme", "pink"),
        ("review-views", "5"),
        ("picture-limit", "44"),
        ("palette", "red"),
    ] {
        assert!(Preference::named(name)?.write(&mut settings, wrong).is_err(), "{name}");
    }
    assert_eq!(settings, Settings::default());
    assert!(Preference::named("nonsense").is_err());
    assert_eq!(settings.autosave, 0);
    let paste = Preference::named("pasted-free")?;
    assert_eq!(paste.read(&settings), "true");
    paste.write(&mut settings, "false")?;
    assert!(!settings.pasted_is_free);
    // A stored value that can't be right becomes the usual one, whatever is new stays.
    let stored = br#"{"autosave": 77, "icon_size": 24, "from_the_future": [1]}"#;
    let settings = Settings::read(stored).ok_or("unreadable")?;
    assert_eq!((settings.autosave, settings.icon_size), (0, 24));
    Ok(())
}

/// proves: INT-313
#[test]
fn the_list_of_what_was_open_has_each_once() {
    let mut settings = Settings::default();
    (0..30).for_each(|at| settings.note_recent(Recent::Project(format!("project {at}"))));
    settings.note_recent(Recent::Project("project 20".into()));
    assert_eq!(settings.recent.len(), 21);
    assert_eq!(settings.recent[..2], [Recent::Project("project 20".into()), Recent::Project("project 29".into())]);
}

/// proves: INT-328
#[test]
fn a_carried_form_is_one_step() -> Outcome {
    let mut editor = Editor::new();
    let mut viewing = Viewing::default();
    editor.open_at(home(Layer::Project, "parts/a.dat"), Document::parse("0 a\n2 24 0 0 0 1 0 0"));
    let to = |x: &str| Ok::<_, Box<dyn Error>>(mesh::Vector([x.parse()?, "0".parse()?, "-2.5".parse()?]));
    editor.carry("48\\4-4edge.dat", to("1")?)?;
    editor.carry("48\\4-4edge.dat", to("20")?)?;
    editor.put_down(true);
    let part = editor.part().ok_or("no part")?;
    // The original writes the same line, see `Composite3D.java:1366`.
    assert_eq!(texts(part.document()), ["0 a", "2 24 0 0 0 1 0 0", "1 16 20 0 -2.5 1 0 0 0 1 0 0 0 1 48\\4-4edge.dat"]);
    assert_eq!(part.selection().lines.len(), 1);
    editor.run(&mut viewing, "undo")?;
    assert_eq!(editor.part().ok_or("no part")?.document().len(), 2);
    // Whoever leaves the view with it changes nothing.
    editor.carry("box.dat", to("3")?)?;
    editor.put_down(false);
    assert!(!editor.part().ok_or("no part")?.is_changed());
    assert_eq!(editor.run(&mut viewing, "redo")?.message.as_deref(), Some("Nothing to redo"));
    Ok(())
}

/// proves: INT-341 INT-338
#[test]
fn a_part_knows_what_is_not_saved() -> Outcome {
    let mut editor = Editor::new();
    let mut viewing = Viewing::default();
    let part = editor.open_at(home(Layer::Project, "parts/a.dat"), Document::parse("0 a\n0 Name: a.dat"));
    assert!(!editor.parts()[0].is_changed());
    editor.run_with(&mut viewing, "rename", &setup([("name", "b")]))?;
    assert!(editor.parts()[0].is_changed());
    assert_eq!(texts(editor.parts()[0].document())[1], "0 Name: b.dat");
    editor.write(&[(0..1, vec!["0 mine"])], Step::New)?;
    editor.run(&mut viewing, "revert")?;
    let now = &editor.parts()[0];
    assert_eq!((now.name(), now.is_changed(), texts(now.document())[0]), ("a.dat", false, "0 a"));
    editor.run(&mut viewing, "undo")?;
    assert_eq!(texts(editor.parts()[0].document())[0], "0 mine");
    editor.close(part);
    assert!(editor.parts().is_empty());
    Ok(())
}

/// proves: INT-322
#[test]
fn a_file_is_there_as_long_as_somebody_has_it() -> Outcome {
    pollster::block_on(async {
        let mut editor = Editor::new();
        let own = Memory::from_iter([("parts/a.dat", "0 own"), ("parts/b.dat", "0 b")]);
        let usual = Memory::from_iter([("parts/a.dat", "0 usual")]);
        let mut shelves = Shelves::with(Layer::Unofficial, own, true).await?;
        shelves.append(&Shelves::with(Layer::Unofficial, usual, false).await?);
        let key = |path| FileKey::new(Layer::Unofficial, path);
        shelves.writable(Layer::Unofficial).ok_or("not there")?.remove("parts/a.dat").await?;
        // The files that copies write are there for all of them.
        shelves.clone().write(&home(Layer::Unofficial, "parts/New.dat"), b"0 new").await?;
        assert_eq!(shelves.look(None).await, News::default());
        // Whoever writes a file that is there does so under its name.
        shelves.write(&home(Layer::Unofficial, "parts/NEW.dat"), b"0 newer").await?;
        assert_eq!(shelves.read(&key("parts/a.dat")).await?, b"0 usual");
        assert_eq!(shelves.home(&key("parts/new.dat")).path, "parts/New.dat");

        // Files that somebody has loaded are read again if they want that.
        editor.update_library(|library| library.insert(key("parts/b.dat"), Document::parse("0 b")));
        assert_eq!(shelves.look(Some(editor.library())).await, News::default());
        shelves.writable(Layer::Unofficial).ok_or("not there")?.write("parts/b.dat", b"0 theirs").await?;
        editor.note_news(&shelves.look(Some(editor.library())).await);
        let known = editor.library().document(&key("parts/b.dat")).map(Document::text);
        assert_eq!(known.as_deref(), Some("0 theirs"));
        Ok(())
    })
}

/// A store that is slow to tell which files it has, and whose files can't be read right now, as without a net.
struct Away(Memory);

impl Store for Away {
    async fn list(&self) -> Result<Vec<String>, StoreError> {
        let files = self.0.list().await;
        let mut is_new = true;
        std::future::poll_fn(|_| if std::mem::take(&mut is_new) { Poll::Pending } else { Poll::Ready(()) }).await;
        files
    }

    async fn read(&self, path: &str) -> Result<Vec<u8>, StoreError> {
        Err(StoreError::Failed(path.into()))
    }

    async fn write(&self, path: &str, content: &[u8]) -> Result<(), StoreError> {
        self.0.write(path, content).await
    }
}

/// Waits for something, and does something else as soon as it has begun.
fn meanwhile<T>(waiting: impl Future<Output = T>, act: impl FnOnce()) -> T {
    let mut waiting = std::pin::pin!(waiting);
    let mut context = Context::from_waker(Waker::noop());
    assert!(waiting.as_mut().poll(&mut context).is_pending());
    act();
    loop {
        if let Poll::Ready(done) = waiting.as_mut().poll(&mut context) {
            return done;
        }
    }
}

#[test]
fn a_file_that_cannot_be_read_now_is_not_gone() -> Outcome {
    let store = Away(Memory::from_iter([("parts/a.dat", "0 a")]));
    let mut editor = Editor::new();
    let mut shelves = Shelves::default();
    let first = meanwhile(Shelves::with(Layer::Project, store, true), || ())?;
    editor.note_news(&shelves.append(&first));
    let file = FileKey::new(Layer::Project, "parts/a.dat");
    let loaded = pollster::block_on(shelves.load(editor.library(), [file.clone()].into()));
    assert!(loaded.is_empty());
    editor.update_library(|library| library.complete(loaded));
    assert!(editor.library().title(&file).is_some());
    Ok(())
}

#[test]
fn a_file_that_is_written_while_somebody_looks_is_there() -> Outcome {
    let mut shelves = meanwhile(Shelves::with(Layer::Project, Away(Memory::default()), true), || ())?;
    shelves.append(&Shelves::default());
    let late = home(Layer::Project, "parts/late.dat");
    let written = shelves.clone();
    let news =
        meanwhile(shelves.look(None), || pollster::block_on(written.write(&late, b"0 late")).unwrap_or_default());
    assert!(news.gone.is_empty());
    assert!(shelves.find(&late.key()).is_some());
    Ok(())
}

/// Many programs replace a file by taking it away first.
#[test]
fn a_part_whose_file_comes_back_follows_it_again() -> Outcome {
    let says = |mine: bool, there: &str| {
        let mut editor = Editor::new();
        editor.open_at(home(Layer::Project, "parts/a.dat"), Document::parse("0 old"));
        editor.note_file(&editor.filed()[0], None)?;
        if mine {
            editor.write(&[(0..1, vec!["0 mine"])], Step::New)?;
        }
        let is_unsaved = editor.note_file(&editor.filed()[0], Some(&Document::parse(there)))?;
        let part = editor.part().ok_or("no part")?;
        assert!(!part.is_new());
        assert_eq!(part.is_changed(), is_unsaved);
        Ok::<_, Box<dyn Error>>((part.document().text(), is_unsaved))
    };
    assert_eq!(says(false, "0 old")?, ("0 old".into(), false));
    assert_eq!(says(false, "0 new")?, ("0 new".into(), false));
    assert_eq!(says(true, "0 old")?, ("0 mine".into(), true));
    assert_eq!(says(true, "0 new")?, ("0 mine".into(), true));
    Ok(())
}

#[test]
fn parts_that_use_an_open_one_see_what_it_says_now() -> Outcome {
    let mut editor = Editor::new();
    let used = editor.open_at(home(Layer::Project, "parts/used.dat"), Document::parse("0 old"));
    editor.open_at(home(Layer::Project, "parts/shown.dat"), Document::parse("0 shown"));
    let file = editor.filed().swap_remove(0);
    editor.note_file(&file, Some(&Document::parse("0 new")))?;
    let known = editor.library().document(&FileKey::new(Layer::Project, "parts/used.dat"));
    assert_eq!(known.map(Document::text).as_deref(), Some("0 new"));
    assert!(editor.get(used).is_some_and(|part| !part.is_changed()));
    Ok(())
}

/// proves: INT-341 WRK-044
#[test]
fn a_name_goes_back_and_forward_with_the_text() -> Outcome {
    let mut editor = Editor::new();
    let mut viewing = Viewing::default();
    let part = editor.open_at(home(Layer::Project, "parts/a.dat"), Document::parse("0 a\n0 Name: a.dat"));
    let names = |editor: &Editor| {
        let part = editor.part().map(|part| (part.name().to_owned(), texts(part.document())[1].to_owned()));
        let files: Vec<String> = editor.library().files().map(|file| file.path.to_string()).collect();
        (part.unwrap_or_default(), files)
    };
    let named = |name: &str| ((name.to_owned(), format!("0 Name: {name}")), vec![format!("parts/{name}")]);
    editor.run_with(&mut viewing, "rename", &setup([("name", "b")]))?;
    assert_eq!(names(&editor), named("b.dat"));
    editor.run(&mut viewing, "undo")?;
    assert_eq!(names(&editor), named("a.dat"));
    assert!(!editor.parts()[0].is_changed());
    editor.run(&mut viewing, "redo")?;
    assert_eq!(names(&editor), named("b.dat"));
    // Two names that differ only in capitals are the same file for some systems.
    let refused = editor.run_with(&mut viewing, "rename", &setup([("name", "B.dat")]));
    assert_eq!(refused, Err(Problem::OnlyCapitals));

    // Somebody else has the old name now, so the part keeps the new one.
    editor.create(home(Layer::Project, "parts/a.dat"), Document::parse("0 other"))?;
    editor.show(part);
    editor.run(&mut viewing, "undo")?;
    assert_eq!(editor.part().map(Part::name), Some("b.dat"));
    Ok(())
}

/// The files that use one refer to it by its new name, also when it goes back.
#[test]
fn a_renamed_file_is_followed_by_those_that_use_it() -> Outcome {
    let (mut editor, mut viewing) = (Editor::new(), Viewing::default());
    let place = "1 0 0 0 1 0 0 0 1";
    let user = |name: &str| format!("0 User\n0 !: 1 4 0 0 0 {place} {name}\n1 16 5 0 0 {place} 3001.dat");
    let project = |path: &str| FileKey::new(Layer::Project, path);
    editor.update_library(|library| {
        library.insert(project("parts/closed.dat"), Document::parse(&user("S\\Used.dat")));
        library.insert(project("parts/other.dat"), Document::parse("0 Other"));
    });
    let open = editor.open_at(home(Layer::Project, "parts/open.dat"), Document::parse(&user("s\\used.dat")));
    let used = editor.open_at(home(Layer::Project, "parts/s/used.dat"), Document::parse("0 Used"));
    let text = |editor: &Editor, id| editor.get(id).map(|part| part.document().text());

    let done = editor.run_with(&mut viewing, "rename", &setup([("kind", "subpart"), ("name", "New")]))?;
    assert_eq!(text(&editor, open), Some(user("s\\new.dat")));
    assert_eq!(editor.current(), Some(used), "the renamed one is still shown");
    let message = done.message.unwrap_or_default();
    assert!(message.contains("closed.dat, open.dat") && !message.contains("other"), "{message}");
    // The page opens the others for it, as only it knows how their names are spelled.
    let Some(Request::Refer(renaming)) = done.request else { return Err("nobody follows".into()) };
    let closed = editor.open_at(home(Layer::Project, "parts/closed.dat"), Document::parse(&user("S\\Used.dat")));
    editor.refer(closed, &renaming)?;
    assert_eq!(text(&editor, closed), Some(user("s\\new.dat")));

    editor.show(used);
    editor.run(&mut viewing, "undo")?;
    assert_eq!([open, closed].map(|id| text(&editor, id)), [(); 2].map(|()| Some(user("s\\used.dat"))));
    let done = editor.run_with(&mut viewing, "rename", &setup([("kind", "part"), ("name", "used")]))?;
    assert_eq!(text(&editor, open), Some(user("used.dat")), "it is a part now");
    assert!(done.message.is_some());
    Ok(())
}

/// proves: INT-341
#[test]
fn a_renamed_library_file_can_go_back() -> Outcome {
    let mut editor = Editor::new();
    let mut viewing = Viewing::default();
    editor.open_at(home(Layer::Official, "parts/3001.dat"), Document::parse("0 Brick\n0 Name: 3001.dat"));
    for name in ["3001x", "3001y"] {
        editor.run_with(&mut viewing, "rename", &setup([("name", name)]))?;
    }
    let files: Vec<_> = editor.library().files().map(|file| (file.layer, &*file.path)).collect();
    assert_eq!(files, [(Layer::Project, "parts/3001y.dat"), (Layer::Official, "parts/3001.dat")]);
    editor.run(&mut viewing, "revert")?;
    let part = editor.part().ok_or("no part")?;
    assert_eq!((part.home(), part.is_changed()), (&home(Layer::Official, "parts/3001.dat"), false));
    Ok(())
}

#[test]
fn a_part_without_a_saved_version_has_nothing_to_go_back_to() -> Outcome {
    let mut editor = Editor::new();
    let revert = commands().find(|command| command.id == "revert").ok_or("no such command")?;
    editor.create(home(Layer::Project, "parts/a.dat"), Document::parse("0 a"))?;
    assert!(editor.part().is_some_and(Part::is_changed) && !revert.is_ready(&editor));
    // A file with another usual ending keeps it.
    editor.run_with(&mut Viewing::default(), "rename", &setup([("name", "model.LDR")]))?;
    assert_eq!(editor.part().map(Part::name), Some("model.LDR"));
    Ok(())
}

#[test]
fn a_command_takes_no_settings_that_it_does_not_have() -> Outcome {
    let mut editor = Editor::new();
    let mut viewing = Viewing::default();
    editor.open_at(home(Layer::Project, "parts/a.dat"), Document::parse("0 a"));
    for command in ["draft", "undo", "add-edges", "rename"] {
        let refused = editor.run_with(&mut viewing, command, &setup([("nonsense", "1")]));
        assert!(matches!(refused, Err(Problem::Tool(_))), "{command}");
    }
    assert!(editor.parts().len() == 1 && editor.part().is_some_and(|part| part.trial().is_none()));
    Ok(())
}

/// proves: INT-328
#[test]
fn what_somebody_else_does_meanwhile_ends_carrying_and_moving() -> Outcome {
    let mut editor = Editor::new();
    let mut viewing = Viewing::default();
    editor.open_at(home(Layer::Project, "parts/a.dat"), Document::parse("0 a\n2 24 0 0 0 1 0 0"));
    let to = mesh::Vector(["1".parse()?, "0".parse()?, "0".parse()?]);
    editor.carry("box.dat", to)?;
    editor.write(&[(0..1, vec!["0 theirs"])], Step::New)?;
    editor.put_down(false);
    assert_eq!(texts(editor.part().ok_or("no part")?.document())[0], "0 theirs");
    editor.run(&mut viewing, "undo")?;
    editor.run(&mut viewing, "undo")?;

    let lines = at(editor.part().ok_or("no part")?.document(), &[1]);
    editor.select(Selection::of_lines(lines))?;
    editor.grab(&Viewing::default())?;
    editor.drag(&mesh::Placement::at(to))?;
    editor.write(&[(0..1, vec!["0 theirs"])], Step::New)?;
    assert_eq!(editor.drag(&mesh::Placement::at(to)), Err(Problem::NothingMoves));
    assert_eq!(texts(editor.part().ok_or("no part")?.document()), ["0 theirs", "2 24 1 0 0 2 0 0"]);
    Ok(())
}

/// proves: GEB-059
#[test]
fn what_turns_a_line_inside_out_goes_with_it() -> Outcome {
    let use_of = |name: &str| format!("1 16 0 0 0 1 0 0 0 1 0 0 0 1 {name}");
    let (a, b, c) = (use_of("a.dat"), use_of("b.dat"), use_of("c.dat"));
    let turn = "0 BFC INVERTNEXT";
    let part = Document::parse(&[&*a, turn, &b, turn, &c].join("\n"));
    let extracted = extract(&part, &at(&part, &[0, 4]), &ann(), Kind::Subpart, "x.dat")?;
    let made = extracted.document.text();
    assert_eq!(made.lines().skip(8).collect::<Vec<_>>(), [&*a, turn, &c]);
    let left = part.apply(&extracted.edit)?.document;
    assert_eq!(texts(&left)[1..], [turn, &b]);
    Ok(())
}

/// proves: GEB-059
#[test]
fn what_is_said_about_lines_is_said_about_them_in_their_own_file() -> Outcome {
    let face = |x: u32| format!("3 16 {x} 0 0 {} 0 0 {x} 0 10", x + 10);
    let (a, b, c, d) = (face(0), face(20), face(40), face(60));
    let taken = |text: &[&str], lines: &[usize]| {
        let part = Document::parse(&text.join("\n"));
        let extracted = extract(&part, &at(&part, lines), &ann(), Kind::Subpart, "x.dat")?;
        let left = part.apply(&extracted.edit).map(|applied| applied.document).unwrap_or_default();
        let mut library = Library::default();
        library.insert(FileKey::new(Layer::Project, "parts/s/x.dat"), extracted.document.clone());
        let seen = |document: &Document| {
            let shapes = flatten(document, None, &library).shapes.into_iter().map(|it| {
                let front = if it.clockwise == Some(true) { it.shape.flipped() } else { it.shape };
                let points: BTreeSet<_> = front.points().iter().map(|point| format!("{point:?}")).collect();
                let [one, two, three] = [0, 1, 2].map(|at| front.points()[at]);
                (points, format!("{:?}", mesh::Vector::normal([one, two, three])), it.clipped)
            });
            shapes.collect::<BTreeSet<_>>()
        };
        assert_eq!(seen(&part), seen(&left), "{}\n{}", left.text(), extracted.document.text());
        Ok::<_, Problem>(texts(&extracted.document).split_off(6).join("\n"))
    };
    let turned = ["0 BFC CERTIFY CCW", &a, "0 BFC CW", &b, "0 BFC NOCLIP", &c, "0 BFC CCW", &d];
    assert_eq!(taken(&turned, &[3])?, format!("0 BFC CERTIFY CW\n\n{b}\n"));
    let both = taken(&turned, &[1, 5])?;
    assert_eq!(both, format!("0 BFC CERTIFY CCW\n\n{a}\n0 BFC CW\n0 BFC NOCLIP\n{c}\n"));
    taken(&turned, &[1, 3, 5, 7])?;
    let named = taken(&["0 BFC CERTIFY CCW", "0 !LPE CONST w = 10", "3 16 0 0 0 w 0 0 0 0 w"], &[2])?;
    assert!(named.ends_with("3 16 0 0 0 10 0 0 0 0 10\n"), "{named}");
    let start = "0 !TEXMAP START PLANAR 0 0 0 1 0 0 0 0 1 a.png";
    let pictured = [&*a, start, &b, &c, "0 !TEXMAP END", &d];
    assert!(taken(&pictured, &[0, 2, 3, 5])?.contains(&[start, &b, &c, "0 !TEXMAP END"].join("\n")));
    assert!(!taken(&pictured, &[2])?.contains("TEXMAP"), "the block is around the reference now");
    assert_eq!(taken(&pictured, &[2, 5]), Err(Problem::PartlyPictured));
    Ok(())
}

/// proves: INT-140
#[test]
fn a_block_that_cannot_be_read_ends_with_its_own_end() {
    let library = Library::default();
    let line = "2 24 0 0 0 1 0 0";
    let open = |name: &str| format!("0 !LPE INLINE 1 16 0 0 0 1 0 0 0 1 0 0 0 1 {name}");
    let end = "0 !LPE INLINE_END";
    let wrong = "0 !LPE INLINE 1 16 x 0 0 1 0 0 0 1 0 0 0 1 c.dat";
    let part = [&*open("a.dat"), wrong, line, end, line, end, &open("b.dat"), line, end].join("\n");
    let (files, lines) = spread(&Document::parse(&part), &library);
    // The file around it would lose a piece.
    assert_eq!(lines, [2]);
    assert_eq!(files.iter().map(|file| &*file.path).collect::<Vec<_>>(), ["parts/b.dat"]);
    // Lines for programs with textures are put back into place like any other.
    let moved = open("a.dat").replacen("16 0 0 0", "4 10 0 0", 1);
    let (files, _) = spread(&Document::parse(&format!("{moved}\n0 !: 3 4 10 0 0 11 0 0 10 1 0\n{end}")), &library);
    assert_eq!(texts(&files[0].document), ["0 !: 3 16 0 0 0 1 0 0 0 1 0"]);
}

#[test]
fn a_line_with_a_texture_takes_a_colour() -> Outcome {
    let mut editor = Editor::new();
    let part = Document::parse("0 a\n0 !: 3 16 0 0 0 1 0 0 0 1 0\n 4  16 0 0 0 1 0 0 1 1 0 0 1 0");
    let lines = at(&part, &[1, 2]);
    editor.open_at(home(Layer::Project, "parts/a.dat"), part);
    editor.select(Selection::of_lines(lines))?;
    editor.colour_selection(Colour::Code(4))?;
    let now = texts(editor.parts()[0].document());
    assert_eq!(now[1..], ["0 !: 3 4 0 0 0 1 0 0 0 1 0", " 4  4 0 0 0 1 0 0 1 1 0 0 1 0"]);
    Ok(())
}

/// proves: GEB-140
#[test]
fn stl_files_begin_as_their_programs_like() {
    let facet = "facet\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendfacet";
    for begin in ["\u{FEFF}solid a", "  SOLID a", "Solid"] {
        let imported = read_stl(format!("{begin}\n{facet}\nendsolid").as_bytes(), "a.dat", &ann());
        assert_eq!(imported.map(|imported| (imported.facets, imported.faulty)), Ok((1, 0)), "{begin}");
    }
}

#[test]
fn a_file_with_some_settings_leaves_the_others_as_they_are() -> Result<(), Box<dyn Error>> {
    let mut mine = Settings::default();
    mine.author.name = "Ann Example".into();
    let now = mine.updated(br#"{ "icon_size": 24 }"#).ok_or("unreadable")?;
    assert_eq!((now.author.name.as_str(), now.icon_size), ("Ann Example", 24));
    assert_eq!(mine.updated(b"{}"), None);
    Ok(())
}

#[test]
fn what_does_not_fit_in_stored_settings_costs_nothing_else() -> Outcome {
    let stored = br#"{"icon_size": "large", "thumbnail_zoom": 90, "project": "../x", "sharpness": 2.0, "recent": [{"Project": "a"}]}"#;
    let settings = Settings::read(stored).ok_or("unreadable")?;
    let usual = Settings::default();
    assert_eq!((settings.icon_size, settings.sharpness), (usual.icon_size, 2.0));
    assert_eq!((settings.thumbnail_zoom, settings.project), (20, usual.project));
    assert_eq!(settings.recent, [Recent::Project("a".into())]);
    let many = Settings { palette: OwnColours(vec![Colour::MAIN; 1000]), ..Settings::default() };
    assert_eq!(Settings::read(many.write().as_bytes()).ok_or("unreadable")?.palette.0.len(), 100);
    // Anything else isn't settings, and a name is one line of a header.
    for other in ["{}", "[1]", r#"{"name": "a package"}"#] {
        assert_eq!(Settings::read(other.as_bytes()), None, "{other}");
    }
    assert!(Preference::named("name")?.write(&mut Settings::default(), "Ann\n0 Name: x").is_err());
    Ok(())
}

/// proves: INT-313
#[test]
fn a_renamed_project_is_still_among_what_was_open() {
    let mut settings = Settings::default();
    let part = home(Layer::Project, "parts/a.dat");
    settings.note_recent(Recent::File("old".into(), part.clone()));
    settings.note_recent(Recent::Project("old".into()));
    settings.rename_project("old", "new");
    assert_eq!(settings.recent, [Recent::Project("new".into()), Recent::File("new".into(), part.clone())]);
    assert_eq!(settings.recent_files().collect::<Vec<_>>(), [(&"new".to_owned(), &part)]);
}

/// Classes that extend each other without end, lists in lists and things that refer to themselves.
#[test]
fn hostile_settings_do_no_harm() {
    let string = |text: &str| [&(text.len() as u16).to_be_bytes()[..], text.as_bytes()].concat();
    let class = |name: &str, parent: &[u8]| [&[0x72][..], &string(name), &[0; 8], &[2, 0, 0, 0x78], parent].concat();
    let refer = |at: u32| [&[0x71][..], &(0x7E_0000 + at).to_be_bytes()].concat();
    let gzip = |stream: &[u8]| {
        let stream = [b"\xAC\xED\x00\x05", stream].concat();
        [b"\x1F\x8B\x08\0\0\0\0\0\0\0", &*miniz_oxide::deflate::compress_to_vec(&stream, 6), &[0; 8]].concat()
    };
    // A list of objects, the class of the second one extends that of the first one and so on.
    let list = [&[0x75][..], &class("[L", &[0x70]), &100_000_u32.to_be_bytes()].concat();
    let object = |at: u32| [&[0x73][..], &class("A", &if at == 0 { vec![0x70] } else { refer(2 * at) })].concat();
    let chain: Vec<u8> = list.into_iter().chain((0..100_000).flat_map(object)).collect();
    let nested = [&[0x73][..], &class("A", &[]).repeat(200_000), &[0x70]].concat();
    for stream in [vec![0x73; 1 << 20], nested, chain, [&[0x73][..], &class("A", &refer(0))].concat()] {
        assert_eq!(Settings::read(&gzip(&stream)), None);
    }
}
