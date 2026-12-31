//! Tools that cut and find where things meet, compared with the original program.
#![allow(clippy::unwrap_used, clippy::panic, reason = "a test may stop")]

mod common;

use std::collections::{BTreeMap, BTreeSet};

use decimal::Decimal;
use ldraw::{Colour, Document, FileKey, Layer, Library, Meaning, Palette, Place, ShapeKind, flatten};
use mesh::crossing::{crossing, inner_point, pierces, triangles};
use mesh::{Matrix, Vector, VertexKey};
use oracle::Shows;
use tools::{Fonts, Input, Select, Selection, SettingValue, Tool};

type Line = [Vector; 2];

fn lines(text: &str) -> Vec<Line> {
    let document = Document::parse(text);
    let shape = |line: &std::sync::Arc<ldraw::Line>| match line.meaning() {
        Meaning::Shape(shape) if shape.kind() == ShapeKind::Line => {
            Some([shape.points()[0].real(), shape.points()[1].real()])
        }
        _ => None,
    };
    document.lines().filter_map(shape).collect()
}

/// The parts of a line, from 0 to 1, that no other line covers.
fn uncovered(line: &Line, others: &[Line]) -> f64 {
    let [from, to] = *line;
    let length = (to - from).length();
    let Some(way) = (to - from).unit() else { return 0.0 };
    let mut covered = Vec::new();
    for other in others {
        if other.iter().all(|end| (*end - from).cross(way).length() < 0.002) {
            let [a, b] = other.map(|end| (end - from).dot(way));
            covered.push((a.min(b), a.max(b)));
        }
    }
    covered.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut end = 0.0_f64;
    let mut open = 0.0;
    for (from, to) in covered {
        open += (from.min(length) - end).max(0.0);
        end = end.max(to.min(length));
    }
    open + (length - end).max(0.0)
}

/// The original goes through surfaces in the order of a hash set, so its lines come in other pieces: those that differ
/// must be covered by the others.
///
/// proves: GEA-130 DLG-040
#[test]
#[ignore = "needs oracle/setup"]
fn crossing_edges() {
    let mut library = oracle::library();
    let mut failed = Vec::new();
    for job in oracle::jobs("isecalc") {
        let scope =
            if job.settings.get("scope").is_some_and(|scope| scope == "0") { "everything" } else { "selection" };
        let setup = BTreeMap::from([("scope".to_owned(), scope.to_owned())]);
        let started = std::time::Instant::now();
        let (document, output) = common::run("crossing-edges", &job, &mut library, &setup);
        let time = started.elapsed();
        let text = document.apply(&output.unwrap().edit).unwrap().document.text();
        let ours = lines(&text);
        let theirs = lines(&job.result());
        println!("{}: {time:?}", job.name);
        if job.name == "u9411-f1.isecalc" {
            assert!(time.as_millis() < 850, "{time:?}");
        }
        let mut differences = job.differences(&text, 5e-6);
        differences.retain(|difference| {
            let (side, line) = difference.split_once(": ").unwrap();
            let others = if side == "only ours" { &theirs } else { &ours };
            lines(line.trim()).iter().any(|line| uncovered(line, others) > 0.01)
        });
        failed.extend(differences.iter().map(|difference| format!("{}\t{difference}", job.name)));
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// What a tool makes of a part with these files. The first lines are selected, as many as `selected` says.
fn changed(tool: &str, part: &str, files: &[(&str, &str)], selected: usize, words: &[(&str, &str)]) -> String {
    let document = Document::parse(part);
    let mut library = Library::default();
    for (name, text) in files {
        library.insert(FileKey::new(Layer::Project, name), Document::parse(text));
    }
    let lines = document.lines().take(selected).map(|line| line.id());
    let input = Input {
        document: &document,
        file: None,
        library: &library,
        palette: &Palette::default(),
        selection: &Selection::of_lines(lines),
        hidden: &Selection::default(),
        place: Place::End,
        fonts: &Fonts::default(),
        progress: &|_| {},
    };
    let words = words.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
    let output = Tool::named(tool).unwrap().run(&input, &words).unwrap();
    document.apply(&output.edit).unwrap().document.text()
}

/// Two files that use each other end where they meet again, and what crosses within one of them is left out.
#[test]
fn files_that_use_each_other_cross_once() {
    let place = "0 0 0 1 0 0 0 1 0 0 0 1";
    // Measuring lines only count in the part itself.
    let a = format!(
        "0 !LPE DISTANCE 16 0 0 0 1 0 0\n3 16 -5 -5 0 5 -5 0 0 5 0\n3 16 0 -4 -4 0 -4 4 0 4 0\n1 16 {place} b.dat"
    );
    let b = format!("3 16 -5 1 -5 5 1 -5 0 1 5\n1 16 {place} a.dat");
    let part = format!("1 16 {place} a.dat");
    let after = changed("crossing-edges", &part, &[("parts/a.dat", &a), ("parts/b.dat", &b)], 1, &[]);
    assert_eq!(lines(&after).len(), 2, "{after}");
}

/// A stencil that is seen from the side covers nothing, and neither does one that has no area.
#[test]
fn a_stencil_without_area_cuts_nothing() {
    for stencil in ["3 4 0 0 0 0 0 5 0 0 10", "3 4 0 0 0 1 0 5 2 0 10"] {
        let part = format!("{stencil}\n3 16 -10 -10 20 10 -10 20 -10 5 20");
        assert_eq!(changed("slice", &part, &[], 1, &[]), part);
    }
}

/// The other surface ends below the bend of this one, so that the cut has two parts.
#[test]
fn a_bent_surface_is_only_cut_where_the_other_one_is() {
    let part = "4 16 0 0 0 10 0 0 10 10 4 0 10 0\n4 16 -1 5 0 11 5 3.6 11 5 -5 -1 5 -5";
    let after = changed("cut-crossing", part, &[], 1, &[]);
    for end in ["0 5 0", "3 5 1.2", "5.666667 5 2", "10 5 2"] {
        assert!(after.lines().any(|line| line.starts_with('3') && line.contains(end)), "{end} is no corner:\n{after}");
    }
}

/// A picture that is only for one surface isn't on another one after that is cut.
#[test]
fn what_is_only_for_a_line_goes_with_it() {
    let next = "0 !TEXMAP NEXT PLANAR 0 0 0 10 0 0 0 0 10 a.png";
    let others = "4 16 0 -10 -30 0 -10 30 0 10 30 0 10 -30\n3 16 50 0 0 60 0 0 50 0 10";
    let part = format!("4 16 -20 0 -20 -20 0 20 20 0 20 20 0 -20\n{next}\n{others}\n{next}\n3 16 0 9 0 1 9 0 0 9 1");
    let after = changed("cut-crossing", &format!("{next}\n\n{part}"), &[], 3, &[]);
    assert_eq!(after.matches("0 !TEXMAP NEXT").count(), 2, "{after}");
    assert!(after.contains(&format!("{next}\n{others}")), "{after}");
}

/// Lines that say something about the next one stay with it, and none gets lost.
#[test]
fn halving_keeps_statements_with_their_lines() {
    let place = "0 0 5 1 0 0 0 1 0 0 0 1 box.dat";
    let part = format!(
        "3 16 0 0 5 1 0 5 0 1 5\n0 !TEXMAP START PLANAR 0 0 0 10 0 0 0 0 10 a.png\n0 !: 0 BFC INVERTNEXT\n\
         0 !: 1 16 {place}\n0 !TEXMAP END\n0 BFC INVERTNEXT\n\n1 16 {place}\n0 BFC INVERTNEXT\n0 // done\n\
         0 BFC INVERTNEXT"
    );
    let after = changed("halve", &part, &[], 0, &[]);
    let count = |text: &str| after.matches(text).count();
    assert_eq!((count("0 !: 0 BFC INVERTNEXT\n0 !: 1 16"), count("0 !: 0 BFC")), (1, 1), "{after}");
    assert_eq!(count("\n0 BFC INVERTNEXT\n\n1 16"), 1, "{after}");
    assert_eq!((count("0 BFC INVERTNEXT\n0 // done"), count("INVERTNEXT")), (3, 8), "{after}");
}

fn setup(words: Vec<(&'static str, String)>) -> tools::Setup {
    words.into_iter().map(|(name, value)| (name.to_owned(), value)).collect()
}

/// What the part is after a job, without everything that isn't shown if the job asks for that.
fn done(tool: &str, job: &oracle::Job, library: &mut ldraw::Library, setup: &tools::Setup) -> String {
    let started = std::time::Instant::now();
    let (document, output) = common::run(tool, job, library, setup);
    println!("{}: {:?}", job.name, started.elapsed());
    let output = output.unwrap();
    let applied = document.apply(&output.edit).unwrap();
    if job.shows == Shows::Part {
        return applied.document.text();
    }
    let hide = output.hide.unwrap();
    let added = hide.added.iter().map(|at| applied.inserted[*at]);
    let hidden = hide.lines.iter().copied().chain(added).map(ldraw::Change::Remove).collect();
    applied.document.apply(&hidden).unwrap().document.text()
}

/// Fails if one of these jobs of the original has another result than our tool.
fn check(
    tool: &str,
    jobs: &[oracle::Job],
    tolerance: f64,
    translate: impl Fn(&common::Given) -> Vec<(&'static str, String)>,
) {
    let mut library = oracle::library();
    let mut failed = Vec::new();
    for job in jobs {
        let setup = setup(translate(&job.settings));
        let differences = job.differences(&done(tool, job, &mut library, &setup), tolerance);
        if !differences.is_empty() {
            let first: Vec<_> = differences.iter().take(12).map(String::as_str).collect();
            failed.push(format!("{}: {} differences\n  {}", job.name, differences.len(), first.join("\n  ")));
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// The original keeps only seven digits of the pieces, so they may differ by more than their sixth place.
///
/// proves: GEA-131 GEA-133
#[test]
#[ignore = "needs oracle/setup"]
fn cut_crossing() {
    let mut jobs = oracle::jobs("intersector");
    jobs.retain(|job| !job.settings.contains_key("colourise"));
    check("cut-crossing", &jobs, 5e-5, |given| {
        let words = |(name, value): (&String, &String)| match name.as_str() {
            "hidingOther" => ("alone", value.clone()),
            "ignoreSubfileContent" => ("subfiles", (value == "false").to_string()),
            other => panic!("{other}"),
        };
        given.iter().filter(|(name, _)| *name != "hidden").map(words).collect()
    });
}

fn shapes(text: &str) -> Vec<ldraw::Shape> {
    let document = Document::parse(text);
    let shape = |line: &std::sync::Arc<ldraw::Line>| match line.meaning() {
        Meaning::Shape(shape) => Some((**shape).clone()),
        _ => None,
    };
    document.lines().filter_map(shape).collect()
}

fn is_near(a: &ldraw::Point, b: &ldraw::Point, tolerance: f64) -> bool {
    (*a - *b).real().length() < tolerance
}

/// The lines without a partner whose points are all near its own, in any order. The usual comparison orders the corners
/// first, which tiny differences can change.
fn different(job: &oracle::Job, text: &str, tolerance: f64, has_colour: bool) -> Vec<String> {
    let [ours, theirs] = [text, &job.result()].map(shapes);
    let is_same = |a: &ldraw::Shape, b: &ldraw::Shape| {
        a.kind() == b.kind()
            && (a.colour == b.colour || !has_colour)
            && a.points().iter().all(|a| b.points().iter().any(|b| is_near(a, b, tolerance)))
    };
    let mut differences = job.differences(text, tolerance / 2.0);
    differences.retain(|difference| {
        let (side, line) = difference.split_once(": ").unwrap();
        let others = if side == "only ours" { &theirs } else { &ours };
        !shapes(line.trim()).iter().any(|shape| others.iter().any(|other| is_same(shape, other)))
    });
    differences.into_iter().map(|difference| format!("{}\t{difference}", job.name)).collect()
}

/// The original counts what a line through a piece hits on both sides together, so it can't tell inside from outside
/// (D-24). An odd number, which it does see, means that the two sides disagree. Surfaces hit themselves as well, so
/// there it is 14; for lines it is 0 or 1. The pieces themselves are the same.
///
/// proves: GEA-132
#[test]
#[ignore = "needs oracle/setup"]
fn cut_colours() {
    let mut library = oracle::library();
    let mut failed = Vec::new();
    let mut compared = 0;
    for job in oracle::jobs("intersector").iter().filter(|job| job.settings.contains_key("colourise")) {
        let text = done("cut-crossing", job, &mut library, &BTreeMap::from([("colours".into(), "true".into())]));
        let before = shapes(&job.part().text());
        let [ours, theirs] = [&text, &job.result()].map(|text| {
            let mut pieces = shapes(text);
            pieces.retain(|piece| !before.contains(piece));
            pieces
        });
        failed.extend(different(job, &text, 1e-4, false));
        // The looked at point of a piece depends on the order of its corners. Lines often lie on the edge of a surface.
        for (own, piece) in ours.iter().flat_map(|own| theirs.iter().map(move |piece| (own, piece))) {
            let is_same =
                own.kind() == piece.kind() && own.points().iter().zip(piece.points()).all(|(a, b)| is_near(a, b, 1e-4));
            if is_same && piece.kind().is_face() {
                compared += 1;
                if (piece.colour == Colour::Code(14)) != (own.colour == Colour::Code(7)) {
                    failed.push(format!("{}: {piece} and {own}", job.name));
                }
            }
        }
    }
    assert!(compared > 90, "only {compared} pieces have their corners in the same order");
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// A closed box from -10 to 10.
const BOX: &str = "4 16 -10 -10 -10 10 -10 -10 10 10 -10 -10 10 -10\n4 16 -10 -10 10 10 -10 10 10 10 10 -10 10 10
4 16 -10 -10 -10 10 -10 -10 10 -10 10 -10 -10 10\n4 16 -10 10 -10 10 10 -10 10 10 10 -10 10 10
4 16 -10 -10 -10 -10 10 -10 -10 10 10 -10 -10 10\n4 16 10 -10 -10 10 10 -10 10 10 10 10 -10 10";

/// proves: GEA-132
#[test]
fn colours_say_what_is_inside() {
    let pieces = |walls: &str, kind| {
        let part = format!("4 16 -21 1 -23 21 1 -23 21 1 23 -21 1 23\n2 24 -21 1 0 21 1 0\n{walls}");
        let text = changed("cut-crossing", &part, &[], 2, &[("colours", "true")]);
        let level = shapes(&text).into_iter().filter(move |shape| {
            shape.kind().is_face() == kind && shape.points().iter().all(|point| point[1] == Decimal::ONE)
        });
        let place = |shape: &ldraw::Shape| {
            let is_inside = |point: &ldraw::Point| [0, 2].iter().all(|axis| point[*axis].abs() <= Decimal::from(10));
            (shape.points().iter().all(is_inside), shape.colour.to_string())
        };
        level.map(|shape| place(&shape)).collect::<BTreeSet<_>>()
    };
    let colours =
        |inside: &str, outside: &str| BTreeSet::from([(true, inside.to_owned()), (false, outside.to_owned())]);
    assert_eq!(pieces(BOX, true), colours("11", "14"));
    assert_eq!(pieces(BOX, false), colours("1", "28"));
    // Without the wall that a look out of the box meets, nothing is inside of it for sure.
    let unsure = |kind, colour: &str| {
        let walls = |gap| BOX.lines().enumerate().filter(move |(at, _)| *at != gap).map(|(_, wall)| wall);
        let open = |gap| walls(gap).collect::<Vec<_>>().join("\n");
        (0..6).filter(|gap| pieces(&open(*gap), kind).contains(&(true, colour.to_owned()))).count()
    };
    assert_eq!((unsure(true, "7"), unsure(false, "0")), (2, 2));
}

/// How large all surfaces are together.
fn area(text: &str) -> f64 {
    let triangle = |[a, b, c]: [ldraw::Point; 3]| (b - a).cross(c - a).real().length() / 2.0;
    let faces = shapes(text).into_iter().filter(|shape| shape.kind().is_face());
    faces.map(|face| triangles(face.points()).map(triangle).sum::<f64>()).sum()
}

#[test]
#[ignore = "needs oracle/setup"]
fn cutting_loses_nothing() {
    let mut library = oracle::library();
    for job in oracle::jobs("intersector").iter().filter(|job| job.shows == Shows::Part) {
        let after = area(&done("cut-crossing", job, &mut library, &BTreeMap::new()));
        let before = area(&job.part().text());
        // Pieces that are as narrow as a line are left out.
        assert!((before - after).abs() < 1e-5 * before, "{}: {before} became {after}", job.name);
    }
}

fn vertices(text: &str) -> Vec<Vector> {
    let mut points = shapes(text);
    points.retain(|shape| shape.kind() == ShapeKind::Vertex);
    points.iter().map(|shape| shape.points()[0].real()).collect()
}

fn is_among(point: Vector, others: &[Vector]) -> bool {
    others.iter().any(|other| (*other - point).length() < 2e-6)
}

/// The original doesn't round these points.
///
/// proves: GEB-029
#[test]
#[ignore = "needs oracle/setup"]
fn points_in_surfaces() {
    let mut library = oracle::library();
    let mut failed = Vec::new();
    for job in oracle::jobs("linepiercing") {
        let setup = BTreeMap::from([("with".to_owned(), "surfaces".to_owned())]);
        let text = done("crossing-points", &job, &mut library, &setup);
        failed.extend(different(&job, &text, 2e-6, true));
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// Two lines may pass each other without touching. Then the original puts the point on the one that a hash set gives it
/// last, unless there are only two lines, and whether they cross at all can depend on it as well.
///
/// proves: GEB-028
#[test]
#[ignore = "needs oracle/setup"]
fn points_on_lines() {
    let mut library = oracle::library();
    for job in oracle::jobs("linecrossing") {
        let mut points = |on: &str| {
            let setup = BTreeMap::from([("on".to_owned(), on.to_owned())]);
            vertices(&done("crossing-points", &job, &mut library, &setup))
        };
        let theirs = vertices(&job.result());
        let chosen = job.settings.get("reference").map_or("last", String::as_str);
        if job.lines.as_ref().is_some_and(|lines| lines.len() == 2) {
            let ours = points(chosen);
            assert!(ours.len() == theirs.len() && ours.iter().all(|point| is_among(*point, &theirs)), "{}", job.name);
            continue;
        }
        let either: Vec<Vector> = points("first").into_iter().chain(points("last")).collect();
        assert!(theirs.iter().all(|point| is_among(*point, &either)), "{} has more", job.name);
        let document = job.part();
        let shapes = flatten(&document, None, &library).shapes;
        let is_chosen = |placed: &&ldraw::Placed| {
            placed.shape.kind() == ShapeKind::Line
                && job.lines.as_ref().is_none_or(|lines| {
                    lines.is_empty() || lines.contains(&(document.position(placed.line).unwrap() + 1))
                })
        };
        let lines = shapes.iter().filter(is_chosen).map(|placed| <[ldraw::Point; 2]>::try_from(placed.shape.points()));
        let lines: Vec<_> = lines.map(Result::unwrap).collect();
        for (at, a) in lines.iter().enumerate() {
            for b in &lines[at + 1..] {
                let ends = a.iter().chain(b).map(|end| VertexKey::new(*end)).collect::<BTreeSet<_>>();
                if let (4, Some(first), Some(last)) = (ends.len(), crossing(*b, *a), crossing(*a, *b)) {
                    let found = [first, last].iter().any(|point| is_among(point.real(), &theirs));
                    assert!(found, "{}: {a:?} and {b:?}", job.name);
                }
            }
        }
    }
}

/// The colour of the surface at a point, if there is one.
fn colour_at(point: Vector, faces: &[ldraw::Shape]) -> Option<Colour> {
    let is_here = |face: &&ldraw::Shape| {
        let corners: Vec<Vector> = face.points().iter().map(|point| point.real()).collect();
        let up = Vector([0.0, 0.0, 1.0]);
        triangles(&corners).any(|half| pierces([point - up, point + up], half))
    };
    faces.iter().find(is_here).map(|face| face.colour)
}

/// The original flips edges by chance until the triangles are less narrow, so they differ each time. It fills the
/// notches around an outline as well. What is compared is the colour in the middle of every triangle of both.
///
/// proves: GEA-136
#[test]
#[ignore = "needs oracle/setup"]
fn pattern() {
    let mut library = oracle::library();
    for job in oracle::jobs("lines2pattern").iter().filter(|job| job.shows == Shows::Part) {
        let before = shapes(&job.part().text());
        let [ours, theirs] = [done("pattern", job, &mut library, &BTreeMap::new()), job.result()].map(|text| {
            let mut faces = shapes(&text);
            faces.retain(|shape| shape.kind().is_face() && !before.contains(shape));
            faces
        });
        println!("{} {}", ours.len(), theirs.len());
        let middle = |face: &ldraw::Shape| inner_point([0, 1, 2].map(|at| face.points()[at].real()));
        for face in &ours {
            assert_eq!(Some(face.colour), colour_at(middle(face), &theirs), "{}: {face}", job.name);
        }
        for face in &theirs {
            let own = colour_at(middle(face), &ours);
            assert!(
                own == Some(face.colour) || own.is_none() && face.colour == Colour::MAIN,
                "{}: {face} {own:?}",
                job.name
            );
        }
        let front = |face: &ldraw::Shape| {
            let [a, b, c] = [0, 1, 2].map(|at| face.points()[at].real());
            (b - a).cross(c - a).0[2] > 0.0
        };
        assert!(ours.iter().chain(&theirs).all(|face| front(face) == front(&ours[0])), "{}", job.name);
    }
}

/// proves: GEA-136
#[test]
fn patterns_need_a_flat_closed_outline() {
    let tried = |points: &[&str]| {
        let lines: Vec<String> = points.windows(2).map(|ends| format!("2 24 {} {}", ends[0], ends[1])).collect();
        common::change("pattern", &lines.join("\n"), &[])
    };
    let refused = |points: &[&str]| tried(points).unwrap_err().to_string();
    assert_eq!(refused(&["0 0 0", "10 0 0", "10 10 0", "0 10 0"]), "The outline has an open end");
    assert_eq!(refused(&["0 0 0", "10 0 0", "10 10 5", "0 10 0", "0 0 0"]), "The outline isn't flat");
    assert_eq!(refused(&["0 0 0", "10 0 0", "20 0 0", "0 0 0"]), "The outline has no area");
    // Ends that differ by less than anybody can see make no difference.
    for end in ["0 0 0", "0 0 -.000001", "-.0005 0 0", "0 0 .0005"] {
        let (text, output) = tried(&["0 0 0", "10 0 0", "10 10 0", "0 10 0", end]).unwrap();
        assert!((area(&text) - 100.0).abs() < 1e-2 && output.select == Select::Added, "{text}");
    }
}

/// The plane of a job of the original, in our words.
fn halving(given: &common::Given) -> Vec<(&'static str, String)> {
    let word = |value: &str, words: &[&str]| words[value.parse::<usize>().unwrap()].to_owned();
    let words = |(name, value): (&String, &String)| match name.as_str() {
        "splitPlane" => ("front", word(value, &["z", "y", "x", "-z", "-y", "-x"])),
        "hideLevel" => ("show", word(value, &["all", "between", "front", "behind"])),
        "offset" => ("at", value.clone()),
        "precision" => ("snap", value.clone()),
        "cutAcross" => ("cut", value.clone()),
        "colourise" => ("colours", value.clone()),
        "validate" => ("check", value.clone()),
        other => panic!("{other}"),
    };
    given.iter().map(words).collect()
}

/// proves: GEB-038 GEB-039 GEB-040 GEB-042 GEB-043 GEB-044
#[test]
#[ignore = "needs oracle/setup"]
fn halve() {
    let mut jobs = oracle::jobs("symsplitter");
    jobs.retain(|job| !job.settings.contains_key("cutAcross"));
    check("halve", &jobs, 1e-6, halving);
}

/// What is in front of the plane, between and behind it.
fn sections(text: &str) -> Vec<Vec<ldraw::Shape>> {
    text.split("0 !LPE TODO SymSplitter").skip(1).map(shapes).collect()
}

/// Whether a surface or a line lies on others of its kind and colour.
fn is_covered(shape: &ldraw::Shape, others: &[ldraw::Shape]) -> bool {
    let others = others.iter().filter(|other| other.colour == shape.colour);
    let points = |shape: &ldraw::Shape| shape.points().iter().map(|point| point.real()).collect::<Vec<_>>();
    let ends = |shape: &ldraw::Shape| <[Vector; 2]>::try_from(&points(shape)[..2]).unwrap();
    if !shape.kind().is_face() {
        let others: Vec<Line> = others.filter(|other| other.kind() == shape.kind()).map(ends).collect();
        return uncovered(&ends(shape), &others) < 0.01;
    }
    let others: Vec<Vec<Vector>> = others.filter(|other| other.kind().is_face()).map(points).collect();
    triangles(&points(shape)).all(|[a, b, c]| {
        let Some(front) = (b - a).cross(c - a).unit() else { return true };
        let (middle, up) = (inner_point([a, b, c]), front * 1e-3);
        others.iter().any(|other| triangles(other).any(|half| pierces([middle - up, middle + up], half)))
    })
}

/// Sorting again replaces the headings of the first time.
#[test]
fn halves_have_one_heading_each() {
    let once = changed(
        "halve",
        "0 Part\n0 BFC CERTIFY CCW\n3 16 0 0 5 10 0 5 0 10 5\n3 16 0 0 -5 10 0 -5 0 10 -5",
        &[],
        0,
        &[],
    );
    assert_eq!(once.matches("SymSplitter").count(), 3);
    assert_eq!(changed("halve", &once, &[], 0, &[]), once);
}

/// Everything is in the same section as in the original. What it cuts, it also cuts where other surfaces meet it, so its
/// pieces are smaller, but they make the same surfaces.
///
/// proves: GEB-037 GEB-041
#[test]
#[ignore = "needs oracle/setup"]
fn halve_sections() {
    let mut library = oracle::library();
    let mut failed = Vec::new();
    for job in oracle::jobs("symsplitter").iter().filter(|job| job.shows == Shows::Part) {
        let text = done("halve", job, &mut library, &setup(halving(&job.settings)));
        let (ours, theirs) = (sections(&text), sections(&job.result()));
        assert!(ours.len() == 3 && theirs.len() == 3, "{}", job.name);
        let known = job.differences(&text, 1e-6);
        for (at, (ours, theirs)) in ours.iter().zip(&theirs).enumerate() {
            let mut only = |side: &str, shapes: &[ldraw::Shape], others: &[ldraw::Shape]| {
                let sorted = shapes.iter().filter(|shape| shape.kind() != ShapeKind::Vertex);
                let missing = sorted.filter(|shape| !is_covered(shape, others)).map(|shape| format!("{side}{shape}"));
                // What `oracle/fixes.tsv` lists isn't among the differences.
                let missing = missing.filter(|line| known.is_empty() || known.contains(line));
                failed.extend(missing.map(|line| format!("{} {at}\t{line}", job.name)));
            };
            only("only ours:   ", ours, theirs);
            only("only theirs: ", theirs, ours);
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// The view of a job, in our words.
fn slicing(given: &common::Given) -> Vec<(&'static str, String)> {
    let words = |(name, value): (&String, &String)| match name.as_str() {
        "view" => {
            let rows: Vec<Decimal> = value.split_whitespace().map(|number| number.parse().unwrap()).collect();
            let rows = [0, 3, 6].map(|at| Vector([rows[at], rows[at + 1], rows[at + 2]]));
            ("view", Matrix::from_columns(rows).write())
        }
        "useRectifier" => ("join", value.clone()),
        other => panic!("{other}"),
    };
    given.iter().filter(|(name, _)| *name != "hidden").map(words).collect()
}

/// The original looks along a direction in 32-bit floats, which moves points on surfaces that are seen almost from the
/// side.
///
/// proves: GEA-134
#[test]
#[ignore = "needs oracle/setup"]
fn slice() {
    let mut library = oracle::library();
    let mut failed = Vec::new();
    for job in oracle::jobs("slicerpro") {
        let text = done("slice", &job, &mut library, &setup(slicing(&job.settings)));
        failed.extend(different(&job, &text, 2e-4, true));
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// The original joins the pieces with its Rectifier, which other tests compare. The pieces come in the order of their
/// addresses in memory, so what it joins differs from time to time: 324 to 326 quads for the cone.
///
/// proves: GEA-135
#[test]
#[ignore = "needs oracle/setup"]
fn slice_and_join() {
    let mut library = oracle::library();
    let mut quads = 0;
    for job in oracle::jobs("slicerpro") {
        let cut = |library: &mut Library, join: &str| {
            let mut words = slicing(&job.settings);
            words.retain(|(name, _)| *name != "join");
            words.push(("join", join.to_owned()));
            let (document, output) = common::run("slice", &job, library, &setup(words));
            document.apply(&output.unwrap().edit).unwrap()
        };
        let (pieces, joined) = (cut(&mut library, "false"), cut(&mut library, "true"));
        if pieces.inserted.is_empty() {
            continue;
        }
        let selection = Selection::of_lines(pieces.inserted);
        let words = setup(vec![("scope", "selection".to_owned())]);
        let empty = Selection::default();
        let output = common::run_on(
            &pieces.document,
            "join-rectangles",
            (&selection, &empty),
            (&library, &Palette::default()),
            &words,
        )
        .unwrap();
        let after = pieces.document.apply(&output.edit).unwrap().document;
        let sorted = |document: &Document| document.lines().map(|line| line.text().to_owned()).collect::<BTreeSet<_>>();
        assert_eq!(sorted(&joined.document), sorted(&after), "{}", job.name);
        quads += output.counts[0].number;
    }
    assert!(quads > 300, "only {quads} quads");
}

/// The original calculates with 32-bit floats and takes only corners that are equal to 0.00000001 for one, so it also
/// finds surfaces that meet in nothing but a corner. We find all others that it finds, and no more. It breaks off at a
/// quad with a half without area, before it has found anything.
///
/// proves: GEB-023 DLG-047
#[test]
#[ignore = "needs oracle/setup"]
fn find_overlaps() {
    let mut library = oracle::library();
    let mut failed = Vec::new();
    for job in oracle::jobs("overlaps") {
        let compared = match job.settings["scope"].as_str() {
            "0" => "everything",
            "1" => "against",
            _ => "among",
        };
        let setup = setup(vec![("compare", compared.to_owned())]);
        let started = std::time::Instant::now();
        let (document, output) = common::run("find-overlaps", &job, &mut library, &setup);
        println!("{}: {:?}", job.name, started.elapsed());
        let output = output.unwrap();
        assert!(output.edit.changes.is_empty(), "{}", job.name);
        let Select::These(selection) = output.select else { panic!("{} selects nothing", job.name) };
        let name = |line, place: Option<u32>| match (document.position(line).unwrap() + 1, place) {
            (number, Some(place)) => format!("inside {number} {place}"),
            (number, None) => format!("line {number}"),
        };
        let inside = selection.inside.iter().map(|(line, place)| name(*line, Some(*place)));
        let ours: BTreeSet<String> = selection.lines.iter().map(|line| name(*line, None)).chain(inside).collect();
        let result = job.result();
        let theirs: BTreeSet<String> = result.lines().filter(|line| !line.is_empty()).map(str::to_owned).collect();

        let faces =
            flatten(&document, None, &library).shapes.into_iter().filter(|placed| placed.shape.kind().is_face());
        let faces = faces.map(|placed| {
            let corners: Vec<Vector> = placed.shape.points().iter().map(|point| point.real()).collect();
            (name(placed.line, placed.inside), corners)
        });
        let faces: BTreeMap<String, Vec<Vector>> = faces.collect();
        let is_line = |[a, b, c]: [Vector; 3]| (b - a).cross(c - a).length() < 1e-9;
        if faces.values().flat_map(|corners| triangles(corners)).any(is_line) {
            assert!(theirs.is_empty() && !ours.is_empty(), "{}", job.name);
            continue;
        }
        failed.extend(ours.difference(&theirs).map(|name| format!("{}\tonly ours:   {name}", job.name)));
        let meets_in_a_corner = |name: &&String| {
            let shared = |other: &[Vector]| {
                let is_shared = |corner: &&Vector| other.iter().any(|end| (*end - **corner).length() < 1e-3);
                faces[*name].iter().filter(is_shared).count()
            };
            faces.iter().any(|(other, corners)| other != *name && shared(corners) == 1)
        };
        let missing = theirs.difference(&ours).filter(|name| !meets_in_a_corner(name));
        failed.extend(missing.map(|name| format!("{}\tonly theirs: {name}", job.name)));
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// The pieces show the same side as the surface they lie on, from wherever the stencil is seen.
///
/// proves: GEA-134
#[test]
fn pieces_keep_the_front_of_what_is_cut() {
    for surface in ["3 16 0 0 1 0 10 1 10 0 1", "3 16 0 0 1 10 0 1 0 10 1"] {
        let front = |text: &str| {
            let fronts = shapes(text).into_iter().filter(|shape| shape.points()[0][2].to_f64() > 0.5);
            let fronts = fronts.map(|shape| match shape.points() {
                [a, b, c, ..] => Vector::normal([*a, *b, *c])[2].is_negative(),
                _ => panic!("no surface"),
            });
            fronts.collect::<Vec<_>>()
        };
        let after = changed("slice", &format!("3 4 -1 -1 0 1 -1 0 0 1 0\n{surface}"), &[], 1, &[]);
        assert_eq!(front(&after), front(surface), "{after}");
    }
}

/// A corner that is moved onto the plane isn't across it any more.
///
/// proves: GEB-040
#[test]
fn what_is_snapped_to_the_plane_is_not_cut() {
    let words = [("snap", "1"), ("cut", "true")];
    let after = changed("halve", "3 16 0 0 -.5 10 0 5 0 10 5", &[], 0, &words);
    let surfaces: Vec<_> = after.lines().filter(|line| line.starts_with('3')).collect();
    assert_eq!(surfaces, ["3 16 0 0 0 10 0 5 0 10 5"]);
}

/// proves: GEA-131
#[test]
fn a_line_that_only_ends_on_a_surface_stays() {
    let part = "2 24 0 0 0 0 5 0\n3 16 -10 0 -10 10 0 -10 0 0 10";
    assert_eq!(changed("cut-crossing", part, &[], 1, &[]), part);
}
