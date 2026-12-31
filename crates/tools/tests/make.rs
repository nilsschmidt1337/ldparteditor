//! Primitives, primitives with finer curves, rings and cones, and text, against the original program.
#![allow(clippy::unwrap_used, clippy::panic, reason = "a test may stop")]

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use common::{Given, run};
use decimal::Decimal;
use ldraw::primitive::{Band, Form, Primitive, Quality, Side, Torus};
use ldraw::{Change, Document, Edit, FileKey, Layer, Library, Meaning, Palette, Place, Point, flatten};
use mesh::Vector;
use tools::{Coverage, Fonts, Input, MakePrimitive, Refusal, Selection, Settings, Setup, Tool, Unreadable, coverage};

/// The settings of the dialog of the original in our words.
fn primitive_settings(given: &Given) -> Setup {
    let number = |name: &str, usual: &str| given.get(name).cloned().unwrap_or_else(|| usual.to_owned());
    let look = match given.get("type").map_or("0", String::as_str) {
        "0" => "circle",
        "1" => "ring",
        "2" => "cone",
        "3" => "torus",
        "4" => "cylinder",
        "-4" => "plain-cylinder",
        "-5" => "sloped-cylinder",
        "-6" => "convex-sloped-cylinder",
        "-7" => "helical-cylinder",
        "-8" => "helical-edge",
        "-9" => "sphere",
        "5" => "disc",
        "6" => "negative-disc",
        "7" => "truncated-negative-disc",
        "8" => "chord",
        "9" => "tangent",
        other => panic!("{other}"),
    };
    let side = ["inside", "outside", "tube"][number("side", "1").parse::<usize>().unwrap()];
    let settings = [
        ("look", look.to_owned()),
        ("detail", "own".into()),
        ("divisions", number("divisions", "16")),
        ("part", "own".into()),
        ("segments", number("segments", "4")),
        ("size", number("size", "1")),
        ("width", number("width", "1")),
        ("side", side.into()),
        ("major", number("major", "2")),
        ("minor", number("minor", "1")),
        ("mixed", "true".into()),
        ("across", number("across", "16")),
        ("clockwise", (number("ccw", "true") == "false").to_string()),
    ];
    settings.into_iter().map(|(name, value)| (name.to_owned(), value)).collect()
}

/// The whole file is compared: header, comments, surfaces, edges and conditional lines.
///
/// proves: GEB-102 GEB-103 GEB-104 GEB-105 GEB-106 GEB-107 GEB-108 GEB-109 GEB-110 GEB-111 GEB-112 GEB-113 GEB-114
/// proves: GEB-115 GEB-116 GEB-117 GEB-125
#[test]
#[ignore = "needs oracle/setup"]
fn primitives() {
    let mut failed = Vec::new();
    for job in oracle::jobs("primitive") {
        let primitive = MakePrimitive::read(&primitive_settings(&job.settings)).unwrap().primitive().unwrap();
        // The sphere is written as 32-bit floats, everything else with 4 places.
        let tolerance = if primitive.name().ends_with("sphe.dat") { 1e-6 } else { 0.0 };
        let differences = job.differences(&primitive.file(None), tolerance);
        if !differences.is_empty() {
            failed.push(format!(
                "{}: {}\n  {}",
                job.name,
                differences.len(),
                differences[..differences.len().min(8)].join("\n  ")
            ));
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// A shape without what makes no difference: from where it is written, and corners at the same place.
fn canonical(line: &str) -> Option<String> {
    let mut words = line.split_whitespace();
    let (kind, _colour) = (words.next()?, words.next()?);
    // Spheres are 32-bit floats in the original and have traces of them in the last places.
    let mut points: Vec<[Decimal; 3]> = Vec::new();
    let numbers: Vec<Decimal> = words.map(|word| word.parse::<Decimal>().unwrap().round_places(5)).collect();
    for point in numbers.as_chunks::<3>().0 {
        if kind == "5" || !points.contains(point) {
            points.push(*point);
        }
    }
    match (kind, points.len()) {
        ("2" | "5", _) if points.len() < 2 || points[0] == points[1] => return None,
        ("2", _) => points.sort(),
        ("5", _) => {
            points[..2].sort();
            points[2..].sort();
        }
        (_, ..3) => return None,
        _ => {
            let lowest = (0..points.len()).min_by_key(|at| points[*at]).unwrap();
            points.rotate_left(lowest);
        }
    }
    let kind = if kind == "4" && points.len() == 3 { "3" } else { kind };
    Some(points.iter().fold(kind.to_owned(), |mut text, [x, y, z]| {
        write!(text, " {x} {y} {z}").unwrap();
        text
    }))
}

/// All files of the library that are primitives, with what they say.
fn library_primitives() -> Vec<(String, Document)> {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../.reference/library/p/");
    let names = |sub: &'static str| {
        let files = std::fs::read_dir(format!("{folder}{sub}")).unwrap().flatten();
        files
            .map(move |file| format!("{sub}{}", file.file_name().to_string_lossy()))
            .filter(|name| name.ends_with(".dat"))
    };
    let names = ["", "8/", "48/"].into_iter().flat_map(names);
    names.map(|name| (name.clone(), Document::read(&std::fs::read(format!("{folder}{name}")).unwrap()))).collect()
}

/// Why a finer primitive differs from the original on purpose.
fn fixed(name: &str, document: &Document, quality: u32) -> Option<&'static str> {
    let name = name.rsplit('/').next().unwrap();
    if name.ends_with("cyls2.dat") && !name.starts_with("1-4") {
        return Some("place: less than a quarter was at another part of the circle than in the file");
    }
    if name.ends_with("con0.dat") {
        return Some(
            "control points: the lines of a full cone all bent at its tip, which doesn't say how its side bends",
        );
    }
    if name.ends_with("tang.dat") && !quality.is_multiple_of(16)
        || name.ends_with("ndis.dat") && !quality.is_multiple_of(16)
    {
        return Some("corners: a corner of the polygon in the middle of an edge was skipped, which left a gap");
    }
    let sizes = document.text();
    let says_sizes = sizes.contains("// Major Radius:") && sizes.contains("// Tube(Minor) Radius:");
    if name.starts_with(['t', 'r']) && !says_sizes {
        return Some("a torus that doesn't say its sizes became one with a tube as thick as the ring");
    }
    (name.starts_with('r') && name.ends_with("1000.dat")).then_some(
        "axis: lines that begin there had their control points there, too, and what is hardly any size was drawn",
    )
}

/// Whether two canonical shapes are the same but for the last place of 32-bit floats.
fn is_near(a: &str, b: &str) -> bool {
    let numbers = |line: &str| line.split(' ').map(|word| word.parse::<f64>().unwrap()).collect::<Vec<_>>();
    let (a, b) = (numbers(a), numbers(b));
    a.len() == b.len() && a.iter().zip(&b).all(|(a, b)| (a - b).abs() < 1.1e-5)
}

/// proves: GEB-134
#[test]
#[ignore = "needs oracle/setup"]
fn finer_primitives() {
    let library = library_primitives();
    let mut failed = Vec::new();
    for job in oracle::jobs("substitute") {
        let quality: u32 = job.settings["quality"].parse().unwrap();
        let mut theirs: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for file in job.result().split("0 FILE ").skip(1) {
            let (name, lines) = file.split_once('\n').unwrap();
            let is_seen = |line: &&str| {
                let line = Document::parse(line);
                !line.line_at(0).and_then(|line| line.meaning().shape()).is_some_and(|shape| shape.is_never_seen())
            };
            theirs.insert(name.to_owned(), lines.lines().filter(is_seen).filter_map(canonical).collect());
        }
        for (name, document) in &library {
            let ours = Primitive::finer(name, document, Quality::new(quality)).map(|primitive| -> BTreeSet<String> {
                primitive.shapes().iter().filter_map(|shape| canonical(&shape.to_string())).collect()
            });
            let theirs = theirs.remove(name);
            let is_known = ours.is_some() == theirs.is_some();
            let (ours, theirs) = (ours.unwrap_or_default(), theirs.unwrap_or_default());
            let only = |a: &BTreeSet<String>, b: &BTreeSet<String>| -> Vec<String> {
                a.difference(b).filter(|line| !b.iter().any(|other| is_near(line, other))).cloned().collect()
            };
            let (more, less) = (only(&ours, &theirs), only(&theirs, &ours));
            let is_same = is_known && more.is_empty() && less.is_empty();
            // What is bent too much between places that are hardly apart is divided.
            let is_divided =
                more.iter().all(|line| line.starts_with(['3', '5'])) && less.iter().all(|line| line.starts_with('4'));
            let is_fixed = is_divided
                || fixed(name, document, quality).is_some_and(|reason| match reason.split_once(':') {
                    Some(("control points", _)) => more.iter().chain(&less).all(|line| line.starts_with('5')),
                    Some(("axis", _)) => more.iter().all(|line| line.starts_with(['3', '5'])),
                    // The line at its lowest place has no length.
                    Some(("place", _)) => ours.len() + 1 == theirs.len(),
                    Some(_) => ours.len() >= theirs.len(),
                    None => ours.is_empty(),
                });
            if !is_same && !is_fixed {
                failed.push(format!("{} {name}: {:?} {:?}", job.name, more.first(), less.first()));
            }
        }
        assert!(theirs.is_empty(), "{theirs:?}");
    }
    assert!(failed.is_empty(), "{}\n{}", failed.len(), failed.join("\n"));
}

/// Whoever uses a file by its name gets what a finer primitive draws for it, so both have to be at the same place.
#[test]
#[ignore = "needs oracle/setup"]
fn primitives_are_where_their_files_are() {
    let bounds = |shapes: &mut dyn Iterator<Item = ldraw::Shape>| {
        let drawn = shapes.filter(|shape| shape.kind() != ldraw::ShapeKind::Conditional);
        mesh::Bounds::around(
            drawn.flat_map(|shape| shape.points().iter().map(|point| point.real()).collect::<Vec<_>>()),
        )
    };
    let mut library = oracle::library();
    let mut count = 0;
    for (name, document) in library_primitives() {
        let Some(primitive) = Primitive::finer(&name, &document, Quality::new(96)) else { continue };
        oracle::load(&mut library, &document);
        let file = bounds(&mut flatten(&document, None, &library).shapes.into_iter().map(|placed| placed.shape));
        let ours = bounds(&mut primitive.shapes().into_iter());
        // A piece of a disc that is cut off along its only edge is empty.
        let (Some(file), Some(ours)) = (file, ours) else { continue };
        let distance = (file.low - ours.low).length().max((file.high - ours.high).length());
        assert!(distance < 0.1 * file.size().length(), "{name}: {file:?} {ours:?}");
        count += 1;
    }
    assert!(count > 300, "{count}");
}

fn number(text: &str) -> Decimal {
    text.parse().unwrap()
}

fn band(size: &str, width: &str) -> Band {
    Band { size: number(size), width: number(width) }
}

/// proves: GEB-128
#[test]
fn only_some_primitives_fit_the_rules_of_the_library() {
    let is_official = |form: Form, divisions, segments| {
        let [normal, clockwise] =
            [false, true].map(|clockwise| Primitive::new(form, divisions, segments, clockwise).unwrap());
        assert!(!clockwise.is_official());
        normal.is_official()
    };
    assert!(is_official(Form::Disc, 16, 5) && is_official(Form::Disc, 48, 5));
    assert!(!is_official(Form::Disc, 8, 2) && !is_official(Form::Disc, 32, 8));
    assert!(is_official(Form::Ring(band("3", "1")), 16, 4) && is_official(Form::Cone(band("0", "1")), 16, 4));
    assert!(!is_official(Form::Ring(band("3.5", "1")), 16, 4) && !is_official(Form::Cone(band("3", "2")), 16, 4));
    let torus = Torus { side: Side::Outside, across: 16, major: number("2"), minor: number("1") };
    assert!(is_official(Form::Torus(torus), 16, 4) && !is_official(Form::Torus(torus), 16, 6));
    assert!(is_official(Form::TruncatedNegativeDisc, 16, 4) && !is_official(Form::TruncatedNegativeDisc, 16, 5));
}

/// proves: GEB-134A
#[test]
fn the_quality_is_a_multiple_of_8() {
    let edges = [0, 7, 8, 15, 16, 57, 95, 96, 97, u32::MAX].map(|typed| Quality::new(typed).edges());
    assert_eq!(edges, [8, 8, 8, 8, 16, 56, 88, 96, 96, 96]);
}

/// proves: ADD-015
#[test]
fn a_primitive_is_compared_with_a_sample() {
    let sample = Document::parse("0 A comment\n2 24 0 0 0 1 0 0\n2 24 1 0 0 1 1 0\n5 24 0 0 0 1 0 0 0 1 0 0 0 1\n");
    let text = Document::parse("0 Another\n2 24 0.0 0 0 1.00 0 0\n5 24 9 0 0 1 0 0 0 1 0 0 0 1\n2 24 7 0 0 1 1 0\n");
    let first_other = Some((4, "2 24 7 0 0 1 1 0".to_owned()));
    assert_eq!(coverage(&text, &sample), Some(Coverage { percent: 50.0, first_other }));
    assert_eq!(coverage(&sample, &sample), Some(Coverage { percent: 100.0, first_other: None }));
    assert_eq!(coverage(&text, &Document::parse("0 Only a comment\n")), None);
}

/// The primitive is what gets finer, not the line that refers to it, so the line keeps its faults.
///
/// proves: FMT-098b
#[test]
fn a_finer_primitive_hides_no_faults() {
    let coarse = Document::parse("0 Circle\n2 24 1 0 0 0 0 1\n");
    let finer = Primitive::finer("4-4edge.dat", &coarse, Quality::new(32)).unwrap().file(None);
    let mut library = Library::default();
    library.insert(FileKey::new(Layer::Official, "p/4-4edge.dat"), Document::parse(&finer));
    let drawn = |line: &str| {
        let part = Document::parse(line);
        let is_faulty = matches!(part.line_at(0).unwrap().meaning(), Meaning::Faulty(_));
        (is_faulty, flatten(&part, None, &library).shapes.len())
    };
    assert_eq!(drawn("1 16 0 0 0 1 0 0 0 1 0 0 0 1 4-4edge.dat"), (false, 32));
    assert_eq!(drawn("1 16 0 0 0 1 0 0 0 0 0 0 0 0 4-4edge.dat"), (true, 0));
}

/// What a square around the circle and the circle leave free is always the same, wherever the corners of the circle are.
#[test]
fn a_negative_disc_has_no_gaps() {
    let area = |divisions: u32, segments| {
        let disc = Primitive::new(Form::NegativeDisc, divisions, segments, false).unwrap();
        let triangles = disc.shapes().into_iter().map(|shape| {
            let [a, b, c] = [0, 1, 2].map(|at| shape.points()[at].map(Decimal::to_f64));
            ((b - a).cross(c - a)[1] / 2.0).abs()
        });
        let circle = f64::from(segments) * (std::f64::consts::TAU / f64::from(divisions)).sin() / 2.0;
        triangles.sum::<f64>() + circle
    };
    for divisions in [3, 4, 5, 6, 7, 8, 16, 30, 48, 50] {
        assert!((area(divisions, divisions) - 4.0).abs() < 0.002, "{divisions}: {}", area(divisions, divisions));
    }
}

/// Three corners on one line are no surface, so nothing is written for them.
#[test]
fn no_surface_is_a_line() {
    for form in [Form::NegativeDisc, Form::TruncatedNegativeDisc, Form::Tangent] {
        for (divisions, segments) in [(6, 2), (159, 40), (16, 16)] {
            for shape in Primitive::new(form, divisions, segments, false).unwrap().shapes() {
                let [a, b, c] = [0, 1, 2].map(|at| shape.points()[at]);
                assert!((b - a).cross(c - a) != Point::ZERO, "{form:?} {divisions} {segments}: {shape}");
            }
        }
    }
}

/// Names of files can say anything, so they must not lead to endless work, or to more than a full circle.
#[test]
fn fractions_in_names_have_limits() {
    let finer = |name: &str| Primitive::finer(name, &Document::parse(""), Quality::new(56));
    let whole = finer("4-4disc.dat");
    assert!(whole.is_some() && finer("7-6disc.dat") == whole && finer("101-100disc.dat") == whole);
    for name in ["99999999-100000000edge.dat", "1-361edge.dat", "0-4edge.dat", "4-0edge.dat", "+1-4edge.dat"] {
        assert_eq!(finer(name), None, "{name}");
    }
    let torus = Torus { side: Side::Tube, across: 361, major: number("2"), minor: number("1") };
    assert_eq!(Primitive::new(Form::Torus(torus), 16, 4, false), None);
}

/// Sizes have 4 places in names and files, so more of them must not make another primitive.
#[test]
fn sizes_of_primitives_have_4_places() {
    let primitive = |setup: &[(&str, &str)]| {
        let setup = setup.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
        MakePrimitive::read(&setup).unwrap().primitive()
    };
    let ring = primitive(&[("look", "ring"), ("size", "3.00001"), ("width", "1.00004")]).unwrap();
    assert!(ring.name() == "1-4ring3.dat" && ring.is_official());
    let thin = [("look", "torus"), ("side", "tube"), ("major", "1000"), ("minor", "0.0001")];
    let why = |setup: &[(&str, &str)]| primitive(setup).unwrap_err().to_string();
    assert_eq!(why(&thin), "The tube is too thin for a torus with this radius");
    let own = |look, divisions, part| [("look", look), ("detail", "own"), ("divisions", divisions), ("part", part)];
    assert_eq!(why(&own("sphere", "6", "4-4")), "The number of edges of a sphere has to be a multiple of 4");
    let many = [("part", "own"), ("segments", "17")];
    assert_eq!(why(&many), "The whole circle has only 16 edges");
}

#[test]
fn a_quarter_is_never_another_part_of_the_circle() {
    let made = |look: &str, divisions: &str, part: &str| {
        let setup = [("look", look), ("detail", "own"), ("divisions", divisions), ("part", part)];
        let setup = setup.map(|(name, value)| (name.to_owned(), value.to_owned())).into_iter().collect();
        MakePrimitive::read(&setup).unwrap().primitive().map(|made| made.name().to_owned())
    };
    assert_eq!(made("circle", "12", "3-4").unwrap(), "12\\3-4edge.dat");
    assert_eq!(made("circle", "10", "2-4").unwrap(), "10\\2-4edge.dat");
    for (divisions, part) in [("10", "1-4"), ("6", "3-4"), ("5", "2-4"), ("3", "1-4")] {
        assert!(matches!(made("circle", divisions, part), Err(Refusal::Impossible(_))), "{part} of {divisions}");
    }
    assert!(made("circle", "7", "4-4").is_ok());
}

/// The settings of the dialog of the original in our words. It counts parts of the circle in 48ths, from 0.
fn rings_settings(given: &Given) -> Setup {
    let is = |name: &str, usual: bool| given.get(name).map_or(usual, |value| value == "true");
    let text = |name: &str, usual: &str| given.get(name).cloned().unwrap_or_else(|| usual.to_owned());
    let choose = |first, a: &str, b: &str| if first { a.to_owned() } else { b.to_owned() };
    let parts = text("angle", "47").parse::<u32>().unwrap() + 1;
    let fine = is("usingHiRes", false);
    let settings = [
        ("slope", choose(is("usingCones", false), "cone", "ring")),
        ("radius1", text("radius1", "1")),
        ("radius2", text("radius2", "10")),
        ("height", text("height", "1")),
        ("fine", fine.to_string()),
        ("part", "own".to_owned()),
        ("segments", if fine { parts } else { parts / 3 }.to_string()),
        ("allowed", choose(is("usingExistingPrimitives", true), "existing", "any")),
        ("otherwise", choose(is("creatingNothingOnNoSolution", false), "nothing", "surfaces")),
    ];
    settings.into_iter().map(|(name, value)| (name.to_owned(), value)).collect()
}

/// Rings or cones inside each other.
struct Stack {
    /// The size and the scale of each one, and the heights where it is widest and narrowest.
    pieces: Vec<(f64, f64, [f64; 2])>,
    prefix: String,
}

impl Stack {
    /// The stack that lines make, if they are references to primitives with a size.
    fn read<'a>(lines: impl Iterator<Item = &'a str>) -> Option<Self> {
        let mut prefix = String::new();
        let piece = |line: &str| {
            let words: Vec<&str> = line.split_whitespace().collect();
            let number = |at: usize| words[at].parse::<f64>().unwrap();
            let name = words.last()?.strip_suffix(".dat")?;
            let kind = name.trim_end_matches(|character: char| character.is_ascii_digit());
            prefix = kind.to_owned();
            let size = name[kind.len()..].parse().ok().filter(|size| *size > 0.0)?;
            assert_eq!((words[0], number(5), number(13)), ("1", number(13), number(5)), "{line}");
            Some((size, number(5), [number(3), number(3) + number(9)]))
        };
        let pieces: Option<Vec<_>> = lines.map(piece).collect();
        pieces.filter(|pieces| !pieces.is_empty()).map(|pieces| Self { pieces, prefix })
    }

    /// Where it ends if it begins with this radius, without the rounding of its scales.
    fn end(&self, start: f64) -> f64 {
        self.pieces.iter().fold(start, |radius, (size, _, _)| radius * (1.0 + 1.0 / size))
    }

    /// Fails if there is a gap between two pieces, or if the slope changes.
    fn check(&self, name: &str, from: f64, to: f64, height: f64) {
        let (mut radius, end) = (from, self.end(from));
        assert!((-1e-7..=0.001_000_1).contains(&(end - to)), "{name}: ends at {end}");
        for (size, scale, [wide, narrow]) in &self.pieces {
            assert!((size * scale - radius).abs() < 1e-6 && *scale >= 0.1, "{name}: gap at {radius}");
            let above = |radius: f64| (radius - from) / (end - from) * height;
            assert!((narrow - above(radius)).abs() < 1e-6, "{name}: {narrow} {}", above(radius));
            radius = (size + 1.0) * scale;
            assert!((wide - above(radius)).abs() < 1e-6, "{name}: {wide} {}", above(radius));
        }
    }
}

/// The original looks for a stack by chance until somebody stops it, ours has to be at least as good: not more
/// primitives, and with as many of them no larger deviation. Everything else is the same.
///
/// proves: GEA-150 GEA-151 GEA-152 GEA-153 GEA-155 GEA-156
#[test]
#[ignore = "needs oracle/setup"]
fn rings_and_cones() {
    let mut library = oracle::library();
    let mut failed = Vec::new();
    for job in oracle::jobs("ringsandcones") {
        let setup = rings_settings(&job.settings);
        let (document, output) = run("rings-and-cones", &job, &mut library, &setup);
        // What the original refuses or silently ignores is a refusal with a reason.
        let edit = match output {
            Err(Refusal::Impossible(_)) => Edit::default(),
            output => output.unwrap().edit,
        };
        let ours = document.apply(&edit).unwrap().document.text();
        let result = job.result();
        let count = document.text().trim_end().lines().count();
        let theirs = Stack::read(result.lines().skip(count).filter(|line| !line.is_empty()));
        let Some(theirs) = theirs else {
            let differences = job.differences(&ours, 0.0);
            if !differences.is_empty() {
                failed.push(format!("{}: {}\n  {}", job.name, differences.len(), differences.join("\n  ")));
            }
            continue;
        };
        let ours = Stack::read(ours.lines().skip(count).filter(|line| !line.is_empty())).unwrap();
        let radius = |name: &str| setup[name].parse::<f64>().unwrap();
        let (from, to) = (radius("radius1").min(radius("radius2")), radius("radius1").max(radius("radius2")));
        let (is_cone, height) = (setup["slope"] == "cone", radius("height"));
        if is_cone {
            ours.check(&job.name, from, to, height);
        } else {
            // Rings are flat, which the original writes as a height of 1 downwards.
            assert!(ours.pieces.iter().chain(&theirs.pieces).all(|(_, _, heights)| *heights == [0.0, -1.0]));
            let flat = ours.pieces.iter().map(|(size, scale, _)| (*size, *scale, [0.0; 2])).collect();
            Stack { pieces: flat, prefix: String::new() }.check(&job.name, from, to, 0.0);
        }
        assert_eq!(ours.prefix, theirs.prefix, "{}", job.name);
        // The original counts radii in steps of a hundred millionth.
        let rank = |stack: &Stack| (stack.pieces.len(), ((stack.end(from) - to) / 1e-8).round() as i64);
        println!("{}: ours {:?}, original {:?}", job.name, rank(&ours), rank(&theirs));
        if rank(&ours) > rank(&theirs) {
            failed.push(format!("{}: {:?} {:?}", job.name, rank(&ours), rank(&theirs)));
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// What a tool adds to an empty part. The library has the primitives with these names.
fn added(tool: &str, setup: &[(&str, &str)], names: &[&str]) -> Result<(Document, Library), Refusal> {
    let mut library = Library::default();
    names.iter().for_each(|name| library.list(FileKey::new(Layer::Official, &format!("p/{name}"))));
    let input = Input {
        document: &Document::parse(""),
        file: None,
        library: &library,
        palette: &Palette::default(),
        selection: &Selection::default(),
        hidden: &Selection::default(),
        place: Place::End,
        fonts: &Fonts::default(),
        progress: &|_| {},
    };
    let setup = setup.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
    let output = Tool::named(tool).unwrap().run(&input, &setup)?;
    Ok((input.document.apply(&output.edit).unwrap().document, library))
}

/// The surfaces that are made when there is no primitive are exactly what the primitive would show.
#[test]
fn surfaces_instead_of_primitives_are_the_same() {
    let cases = [
        ("ring", "3", "4", "4-4ring3.dat", Form::Ring(band("3", "1"))),
        ("ring", "0", "4", "4-4disc.dat", Form::Disc),
        ("cone", "3", "4", "4-4con3.dat", Form::Cone(band("3", "1"))),
        ("cone", "4", "0", "4-4con0.dat", Form::Cone(band("0", "1"))),
    ];
    for (slope, radius1, radius2, name, form) in cases {
        let setup = [("slope", slope), ("radius1", radius1), ("radius2", radius2), ("height", "5")];
        let (surfaces, _) = added("rings-and-cones", &setup, &[]).unwrap();
        let (reference, mut library) = added("rings-and-cones", &setup, &[name]).unwrap();
        assert!(reference.text().contains(name), "{}", reference.text());
        let primitive = Primitive::new(form, 16, 16, false).unwrap();
        library.insert(FileKey::new(Layer::Official, &format!("p/{name}")), Document::parse(&primitive.file(None)));
        let shapes = |document: &Document| {
            let certified = Document::parse(&format!("0 BFC CERTIFY CCW\n{}", document.text()));
            let shapes = flatten(&certified, None, &library).shapes.into_iter().map(|placed| {
                let shape = if placed.clockwise == Some(true) { placed.shape.flipped() } else { placed.shape };
                canonical(&shape.to_string()).unwrap()
            });
            shapes.collect::<BTreeSet<_>>()
        };
        assert_eq!(shapes(&surfaces), shapes(&reference), "{name}");
    }
}

/// Lines have no room for the height of a cone that is much thinner than the others, or for a tiny scale.
#[test]
fn references_that_would_be_flat_are_not_made() {
    let names: Vec<String> = (0..=99).map(|size| format!("4-4con{size}.dat")).collect();
    let mut names: Vec<&str> = names.iter().map(String::as_str).collect();
    names.push("4-4disc.dat");
    let cases = [("cone", "0.1", "9990", "7.7"), ("cone", "0", "5", "0.0001"), ("ring", "0", "0.0001", "1")];
    for (slope, radius1, radius2, height) in cases {
        let setup = [("slope", slope), ("radius1", radius1), ("radius2", radius2), ("height", height)];
        let (part, _) = added("rings-and-cones", &setup, &names).unwrap();
        assert!(!part.lines().any(|line| matches!(line.meaning(), Meaning::Faulty(_))), "{}", part.text());
    }
}

/// proves: GEA-150 GEA-156
#[test]
fn rings_that_do_not_fit_are_refused() {
    let refused = |setup: &[(&str, &str)], names: &[&str]| {
        matches!(added("rings-and-cones", setup, names), Err(Refusal::Impossible(_)))
    };
    for radius2 in ["5", "5.000000001"] {
        assert!(refused(&[("radius1", "5"), ("radius2", radius2)], &["4-4ring1.dat"]), "{radius2}");
    }
    let nothing = [("radius1", "0"), ("radius2", "5"), ("allowed", "any"), ("otherwise", "nothing")];
    assert!(refused(&nothing, &[]) && !refused(&nothing, &["4-4disc.dat"]));
    let part = [("part", "own"), ("segments", "17")];
    let why = added("rings-and-cones", &part, &[]).unwrap_err().to_string();
    assert_eq!(why, "The whole circle has only 16 edges");
}

/// Goes through all stacks in any order with so many more pieces, and tells the smallest deviation.
fn smallest_deviation(sizes: &[u32], radius: f64, to: f64, more: usize) -> Option<f64> {
    if more == 0 {
        return Some(radius - to).filter(|deviation| (-1e-9..=0.001).contains(deviation));
    }
    let scales = sizes.iter().map(|size| radius / f64::from(*size)).filter(|scale| *scale >= 0.1 - 1e-9);
    scales.filter_map(|scale| smallest_deviation(sizes, radius + scale, to, more - 1)).min_by(f64::total_cmp)
}

#[test]
fn no_other_stack_is_better() {
    let sizes = [1, 2, 3, 5, 6, 8, 12, 14, 17, 23, 31];
    let names = sizes.map(|size| format!("4-4ring{size}.dat"));
    let names = names.each_ref().map(String::as_str);
    let mut found = 0;
    for (from, to) in [(0.4, 1.7), (1.0, 5.1), (2.0, 3.9), (3.0, 7.0), (4.25, 9.6), (6.0, 14.5), (7.7, 9.1), (0.2, 0.9)]
    {
        let best = (1..=5).find_map(|count| Some((count, smallest_deviation(&sizes, from, to, count)?)));
        let radii = [from, to].map(|radius| radius.to_string());
        let setup = [("radius1", &*radii[0]), ("radius2", &*radii[1]), ("otherwise", "nothing")];
        let ours = added("rings-and-cones", &setup, &names).ok();
        let ours = ours.and_then(|(document, _)| Stack::read(document.text().lines()));
        let ours = ours.map(|stack| (stack.pieces.len(), stack.end(from) - to)).filter(|(count, _)| *count <= 5);
        assert_eq!(ours.map(|(count, _)| count), best.map(|(count, _)| count), "{from} {to}");
        if let (Some((_, ours)), Some((_, best))) = (ours, best) {
            assert!(ours < best + 1.1e-8, "{from} {to}: {ours} {best}");
            found += 1;
        }
    }
    assert!(found > 4, "{found}");
}

/// With few sizes and radii far apart, stacks need many pieces and hardly any of them fits.
#[test]
#[ignore = "needs a release build"]
fn stacks_of_few_sizes_are_found() {
    let names = [2, 3, 4, 5, 9, 10, 11, 19, 29, 32, 39, 79].map(|size| format!("4-4ring{size}.dat"));
    let names = names.each_ref().map(String::as_str);
    for (radius1, radius2) in [("100", "4321.5"), ("9.87654321", "4321.5"), ("4321.5", "10000")] {
        let setup = [("radius1", radius1), ("radius2", radius2), ("otherwise", "nothing")];
        let (part, _) = added("rings-and-cones", &setup, &names).unwrap();
        let end = Stack::read(part.text().lines()).unwrap().end(number(radius1).to_f64());
        assert!((-1e-7..=0.001).contains(&(end - number(radius2).to_f64())), "{radius1} {radius2}: {end}");
    }
}

/// Every pair of radii gets its answer quickly, also where all numbers of primitives have to be ruled out.
#[test]
#[ignore = "needs a release build"]
fn rings_are_found_quickly() {
    let sizes = |names: &[u32]| names.iter().map(|size| format!("4-4ring{size}.dat")).collect::<Vec<_>>();
    let libraries = [
        (1..=99).collect::<Vec<u32>>(),
        vec![2, 3, 4, 5, 9, 10, 11, 19, 29, 32, 39, 79],
        vec![8, 9, 17, 19, 20, 21, 22, 28, 29, 34, 40, 90],
        vec![3, 6, 7, 8, 11, 12, 15, 25, 29, 39, 50],
        vec![2, 3, 4, 5, 6, 7, 8, 9, 10, 13, 15, 17, 18, 20, 24, 28, 29, 33, 34, 35, 69],
        vec![8, 13, 52],
        (10..=99).collect(),
        (30..=99).collect(),
        vec![1, 2, 3, 4, 6, 8, 9, 11, 18, 19],
        vec![1, 2, 3, 4, 5, 6, 9, 12, 14, 15, 19, 25, 39],
    ];
    let radii =
        ["0.1", "0.35", "1", "3.3", "9.87654321", "10", "57.3", "100", "333.333", "1000", "1094", "4321.5", "9990"];
    let mut slowest = (std::time::Duration::ZERO, String::new());
    for library in &libraries {
        let names = sizes(library);
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        for (at, radius1) in radii.iter().enumerate() {
            for radius2 in radii[at + 1..].iter().chain(&["10000", "7777.7777"]) {
                let start = std::time::Instant::now();
                let setup = [("radius1", *radius1), ("radius2", *radius2), ("otherwise", "nothing")];
                let count = added("rings-and-cones", &setup, &names).map_or(0, |(document, _)| document.len());
                slowest = slowest.max((start.elapsed(), format!("{radius1} {radius2} {library:?}: {count}")));
                println!("{:?} {radius1} {radius2} {} {count}", start.elapsed(), library.len());
            }
        }
    }
    println!("slowest: {slowest:?}");
    assert!(slowest.0 < std::time::Duration::from_millis(500), "{slowest:?}");
}

/// The settings of the dialog of the original in our words.
fn text_settings(given: &Given) -> Setup {
    let text = |name: &str, usual: &str| given.get(name).cloned().unwrap_or_else(|| usual.to_owned());
    let background = ["each", "none", "one"][text("mode", "2").parse::<usize>().unwrap()];
    let settings = [
        ("text", text("text", "")),
        ("size", text("fontSize", "32")),
        ("height", text("height", "100")),
        ("flatness", text("flatness", ".2")),
        ("margin", text("margin", "1")),
        ("background", background.to_owned()),
    ];
    settings.into_iter().map(|(name, value)| (name.to_owned(), value)).collect()
}

/// What triangles in a plane show, however they divide it.
struct Picture {
    /// The sides where a colour ends, with the colour.
    borders: Vec<(String, [[f64; 2]; 2])>,
    /// How near points have to be to be the same. All are rounded to three places, by the original with 32-bit floats.
    near: f64,
}

impl Picture {
    fn read(text: &str) -> Self {
        let mut sides: BTreeMap<(String, [String; 2]), i32> = BTreeMap::new();
        for line in text.lines().filter(|line| line.starts_with('3')) {
            let words: Vec<&str> = line.split_whitespace().collect();
            let corners = [2, 5, 8].map(|at| Vector([words[at], words[at + 1], "0"].map(|word| number(word).to_f64())));
            assert!(mesh::plane::area(&corners) <= 0.0, "a triangle turns its back: {line}");
            for at in 0..3 {
                let [from, to] =
                    [corners[at], corners[(at + 1) % 3]].map(|corner| format!("{} {}", corner[0], corner[1]));
                // Two triangles with the same colour go along their common side in opposite directions.
                let (side, turn) = if from < to { ([from, to], 1) } else { ([to, from], -1) };
                *sides.entry((words[1].to_owned(), side)).or_insert(0) += turn;
            }
        }
        let borders = sides.into_iter().filter(|(_, turns)| *turns != 0).map(|((colour, side), _)| {
            let corner = |text: &String| {
                let mut numbers = text.split(' ').map(|word| word.parse().unwrap());
                [numbers.next().unwrap(), numbers.next().unwrap()]
            };
            (colour, side.each_ref().map(corner))
        });
        Self { borders: borders.collect(), near: 0.0015 }
    }

    /// The borders that the other one doesn't have. It can have them in pieces, or longer.
    fn others(&self, other: &Self, near: f64) -> Vec<String> {
        let point = |[x, y]: [f64; 2]| Vector([x, y, 0.0]);
        let is_on = |[a, b]: [[f64; 2]; 2], [from, to]: [[f64; 2]; 2]| {
            let (from, along) = (point(from), point(to) - point(from));
            [a, b].iter().all(|end| {
                let way = point(*end) - from;
                (way - along * (way.dot(along) / along.dot(along)).clamp(0.0, 1.0)).length() < near
            })
        };
        let length = |[a, b]: [[f64; 2]; 2]| (point(b) - point(a)).length();
        let has = |(colour, side): &&(String, [[f64; 2]; 2])| {
            let same = || other.borders.iter().filter(|(other, _)| other == colour).map(|(_, side)| *side);
            let pieces = || same().filter(|piece| is_on(*piece, *side));
            same().any(|whole| is_on(*side, whole)) || pieces().map(length).sum::<f64>() > length(*side) - 2.0 * near
        };
        let name = |(colour, [a, b]): &(String, [[f64; 2]; 2])| format!("{colour} {} {} {} {}", a[0], a[1], b[0], b[1]);
        self.borders.iter().filter(|border| !has(border)).map(name).collect()
    }
}

/// The outlines, the colours and the comments are compared. How a surface is divided into triangles is an arbitrary choice
/// of the original, which also puts points in the middle of long sides.
///
/// proves: GEB-135 GEB-136 GEB-137 GEB-138 DLG-136 DLG-138 DLG-139 DLG-140
#[test]
#[ignore = "needs oracle/setup"]
fn texts() {
    let mut library = Library::default();
    let mut failed = Vec::new();
    let fixes: BTreeSet<[&str; 2]> = include_str!("../../../oracle/fixes.tsv")
        .lines()
        .filter_map(|line| line.splitn(3, '\t').collect::<Vec<_>>().first_chunk().copied())
        .collect();
    for job in oracle::jobs("txt2dat") {
        let (_, output) = run("text", &job, &mut library, &text_settings(&job.settings));
        if fixes.contains(&[job.name.as_str(), "refused"]) {
            assert!(matches!(output, Err(Refusal::Impossible(_))), "{}", job.name);
            continue;
        }
        let output = output.unwrap();
        let [Change::Insert(_, lines)] = &output.edit.changes[..] else { panic!("{:?}", output.edit) };
        let (ours, theirs) = (lines.join("\n"), job.result());
        let comments =
            |text: &str| text.lines().filter(|line| line.starts_with('0')).map(str::to_owned).collect::<Vec<_>>();
        assert_eq!(comments(&ours), comments(&theirs), "{}", job.name);
        let mut ours = Picture::read(&ours);
        let theirs = Picture::read(&theirs);
        if fixes.contains(&[job.name.as_str(), "stops early"]) {
            assert!(theirs.borders.len() < ours.borders.len(), "{}", job.name);
            continue;
        }
        if fixes.contains(&[job.name.as_str(), "height"]) {
            // Everything is so many times larger, which is all that is different.
            let highest =
                |picture: &Picture| picture.borders.iter().map(|(_, [a, b])| a[1].min(b[1])).fold(0.0, f64::min);
            let ratio = highest(&theirs) / highest(&ours);
            assert!(ratio > 1.0, "{}", job.name);
            ours.borders.iter_mut().flat_map(|(_, side)| side).flatten().for_each(|value| *value *= ratio);
            ours.near *= ratio;
        }
        let only = |whose: &str, borders: Vec<String>| -> Vec<String> {
            borders.into_iter().map(|border| format!("only {whose}: border {border}")).collect()
        };
        let mut differences = only("ours", ours.others(&theirs, ours.near));
        differences.extend(only("theirs", theirs.others(&ours, ours.near)));
        differences.retain(|difference| !fixes.contains(&[job.name.as_str(), difference]));
        failed.extend(differences.into_iter().map(|difference| format!("{}\t{difference}", job.name)));
    }
    assert!(failed.is_empty(), "\n{}\n", failed.join("\n"));
}

/// proves: DLG-135 DLG-135a DLG-136
#[test]
fn a_text_needs_letters_and_a_font_that_is_there() {
    let built_in = "0 !LPE Font         : JetBrains Mono Regular";
    assert!(added("text", &[("text", " A ")], &[]).unwrap().0.text().contains(built_in));
    for nothing in [[("text", " "), ("height", "100")], [("text", "A"), ("height", "0.0001")]] {
        assert!(matches!(added("text", &nothing, &[]), Err(Refusal::Impossible(_))), "{nothing:?}");
    }
    let why = |setup: &[(&str, &str)]| added("text", setup, &[]).unwrap_err().to_string();
    assert_eq!(why(&[("text", "A"), ("font", "Nobody has this")]), "The font Nobody has this isn't there");
    assert_eq!(why(&[("text", &"A".repeat(1001))]), "The text can't have more than 1000 characters");
}

/// What a font lacks was a box, which nobody wants on a part.
#[test]
fn characters_without_a_sign_are_named() {
    let refusal = added("text", &[("text", "A中 🧱中")], &[]).unwrap_err();
    assert_eq!(refusal, Refusal::Impossible("The font doesn't have 中 🧱".into()));
}

/// Two accents cross each other, and the corners where they do are rounded.
#[test]
fn triangles_of_crossing_outlines_have_an_area() {
    let accents = ["\u{300}", "\u{301}", "\u{302}", "\u{303}", "\u{308}", "\u{327}", "\u{328}"];
    let pairs = accents.iter().flat_map(|first| accents.iter().map(move |second| format!("{first}{second}")));
    for text in pairs.flat_map(|accents| ["A", "O", "Q"].map(|letter| format!("{letter}{accents}"))) {
        for height in ["1", "2", "10", "50"] {
            let (part, _) = added("text", &[("text", &text), ("height", height)], &[]).unwrap();
            for line in part.lines() {
                let Meaning::Shape(shape) = line.meaning() else { continue };
                let [a, b, c] = [0, 1, 2].map(|at| shape.points()[at]);
                assert!((b - a).cross(c - a)[2].is_negative(), "{text:?} {height}: {}", line.text());
            }
        }
    }
}

/// The time to write a text grows with its corners, not with their square. The finest curves of a long text would be tens
/// of millions of corners. Nobody waits for them to be refused.
#[test]
#[ignore = "needs a release build"]
fn fine_texts_are_written_or_refused_quickly() {
    let within = |milliseconds, text: &str, size| {
        let start = std::time::Instant::now();
        let answer = added("text", &[("text", text), ("size", size), ("flatness", "0")], &[]);
        assert!(start.elapsed() < std::time::Duration::from_millis(milliseconds), "{text:.5}: {:?}", start.elapsed());
        answer
    };
    assert!(within(5000, "@@@@@", "32").is_ok());
    assert!(matches!(within(500, &"abcdefg@&%".repeat(100), "1000"), Err(Refusal::Impossible(_))));
}

/// proves: DLG-135
#[test]
fn fonts_are_added_by_name() {
    let file = include_bytes!("../fonts/JetBrainsMono-Regular.ttf");
    let mut fonts = Fonts::default();
    assert_eq!(fonts.names().collect::<Vec<_>>(), [Fonts::BUILT_IN]);
    fonts.add("My font", &file[..]).unwrap();
    fonts.add("A font", &file[..]).unwrap();
    assert_eq!(fonts.add("Broken", &file[..100]), Err(Unreadable));
    // Without its table of outlines a font has at most pictures.
    let mut pictures = file.to_vec();
    let table = pictures.windows(4).position(|name| name == b"glyf").unwrap();
    pictures[table..table + 4].copy_from_slice(b"none");
    assert_eq!(fonts.add("Pictures", pictures), Err(Unreadable));
    assert_eq!(fonts.names().collect::<Vec<_>>(), ["A font", Fonts::BUILT_IN, "My font"]);
    let input = Input {
        document: &Document::parse(""),
        file: None,
        library: &Library::default(),
        palette: &Palette::default(),
        selection: &Selection::default(),
        hidden: &Selection::default(),
        place: Place::End,
        fonts: &fonts,
        progress: &|_| {},
    };
    let mut setup = Tool::named("text").unwrap().usual_setup();
    setup.extend([("text".to_owned(), "A".to_owned()), ("font".to_owned(), "My font".to_owned())]);
    let output = Tool::named("text").unwrap().run(&input, &setup).unwrap();
    assert!(format!("{:?}", output.edit).contains("0 !LPE Font         : My font"));
}

#[test]
#[ignore = "needs a release build"]
fn long_texts_are_written_quickly() {
    let start = std::time::Instant::now();
    let (text, _) = added("text", &[("text", &"abcdefg@&%".repeat(20))], &[]).unwrap();
    println!("{} lines in {:?}", text.len(), start.elapsed());
    assert!(start.elapsed() < std::time::Duration::from_millis(500), "{:?}", start.elapsed());
}

/// A setting that depends on one that doesn't count doesn't count either.
#[test]
fn only_settings_that_count_are_shown() {
    let tool = Tool::named("primitive").unwrap();
    let shown = |look: &str| {
        let mut setup = tool.usual_setup();
        let words = [("look", look), ("part", "own"), ("mixed", "true")];
        setup.extend(words.map(|(name, value)| (name.to_owned(), value.to_owned())));
        let counts = tool.fields.iter().filter(|field| field.counts(tool.fields, &setup));
        counts.map(|field| field.id).collect::<Vec<_>>()
    };
    assert_eq!(shown("sphere"), ["look", "detail", "clockwise"]);
    assert_eq!(shown("circle"), ["look", "detail", "part", "segments", "clockwise"]);
    assert!(shown("torus").contains(&"across"));
}
