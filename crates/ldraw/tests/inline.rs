//! Content of files in place of references looks the same as before.

#![allow(clippy::unwrap_used, clippy::panic, reason = "a test may stop")]

use std::collections::BTreeSet;

use ldraw::{
    Change, Document, FileKey, Inlining, Layer, Library, LineId, Meaning, Placed, ShapeKind, flatten, inline, restore,
    spread,
};

const ALL: [Inlining; 4] = [Inlining::WithRemarks, Inlining::Plain, Inlining::Deep, Inlining::Linked];

fn references(document: &Document) -> BTreeSet<LineId> {
    let is_reference = |line: &&std::sync::Arc<ldraw::Line>| matches!(line.meaning(), Meaning::Reference(_));
    document.lines().filter(is_reference).map(|line| line.id()).collect()
}

/// Whether two shapes look the same: from which side they are seen counts if one side is hidden.
fn look_same(before: &Placed, after: &Placed) -> bool {
    let is_hidden = |placed: &Placed| {
        let is_surface = matches!(placed.shape.kind(), ShapeKind::Triangle | ShapeKind::Quad);
        is_surface && placed.clipped && placed.clockwise.is_some()
    };
    let turned = |placed: &Placed| match placed.clockwise {
        Some(true) if before.clockwise.is_some() => placed.shape.clone().flipped(),
        _ => placed.shape.clone(),
    };
    let (a, b) = (turned(before), turned(after));
    let near = |a: &ldraw::Point, b: &ldraw::Point| (a.real() - b.real()).length() < 2e-4;
    let same_points = |a: &[ldraw::Point], b: &[ldraw::Point]| a.iter().zip(b).all(|(a, b)| near(a, b));
    let (kind, points) = (a.kind(), a.points());
    let is_same = match kind {
        // A turned shape may start at another corner.
        ShapeKind::Triangle | ShapeKind::Quad => (0..points.len()).any(|start| {
            let mut from = b.points().to_vec();
            from.rotate_left(start);
            let mut back = from.clone();
            back.reverse();
            same_points(points, &from) || before.clockwise.is_none() && same_points(points, &back)
        }),
        _ => same_points(points, b.points()),
    };
    a.colour == b.colour && kind == b.kind() && is_same && is_hidden(before) == is_hidden(after)
}

fn assert_same_look(name: &str, before: &Document, after: &Document, library: &Library) {
    let (before, after) = (flatten(before, None, library).shapes, flatten(after, None, library).shapes);
    assert_eq!(before.len(), after.len(), "{name}");
    for (at, (before, after)) in before.iter().zip(&after).enumerate() {
        assert!(look_same(before, after), "{name}, shape {at}:\n{before:?}\n{after:?}");
    }
}

fn library(files: &[(&str, &str)]) -> Library {
    let mut library = Library::default();
    for (name, text) in files {
        library.insert(FileKey::new(Layer::Project, name), Document::parse(text));
    }
    library
}

fn inlined(text: &str, library: &Library, how: Inlining) -> Document {
    let document = Document::parse(text);
    let edit = inline(&document, None, library, &references(&document), how);
    let after = document.apply(&edit).unwrap().document;
    assert_same_look(text, &document, &after, library);
    after
}

fn text(document: &Document) -> String {
    document.text().replace('\r', "")
}

/// proves: FMT-093 FMT-093a FMT-093b TXT-065 TXT-066 FMT-050
#[test]
fn content_replaces_a_reference_and_comes_back() {
    let library = library(&[
        (
            "a.dat",
            "0 Title\n0 BFC CERTIFY CCW\n\n0 // note\n4 16 0 0 0 1 0 0 1 1 0 0 1 0\n0 BFC INVERTNEXT\n1 4 0 0 1 1 0 0 0 1 0 0 0 1 b.dat\n2 24 0 0 0 1 0 0\n0 Name: a.dat",
        ),
        ("b.dat", "0 BFC CERTIFY CW\n3 16 0 0 0 1 0 0 0 1 0\n0 BFC NOCLIP\n3 16 0 0 5 1 0 5 0 1 5"),
    ]);
    let part = "0 BFC CERTIFY CCW\n0 BFC INVERTNEXT\n1 2 10 0 0 1 0 0 0 1 0 0 0 1 a.dat\n3 16 0 0 0 1 0 0 0 1 0";
    let plain = text(&inlined(part, &library, Inlining::Plain));
    assert_eq!(
        plain,
        "0 BFC CERTIFY CCW\n4 2 10 0 0 10 1 0 11 1 0 11 0 0\n1 4 10 0 1 1 0 0 0 1 0 0 0 1 b.dat\n2 24 10 0 0 11 0 0\n\
         3 16 0 0 0 1 0 0 0 1 0"
    );
    let deep = text(&inlined(part, &library, Inlining::Deep));
    assert_eq!(
        deep,
        "0 BFC CERTIFY CCW\n4 2 10 0 0 10 1 0 11 1 0 11 0 0\n3 4 11 0 1 10 0 1 10 1 1\n0 BFC NOCLIP\n\
         3 4 11 0 6 10 0 6 10 1 6\n0 BFC CLIP\n2 24 10 0 0 11 0 0\n3 16 0 0 0 1 0 0 0 1 0"
    );
    let remarks = text(&inlined(part, &library, Inlining::WithRemarks));
    let expected =
        "0 // Inlined: 1 2 10 0 0 1 0 0 0 1 0 0 0 1 a.dat\n0 // 0 Title\n0 // 0 BFC CERTIFY CCW\n\n0 // note\n4 2";
    assert!(
        remarks.contains(expected) && remarks.contains("0 // 0 Name: a.dat\n0 // Inlined end: a.dat\n3"),
        "{remarks}"
    );
    let linked = inlined(part, &library, Inlining::Linked);
    assert!(text(&linked).contains("0 // 0 BFC INVERTNEXT\n0 !LPE INLINE 1 2 10 0 0 1 0 0 0 1 0 0 0 1 a.dat\n"));
    // Any line of the block brings it back, also after changes inside.
    for line in 2..linked.len() - 1 {
        let lines = std::iter::once(linked.line_at(line).unwrap().id()).collect();
        let back = linked.apply(&restore(&linked, &lines)).unwrap().document;
        assert_eq!(text(&back), part);
    }
    // A linked file inside another one goes back alone, or with the outer one.
    let nested =
        linked.apply(&inline(&linked, None, &library, &references(&linked), Inlining::Linked)).unwrap().document;
    assert_same_look("nested", &linked, &nested, &library);
    let inner = nested.lines().find(|line| line.text().starts_with("3 4")).unwrap().id();
    let once = nested.apply(&restore(&nested, &[inner].into())).unwrap().document;
    assert_eq!(text(&once), text(&linked));
    let all = nested.apply(&restore(&nested, &nested.lines().map(|line| line.id()).collect())).unwrap().document;
    assert_eq!(text(&all), part);
    // What stands for a number, and a picture that is only for this reference.
    let part = "0 BFC CERTIFY CCW\n0 !LPE CONST c = 4\n0 !TEXMAP NEXT PLANAR 0 0 0 1 0 0 0 1 0 a.png\n0 BFC INVERTNEXT\n\
        1 c 10 0 0 1 0 0 0 1 0 0 0 1 a.dat\n3 16 0 0 0 1 0 0 0 1 0";
    let texture = text(&inlined(part, &library, Inlining::Deep));
    assert!(texture.contains("c = 4\n0 !TEXMAP START PLANAR 0 0 0 1 0 0 0 1 0 a.png\n4 4"), "{texture}");
    assert!(texture.ends_with("\n0 !TEXMAP END\n3 16 0 0 0 1 0 0 0 1 0"), "{texture}");
    let linked_picture = inlined(part, &library, Inlining::Linked);
    let one = [linked_picture.line_at(6).unwrap().id()].into();
    let back = linked_picture.apply(&restore(&linked_picture, &one)).unwrap().document;
    assert_eq!(text(&back), part);
}

/// Whatever the way there does to a line, the way back takes back.
///
/// proves: INT-140
#[test]
fn a_linked_file_comes_back_to_the_letter() {
    let sub = "0 Sub\n0 Name: s\\c.dat\n0 BFC CERTIFY CW\n\n0 // note\n0 !LPE CONST w = 10\n3 16 0 0 0 w 0 0 0 0 10.0\n\
        0 BFC NOCLIP\n0 BFC INVERTNEXT\n1 16 0 0 0 .5 0 0 0 1 0 0 0 1 d.dat\n0 BFC CLIP\n  4  4 0 0 0 1 0 0 1 0 1 0 0 1\n\
        0 !TEXMAP START PLANAR 0 0 0 1 0 0 0 0 1 a.png\n3 16 0 5 0 1 5 0 0 5 1\n0 !TEXMAP END\n\
        0 !LPE CSG_CUBOID a 16 0 0 0 1 0 0 0 1 0 0 0 1\n0 !LPE CSG_COMPILE a\n0";
    let library = library(&[("parts/s/c.dat", sub), ("d.dat", "0 BFC CERTIFY CCW\n3 16 0 0 0 3 0 0 0 0 3")]);
    let places = ["0 0 0 1 0 0 0 1 0 0 0 1", "7 8 9 -3 0 0 0 1 0 0 0 .7", "1 2 3 0 0 1 0 -1 0 1 0 0"];
    let mut now = Vec::new();
    for place in places {
        for around in [
            "0 BFC CERTIFY CCW",
            "0 BFC CERTIFY CW",
            "0 BFC CERTIFY CCW\n0 BFC INVERTNEXT",
            "0 BFC CERTIFY CCW\n0 !TEXMAP NEXT PLANAR 0 0 0 1 0 0 0 0 1 b.png",
        ] {
            let linked = inlined(&format!("{around}\n1 4 {place} s\\c.dat"), &library, Inlining::Linked);
            let (files, wrong) = spread(&linked, &library);
            let files: Vec<_> = files.iter().map(|file| text(&file.document)).collect();
            assert_eq!((files, wrong), (Vec::<String>::new(), Vec::new()), "{}", text(&linked));
            now.push(linked);
        }
    }
    // What was changed or is new comes back, and everything else stays to the letter.
    let face = "3 16 0 0 0 w 0 0 0 0 10.0";
    for linked in now {
        let line = |start: &str| linked.lines().find(|line| line.text().starts_with(start)).unwrap().id();
        let of = |edit: ldraw::Edit| {
            let changed = linked.apply(&edit).unwrap().document;
            let (files, _) = spread(&changed, &library);
            assert_eq!((files.len(), files.first().map(|file| &*file.path)), (1, Some("parts/s/c.dat")));
            // The part looks the same with the file in place of the block.
            let mut then = library.clone();
            then.insert(FileKey::new(Layer::Project, "parts/s/c.dat"), files[0].document.clone());
            let back =
                changed.apply(&restore(&changed, &[changed.line_at(changed.len() - 1).unwrap().id()].into())).unwrap();
            assert_same_look("changed", &changed, &back.document, &then);
            text(&files[0].document)
        };
        let old = linked.line(line("3 4")).unwrap().meaning().shape().unwrap().clone();
        let mut new = (*old).clone();
        new.points_mut()[0] = old.points()[1];
        new.points_mut()[1] = old.points()[0];
        let turned = of(Change::Replace(line("3 4"), new.to_string()).into());
        let changed: Vec<_> = turned.lines().zip(sub.lines()).filter(|(now, before)| now != before).collect();
        assert!(matches!(changed[..], [(_, before)] if before == face), "{turned}");
        assert_eq!(of(Change::Remove(line("3 4")).into()), sub.replace(&format!("{face}\n"), ""));
        let named = of(Change::Replace(line("0 // 0 Sub"), "0 // 0 Better".into()).into());
        assert_eq!(named, sub.replacen("0 Sub", "0 Better", 1));
        let added = of(Change::Insert(ldraw::Place::After(line("0 // note")), vec!["2 24 1 2 3 4 5 6".into()]).into());
        assert_eq!(added.lines().count(), sub.lines().count() + 1);
    }
}

/// proves: INT-140
#[test]
#[ignore = "needs oracle/setup"]
fn official_files_come_back_to_the_letter() {
    let mut library = oracle::library();
    let mut count = 0;
    for name in ["3001", "3024", "3626bp01", "973p1b", "32062", "2654a", "4510086c", "3069bpb1", "6249", "3820"] {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../.reference/library/parts/");
        let Ok(bytes) = std::fs::read(format!("{path}{name}.dat")) else { continue };
        let mut now = Document::read(&bytes);
        oracle::load(&mut library, &now);
        for _ in 0..3 {
            let referring = references(&now);
            count += referring.len();
            now = now.apply(&inline(&now, None, &library, &referring, Inlining::Linked)).unwrap().document;
            let (files, wrong) = spread(&now, &library);
            assert!(wrong.is_empty(), "{name}: {wrong:?}");
            if let Some(file) = files.first() {
                let old = library.document(&FileKey::new(Layer::Official, &file.path)).unwrap();
                let differs = old.lines().zip(file.document.lines()).find(|(a, b)| a.text() != b.text());
                panic!("{name}: {}: {:?}", file.path, differs.map(|(a, b)| (a.text().to_owned(), b.text().to_owned())));
            }
        }
    }
    assert!(count > 400, "{count}");
}

/// proves: FMT-093a
#[test]
fn inlining_keeps_what_belongs_to_a_file() {
    let library = library(&[
        ("solid.dat", "0 !LPE CONST w = 2\n0 !LPE CSG_CUBOID a 16 w 0 0 1 0 0 0 1 0 0 0 1\n0 !LPE CSG_COMPILE a"),
        (
            "picture.dat",
            "0 !TEXMAP START PLANAR 0 0 0 1 0 0 0 1 0 a.png\n0 !: 3 16 0 0 0 1 0 0 0 1 0\n0 !TEXMAP FALLBACK\n3 4 0 0 0 1 0 0 0 1 0\n0 !TEXMAP END",
        ),
        ("open.dat", "3 16 0 0 0 1 0 0 0 1 0"),
        ("ring.dat", "1 16 0 0 0 1 0 0 0 1 0 0 0 1 ring.dat"),
    ]);
    let at = |name: &str| format!("1 4 5 0 0 1 0 0 0 1 0 0 0 1 {name}");
    let plain = |part: &str| text(&inlined(part, &library, Inlining::Plain));
    assert_eq!(
        plain(&format!("0 !LPE CSG_CUBOID a-6 16 0 0 0 1 0 0 0 1 0 0 0 1\n{}", at("solid.dat")))
            .split_once('\n')
            .unwrap()
            .1,
        "0 !LPE CSG_CUBOID a-7 16 7 0 0 1 0 0 0 1 0 0 0 1\n\
         0 !LPE CSG_TRANSFORM a-7 a-7-coloured 4 0 0 0 1 0 0 0 1 0 0 0 1\n0 !LPE CSG_COMPILE a-7-coloured"
    );
    assert_eq!(
        plain(&at("picture.dat")),
        "0 !TEXMAP START PLANAR 5 0 0 6 0 0 5 1 0 a.png\n0 !: 3 4 5 0 0 6 0 0 5 1 0\n0 !TEXMAP FALLBACK\n\
         3 4 5 0 0 6 0 0 5 1 0\n0 !TEXMAP END"
    );
    // Both sides of a file that doesn't tell its fronts are seen.
    assert_eq!(
        plain(&format!("0 BFC CERTIFY CCW\n{}", at("open.dat"))),
        "0 BFC CERTIFY CCW\n0 BFC NOCLIP\n3 4 5 0 0 6 0 0 5 1 0\n0 BFC CLIP"
    );
    for name in ["ring.dat", "missing.dat"] {
        assert_eq!(text(&inlined(&at(name), &library, Inlining::Deep)), at(name));
    }
}

/// proves: FMT-093 TXT-065 TXT-066
#[test]
#[ignore = "needs oracle/setup"]
fn official_parts_look_the_same() {
    let mut library = oracle::library();
    let names =
        ["3001", "3024", "3626bp01", "973p1b", "32062", "2654a", "u9328ap02", "4510086c", "3069bpb1", "6249", "3820"];
    for name in names {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../.reference/library/parts/");
        let Ok(bytes) = std::fs::read(format!("{path}{name}.dat")) else { continue };
        let document = Document::read(&bytes);
        oracle::load(&mut library, &document);
        for how in ALL {
            let mut now = document.clone();
            // Several times, so that what is inside of the files is seen too.
            for _ in 0..3 {
                now = now.apply(&inline(&now, None, &library, &references(&now), how)).unwrap().document;
            }
            assert_same_look(&format!("{name} {how:?}"), &document, &now, &library);
            if how == Inlining::Deep {
                assert_eq!(references(&now).len(), 0, "{name}");
            }
        }
        println!("{name}: {} lines", document.len());
    }
}
