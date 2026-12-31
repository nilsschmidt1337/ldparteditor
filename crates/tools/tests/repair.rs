//! Tools that improve what is there, against the original program.
#![allow(clippy::unwrap_used, clippy::panic, reason = "a test may stop")]

mod common;

use std::collections::BTreeMap;

use common::{Given, change, compare, compare_some, run};
use decimal::Decimal;
use ldraw::{Document, FileKey, Layer, Library, Meaning, Palette, Place, Placed, flatten};
use mesh::{Vector, VertexKey};
use tools::{Fonts, Input, Output, Refusal, Select, Selection, SettingValue, Setup, Tool, keyed};

/// A choice that the original knows as a number.
fn choice(of: &[&str], value: &str) -> String {
    of[value.parse::<usize>().unwrap()].to_owned()
}

/// The opposite of a switch.
fn not(value: &str) -> String {
    (value == "false").to_string()
}

fn rectangles(given: &Given) -> Vec<(&'static str, String)> {
    let translate = |(name, value): (&String, &String)| match name.as_str() {
        "maximumAngle" => ("angle", value.clone()),
        "colourise" => ("coloured", value.clone()),
        "noQuadConversation" => ("triangles", not(value)),
        "noBorderedQuadToRectConversation" => ("rectangles", not(value)),
        "noRectConversationOnAdjacentCondlines" => ("beside_conditional", not(value)),
        "noDecimalsInRectPrims" => ("any_matrix", not(value)),
        "scope" => ("scope", choice(&["part", "selection"], value)),
        _ => unreachable!("{name}"),
    };
    given.iter().map(translate).collect()
}

/// proves: GEA-110 GEA-111 GEA-112 GEA-113 GEA-114 GEA-115 GEA-116 GEA-117 GEA-118 GEA-118a GEA-119
#[test]
#[ignore = "needs oracle/setup"]
fn joins_into_rectangles() {
    compare("join-rectangles", "rectifier", 1e-9, rectangles);
}

/// proves: GEB-004 GEA-120
#[test]
#[ignore = "needs oracle/setup"]
fn splits_quads() {
    compare("split-triangles", "splitquads", 1e-9, |_| vec![]);
}

/// proves: GEA-120 GEA-121
#[test]
#[ignore = "needs oracle/setup"]
fn takes_rectangles_apart() {
    compare("split-triangles", "unrectifier", 1e-9, |given| {
        let quads = given.get("split").cloned().unwrap_or_else(|| "true".into());
        vec![("scope", "part".into()), ("primitives", "true".into()), ("quads", quads)]
    });
}

/// proves: GEB-001 GEB-002
#[test]
#[ignore = "needs oracle/setup"]
fn splits_lines() {
    compare("split-lines", "splitlines", 1e-9, |given| {
        given.get("parts").map(|n| ("parts", n.clone())).into_iter().collect()
    });
}

/// Whole samples in which a coloured triangle has several neighbours of its colour are left out: there the original
/// turns one triangle twice, so that surfaces lie over each other. The jobs named `pairs` use parts of them.
///
/// proves: GEB-005
#[test]
#[ignore = "needs oracle/setup"]
fn turns_diagonals() {
    compare("turn-diagonal", "flip", 1e-9, |_| vec![]);
}

/// proves: GEB-018 DLG-143 DLG-144 DLG-145 DLG-146
#[test]
#[ignore = "needs oracle/setup"]
fn joins_close_points() {
    compare("unify", "unificator", 1e-9, |given| {
        let translate = |(name, value): (&String, &String)| match name.as_str() {
            "vertexThreshold" => ("distance", value.clone()),
            "subvertexThreshold" => ("file_distance", value.clone()),
            "snapOn" => ("onto", choice(&["own", "files", "both"], value)),
            "scope" => ("scope", choice(&["part", "selection"], value)),
            _ => unreachable!("{name}"),
        };
        given.iter().map(translate).collect()
    });
}

/// Whether every edge of surfaces that goes from a point belongs to two of them.
fn is_closed(shapes: &[Placed], at: VertexKey) -> bool {
    let mut edges = BTreeMap::new();
    for placed in shapes.iter().filter(|placed| placed.shape.kind().is_face()) {
        let corners: Vec<_> = placed.shape.points().iter().map(|point| VertexKey::new(*point)).collect();
        for (place, _) in corners.iter().enumerate().filter(|(_, key)| **key == at) {
            for step in [1, corners.len() - 1] {
                *edges.entry(corners[(place + step) % corners.len()]).or_insert(0) += 1;
            }
        }
    }
    edges.values().all(|count| *count == 2)
}

/// The original looks at surfaces of used files as if they weren't moved to their place, so it can't tell whether they
/// close around a point. Only at such points another answer is right.
///
/// proves: GEB-019
#[test]
#[ignore = "needs oracle/setup"]
fn finds_t_junctions() {
    let mut library = oracle::library();
    let mut failed = Vec::new();
    for job in oracle::jobs("tjunction").into_iter().filter(|job| job.settings["mode"] == "0") {
        // In 32-bit floats, points a little farther away than the limit of .001 can be nearer than it.
        let setup = [("only_find", "true"), ("distance", ".001001")];
        let setup = setup.map(|(name, value)| (name.to_owned(), value.to_owned())).into();
        let (document, output) = run("close-t-junctions", &job, &mut library, &setup);
        let output = output.unwrap();
        let Select::These(ours) = output.select else { panic!("{}: nothing is selected", job.name) };
        assert!(output.edit.is_empty(), "{}", job.name);
        let point = |line: &str| {
            let numbers = line.strip_prefix("point ")?.split(' ').map(|number| number.parse().unwrap());
            Some(Vector(numbers.collect::<Vec<_>>().try_into().unwrap()))
        };
        let theirs = keyed(job.result().lines().filter_map(point));
        let shapes = flatten(&document, None, &library).shapes;
        let is_explained = |key: &VertexKey, by_us: bool| {
            let is_there = |placed: &Placed| placed.shape.points().iter().any(|other| VertexKey::new(*other) == *key);
            let mut inside = shapes.iter().filter(|placed| placed.shape.kind().is_face() && placed.inside.is_some());
            inside.any(is_there) && is_closed(&shapes, *key) != by_us
        };
        let points = ours.points.iter().map(|(key, point)| (key, point, true));
        let points = points.chain(theirs.iter().map(|(key, point)| (key, point, false)));
        let single = points.filter(|(key, ..)| !(ours.points.contains_key(key) && theirs.contains_key(key)));
        let wrong = single.filter(|(key, _, by_us)| !is_explained(key, *by_us));
        let wrong =
            wrong.map(|(_, point, by_us)| format!("only {}: {}", if by_us { "ours" } else { "theirs" }, point.write()));
        failed.extend(job.unexpected(wrong.collect()).iter().map(|wrong| format!("{}: {wrong}", job.name)));
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// The original calculates the new places in 32-bit floats. When one move follows from another one this grows, so
/// there are jobs with single points for moves over any distance.
///
/// proves: GEB-020 GEB-021
#[test]
#[ignore = "needs oracle/setup"]
fn closes_t_junctions() {
    let translate = |given: &Given| {
        let reach = if given["mode"] == "1" { ".001" } else { "1000000" };
        vec![("distance", reach.into()), ("scope", "selection".into())]
    };
    compare_some("close-t-junctions", "tjunction", 1e-4, |given| given["mode"] != "0", translate);
}

/// Where no point can be left out, the original only divides all quads.
///
/// proves: GEB-022 DLG-045
#[test]
#[ignore = "needs oracle/setup"]
fn uses_fewer_triangles() {
    let mut library = oracle::library();
    let mut failed = Vec::new();
    for job in oracle::jobs("meshreduce") {
        let setup = [("keep_colours".to_owned(), job.settings.contains_key("mode").to_string())].into();
        let (before, output) = match run("reduce", &job, &mut library, &setup) {
            (_, Err(Refusal::Impossible(_))) => run("split-triangles", &job, &mut library, &Setup::new()),
            reduced => reduced,
        };
        let text = before.apply(&output.unwrap_or_default().edit).unwrap().document.text();
        failed.extend(job.differences(&text, 1e-9).iter().map(|difference| format!("{}: {difference}", job.name)));
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// proves: GEB-006
#[test]
#[ignore = "needs oracle/setup"]
fn divides_into_quads() {
    compare("subdivide", "catmull", 1e-9, |_| vec![("into", "quads".into())]);
}

/// proves: GEB-007
#[test]
#[ignore = "needs oracle/setup"]
fn divides_into_triangles() {
    compare("subdivide", "loop", 1e-9, |_| vec![("into", "triangles".into())]);
}

/// proves: GEB-008 DLG-122 DLG-123 DLG-124
#[test]
#[ignore = "needs oracle/setup"]
fn smooths() {
    compare("smooth", "smooth", 1e-9, |given| {
        let names = ["axes", "factor", "times"];
        names.into_iter().filter_map(|name| Some((name, given.get(name)?.clone()))).collect()
    });
}

/// proves: GEB-026 GEB-027
#[test]
#[ignore = "needs oracle/setup"]
fn converts_lines() {
    compare("convert-lines", "linetocondline", 0.0, |_| vec![("to", "conditional".into())]);
    compare("convert-lines", "condlinetoline", 0.0, |_| vec![("to", "plain".into())]);
}

/// The settings of a job that moves points to `target`, if it is one.
fn joining(given: &Given) -> Vec<(&'static str, String)> {
    let to = match given["to"].as_str() {
        "AVERAGE" => "middle",
        "LAST_SELECTED" => "place",
        "NEAREST_VERTEX" => "point",
        "NEAREST_EDGE" | "NEAREST_EDGE_SPLIT" => "edge",
        _ if given.contains_key("direction") => "ahead",
        _ => "face",
    };
    let points = ["direction", "place"].into_iter().filter_map(|name| Some((name, given.get(name)?.clone())));
    let split = given["to"].ends_with("SPLIT").to_string();
    [("to", to.to_owned()), ("split", split)].into_iter().chain(points).collect()
}

/// proves: GEB-011 GEB-012 GEB-013 GEB-017
#[test]
#[ignore = "needs oracle/setup"]
fn joins_points() {
    let is_exact = |given: &Given| given["to"] != "NEAREST_FACE" && !given["to"].contains("EDGE");
    compare_some("join-points", "merge", 1e-9, |given| is_exact(given) || given.contains_key("direction"), joining);
}

/// The original calculates these places in 32-bit floats.
///
/// proves: GEB-014 GEB-015 GEB-016
#[test]
#[ignore = "needs oracle/setup"]
fn moves_points_to_edges_and_surfaces() {
    let is_near = |given: &Given| given["to"].contains("EDGE") || given["to"] == "NEAREST_FACE";
    compare_some("join-points", "merge", 1e-4, |given| is_near(given) && !given.contains_key("direction"), joining);
}

/// What a tool makes of a part with these points selected, or else with everything. The files are ones that it uses.
fn repaired(
    tool: &str,
    part: &str,
    points: &[&str],
    files: &[(&str, &str)],
    setup: &[(&str, &str)],
) -> (Vec<String>, Output) {
    let document = Document::read(part.as_bytes());
    let mut library = Library::default();
    for (name, text) in files {
        library.insert(FileKey::new(Layer::Official, name), Document::read(text.as_bytes()));
    }
    let lines = document.lines().map(|line| line.id()).filter(|_| points.is_empty()).collect();
    let point = |text: &&str| {
        Vector(text.split(' ').map(|number| number.parse().unwrap()).collect::<Vec<_>>().try_into().unwrap())
    };
    let input = Input {
        document: &document,
        file: None,
        library: &library,
        palette: &Palette::default(),
        selection: &Selection { lines, points: keyed(points.iter().map(point)), ..Selection::default() },
        place: Place::End,
        hidden: &Selection::default(),
        fonts: &Fonts::default(),
        progress: &|_| {},
    };
    let setup = setup.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
    let output = Tool::named(tool).unwrap().run(&input, &setup).unwrap_or_default();
    let text = document.apply(&output.edit).unwrap().document.text();
    (text.lines().map(str::to_owned).collect(), output)
}

/// Only the first of several points comes nearer than all before it, but each goes to its own nearest point.
///
/// proves: GEB-013
#[test]
fn every_point_goes_to_its_own_nearest_one() {
    let part = "2 24 0 0 0 10 0 0\n2 24 0 5 0 10 7 0";
    let (lines, _) = repaired("join-points", part, &["0 0 0", "10 0 0"], &[], &[("to", "point")]);
    assert_eq!(lines, ["2 24 0 5 0 10 7 0"; 2]);
}

/// The edge that the first point cuts gets new ones beside it, but the second point goes where it would go alone.
///
/// proves: GEB-015
#[test]
fn every_point_goes_to_the_edge_that_was_there() {
    let part = "3 16 0 0 0 10 0 0 5 0 10\n3 16 5 0 1 20 0 1 20 0 3\n3 16 5 0 -1 20 0 -1 20 0 -3";
    let setup = [("to", "edge"), ("split", "true")];
    let (lines, _) = repaired("join-points", part, &["5 0 1", "5 0 -1"], &[], &setup);
    assert!(lines.contains(&"3 16 5 0 0 20 0 1 20 0 3".to_owned()), "{lines:?}");
    assert!(lines.contains(&"3 16 5 0 0 20 0 -1 20 0 -3".to_owned()), "{lines:?}");
}

const RECT1: (&str, &str) = ("p/rect1.dat", "0 BFC CERTIFY CCW\n2 24 1 0 -1 1 0 1\n4 16 -1 0 1 -1 0 -1 1 0 -1 1 0 1");

/// Where the front of the only surface is, by the longest coordinate of its normal.
fn front(part: &str) -> Decimal {
    let mut library = Library::default();
    library.insert(FileKey::new(Layer::Official, RECT1.0), Document::read(RECT1.1.as_bytes()));
    let shapes = flatten(&Document::read(part.as_bytes()), None, &library).shapes;
    let face = shapes.iter().find(|placed| placed.shape.kind().is_face()).unwrap();
    let normal = Vector::normal(face.shape.points()[..3].try_into().unwrap());
    if face.clockwise.unwrap() { -normal[1] } else { normal[1] }
}

/// proves: GEA-110
#[test]
fn rect_primitives_keep_the_front() {
    for winding in ["CW", "CCW"] {
        let part = format!("0 BFC CERTIFY {winding}\n4 16 0 0 0 20 0 0 20 0 10 0 0 10\n2 24 0 0 0 20 0 0");
        let (lines, _) = repaired("join-rectangles", &part, &[], &[RECT1], &[("rectangles", "true")]);
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert_eq!(front(&part).is_negative(), front(&lines.join("\n")).is_negative(), "{winding}: {lines:?}");
    }
}

/// No matrix that a file can have puts a primitive exactly there.
///
/// proves: GEA-110
#[test]
fn quads_without_a_matrix_are_no_rect_primitives() {
    let narrow = "4 16 0 0 0 4 0 0 4 0 .00008 0 0 .00008\n2 24 0 0 0 4 0 0";
    let flat = "4 16 0 0 0 4 0 0 6 0 0 2 0 0\n2 24 0 0 0 4 0 0";
    let fine = "4 16 0 0 0 20.0001 0 0 20.0001 0 10 0 0 10\n2 24 0 0 0 20.0001 0 0";
    for part in [narrow, flat, fine] {
        assert_eq!(repaired("join-rectangles", part, &[], &[RECT1], &[("rectangles", "true")]).0.join("\n"), part);
    }
}

/// proves: GEA-110
#[test]
fn triangles_that_count_the_other_way_round_stay() {
    let part = "0 BFC CERTIFY CCW\n3 16 0 0 0 10 0 0 10 0 10\n0 BFC CW\n3 16 0 0 0 0 0 10 10 0 10";
    assert_eq!(repaired("join-rectangles", part, &[], &[], &[]).0.join("\n"), part);
}

/// proves: GEA-121
#[test]
fn what_turned_a_primitive_inside_out_goes_with_it() {
    let part = "0 BFC CERTIFY CCW\n0 BFC INVERTNEXT\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 rect1.dat\n2 24 0 0 0 1 0 0";
    let (lines, _) = repaired("split-triangles", part, &[], &[RECT1], &[("primitives", "true"), ("quads", "false")]);
    assert_eq!(front(part).is_negative(), front(&lines.join("\n")).is_negative());
    assert!(!lines.iter().any(|line| line.contains("INVERTNEXT")), "{lines:?}");
}

/// proves: GEB-005
#[test]
fn measured_angles_stay() {
    let part = "0 !LPE PROTRACTOR 14 0 0 0 10 0 0 0 10 0";
    let part = format!("{part}\n2 24 0 0 0 1 0 0");
    let (lines, _) = repaired("turn-diagonal", &part, &[], &[], &[]);
    assert_eq!(lines, [part.lines().next().unwrap(), "2 24 1 0 0 0 0 0"]);
}

/// The halves of a quad whose sides cross lie on both sides of the edge between them, whichever sides cross.
///
/// proves: GEB-004
#[test]
fn halves_of_crossed_quads_do_not_overlap() {
    for quad in ["4 16 4 18 0 14 15 0 3 15 0 2 8 0", "4 16 4 18 0 2 8 0 3 15 0 14 15 0"] {
        let (halves, _) = repaired("split-triangles", quad, &[], &[], &[]);
        let halves: Vec<_> = halves.iter().map(|line| Document::read(line.as_bytes())).collect();
        let corners = halves.iter().flat_map(|half| half.lines()).map(|line| match line.meaning() {
            Meaning::Shape(shape) => shape.points().to_vec(),
            _ => panic!("no triangle"),
        });
        let corners: Vec<_> = corners.collect();
        let shared: Vec<_> = corners[0].iter().filter(|corner| corners[1].contains(corner)).collect();
        let side = |at: usize| {
            let alone = corners[at].iter().find(|corner| !shared.contains(corner)).unwrap();
            Vector::normal([*shared[0], *shared[1], *alone])[2]
        };
        assert!((side(0) * side(1)).is_negative(), "{quad}: {corners:?}");
    }
}

/// A quad that counts as a line can't become triangles, so it stays as it is and tears no hole.
///
/// proves: GEB-007
#[test]
fn quads_that_can_not_be_split_are_not_subdivided() {
    let part = "4 16 0 0 0 5 0 0 10 0 0 0 0 10\n3 16 0 0 50 10 0 50 0 0 60";
    let (lines, _) = repaired("subdivide", part, &[], &[], &[("into", "triangles")]);
    assert_eq!(lines[0], part.lines().next().unwrap());
    assert_eq!(lines.len(), 5);
}

/// Four triangles around a point.
const ROOF: [&str; 4] = [
    "3 16 0 -5 .00001 10 0 0 0 0 10",
    "3 16 0 -5 .00001 0 0 10 -10 0 0",
    "3 16 0 -5 .00001 -10 0 0 0 0 -10",
    "3 16 0 -5 .00001 0 0 -10 10 0 0",
];

/// proves: GEB-008 DLG-122
#[test]
fn smoothing_changes_only_the_chosen_axes() {
    let (lines, _) = repaired("smooth", &ROOF.join("\n"), &[], &[], &[("axes", "Y")]);
    assert_eq!(lines, ROOF.map(|line| line.replace("-5", "0")));
}

/// proves: GEB-018
#[test]
fn a_point_that_is_joined_twice_counts_once() {
    let part = "1 16 0 0 0 1 0 0 0 1 0 0 0 1 edge.dat\n2 24 10.2 0 0 30 0 0\n2 24 10.6 0 0 30 0 5";
    let setup = [("onto", "both"), ("distance", "1"), ("file_distance", "1")];
    let (lines, output) = repaired("unify", part, &[], &[("parts/edge.dat", "2 24 10 0 0 0 0 0")], &setup);
    assert_eq!(lines[1..], ["2 24 10 0 0 30 0 0", "2 24 10 0 0 30 0 5"]);
    assert_eq!(output.counts[0].number, 2);
    let Select::These(selection) = output.select else { panic!("nothing is selected") };
    assert_eq!(selection.points.len(), 1, "only where a point is");
}

/// proves: GEB-025
#[test]
fn removes_broken_shapes() {
    let whole =
        ["2 24 0 0 0 1 0 0", "3 1 0 0 0 1 0 0 0 1 0", "4 1 0 0 0 1 0 0 1 1 0 0 1 0", "5 24 0 0 0 1 0 0 0 1 0 0 0 1"];
    let broken = [
        "2 24 1 0 0 1 0 0",
        "5 24 1 0 0 1 0 0 0 1 0 0 0 1",
        "3 1 0 0 0 1 0 0 1 0 0",
        "3 1 0 0 0 1 0 0 2 0 0",
        "4 1 0 0 0 1 0 0 1 0 0 0 0 0",
        "4 1 0 0 0 1 0 0 2 0 0 3 0 0",
        "5 24 0 0 0 1 0 0 0 1 0 0 1 0",
    ];
    let part = [&whole[..], &broken, &["4 7 0 0 0 1 0 0 1 0 0 0 1 0"]].concat().join("\n");
    let (text, _) = change("remove-broken", &part, &[]).unwrap();
    assert_eq!(text.lines().collect::<Vec<_>>(), [&whole[..], &["3 7 0 0 0 1 0 0 0 1 0"]].concat());
    assert_eq!(change("remove-broken", &text, &[]).unwrap().0, text);
}

/// The weights of the original pull everything towards the origin.
///
/// proves: GEB-006 GEB-007
#[test]
fn divides_alike_anywhere() {
    let net = |by: i32| {
        let cell = |at: i32| {
            let (x, z) = (by + at % 3 * 4, by + at / 3 * 4);
            format!("4 16 {x} {by} {z} {} {by} {z} {} {by} {} {x} {by} {}\n", x + 4, x + 4, z + 4, z + 4)
        };
        (0..9).map(cell).collect::<String>()
    };
    for into in ["quads", "triangles"] {
        let [here, there] = [0, 100].map(|by| {
            let text = change("subdivide", &net(by), &[("into", into)]).unwrap().0;
            let number = |number: Decimal| ((number.to_f64() - f64::from(by)) * 1e4).round() as i64;
            let document = Document::read(text.as_bytes());
            let shapes = document.lines().filter_map(|line| match line.meaning() {
                Meaning::Shape(shape) => Some(shape.points().to_vec()),
                _ => None,
            });
            shapes.flatten().map(|point| point.0.map(number)).collect::<Vec<_>>()
        });
        assert_eq!(here, there, "{into}");
        assert!(here.iter().all(|[_, y, _]| *y == 0), "{into}: a flat net stays flat");
    }
}

/// Which corner is written first makes no difference.
///
/// proves: GEB-004 GEB-025
#[test]
fn dented_and_crossed_quads_are_surfaces_whichever_corner_is_first() {
    for (corners, area) in
        [(["0 0 0", "3 0 5", "0 0 10", "10 0 5"], 35.0), (["0 0 0", "10 0 0", "0 0 10", "10 0 10"], 100.0)]
    {
        for first in 0..4 {
            let corners = [0, 1, 2, 3].map(|step| corners[(first + step) % 4]).join(" ");
            let quad = format!("4 16 {corners}");
            assert_eq!(change("remove-broken", &quad, &[]).unwrap().0, quad);
            let (halves, _) = repaired("split-triangles", &quad, &[], &[], &[]);
            let area_of = |line: &String| {
                let half = Document::parse(line);
                let Some(Meaning::Shape(shape)) = half.line_at(0).map(|line| line.meaning().clone()) else {
                    return 0.0;
                };
                let &[a, b, c] = shape.points() else { return 0.0 };
                (b - a).cross(c - a).length().to_f64() / 2.0
            };
            let sum = halves.iter().map(area_of).sum::<f64>();
            assert!((sum - area).abs() < 1e-9, "{quad}: {halves:?}");
        }
    }
}

/// proves: GEB-007
#[test]
fn conditional_lines_stay_if_nothing_is_divided() {
    let part = "4 16 0 0 0 5 0 0 10 0 0 0 0 10\n5 24 0 0 0 1 0 0 0 1 0 0 0 1";
    let refusal = change("subdivide", part, &[("into", "triangles")]);
    assert!(matches!(refusal, Err(Refusal::NeedsSelection(_))), "{refusal:?}");
}

/// A line that only says something else keeps what is written before it for it.
///
/// proves: GEB-005 GEB-026
#[test]
fn what_is_for_a_line_stays_when_it_changes() {
    let next = "0 !TEXMAP NEXT PLANAR 0 0 0 10 0 0 0 0 10 a.png";
    let quad = format!("{next}\n4 16 0 0 0 10 0 0 10 10 0 0 10 0");
    let turned = change("turn-diagonal", &quad, &[]).unwrap().0;
    assert_eq!(turned, format!("{next}\n4 16 0 10 0 0 0 0 10 0 0 10 10 0"));
    let pair = format!("{next}\n3 16 0 0 0 10 0 0 10 10 0\n3 16 10 10 0 0 10 0 0 0 0");
    assert!(change("turn-diagonal", &pair, &[]).unwrap().0.starts_with(next));
    let line = format!("{next}\n5 24 0 0 0 1 0 0 0 1 0 0 0 1");
    let (plain, output) = change("convert-lines", &line, &[("to", "plain")]).unwrap();
    assert_eq!(plain, format!("{next}\n2 24 0 0 0 1 0 0"));
    let Select::These(selection) = output.select else { panic!("the changed line isn't selected") };
    assert_eq!(selection.lines.len(), 1);
}

/// proves: GEB-001
#[test]
fn a_part_can_only_be_divided_so_far() {
    let part = "3 16 0 0 0 1 0 0 0 1 0\n".repeat(1000);
    let refusal = change("split-lines", &part, &[("parts", "1000")]);
    assert!(matches!(refusal, Err(Refusal::Impossible(_))));
}

/// What makes corners meet leaves as much surface as there is, and tells what it had to remove.
///
/// proves: GEB-025
#[test]
fn a_quad_that_loses_a_corner_keeps_its_area() {
    let mended = |tool: &str, part: &str, words: &[(&str, &str)]| change(tool, part, words).unwrap().0;
    assert_eq!(mended("remove-broken", "4 16 0 0 0 10 0 0 20 0 0 0 0 10", &[]), "3 16 20 0 0 0 0 10 0 0 0");
    let nearly = "4 16 0 0 0 100 0 0.05 200 0 0 0 0 100";
    assert_eq!(mended("remove-broken", nearly, &[]), "3 16 200 0 0 0 0 100 0 0 0");
    let beside = "3 16 10 0 0 0 0 0 5 0 -5";
    let quad = "4 16 0 0 0 10 0 0 20 0 0 0 0 10";
    let both = mended("remove-broken", &format!("{quad}\n{beside}"), &[]);
    let halves = "3 16 10 0 0 20 0 0 0 0 10\n3 16 0 0 10 0 0 0 10 0 0";
    assert_eq!(both, format!("{halves}\n{beside}"), "another surface needs the corner");
    for whole in ["4 16 0 0 0 10 0 10 10 0 0 0 0 10", "4 16 0 0 0 10 0 0 2 0 2 0 0 10"] {
        assert_eq!(mended("remove-broken", whole, &[]), whole, "crossed or with a dent it has a surface");
    }
    let rounded = "4 16 0 0 0 10 0 0.2 20 0 0 10 0 10\n4 16 0 0 30 10 0 30 10 0 40 0 0 40";
    let whole = "3 16 20 0 0 10 0 10 0 0 0\n4 16 0 0 30 10 0 30 10 0 40 0 0 40";
    assert_eq!(mended("round", rounded, &[("coordinates", "0")]), whole);
    let close = "4 16 0 0 0 10 0 0.004 20 0 0 10 0 10\n3 16 10 0 0 0 0 -10 0 0 -1";
    let joined = mended("unify", close, &[("distance", "0.01"), ("scope", "part")]);
    assert_eq!(joined.matches("3 16").count(), 3, "{joined}");
    let (text, output) = change("round", "3 16 0 0 0 10 0 0 5 0 0.2", &[("coordinates", "0")]).unwrap();
    assert_eq!(text, "");
    let told: Vec<_> = output.counts.iter().map(ToString::to_string).collect();
    assert_eq!(told, ["0 rounded lines", "1 shape without size removed"]);
}

/// Pictures and steps are for the lines behind them.
#[test]
fn what_is_said_about_a_surface_is_said_about_what_replaces_it() {
    let after = |tool: &str, part: &str, words: &[(&str, &str)]| change(tool, part, words).unwrap().0;
    let (next, start) =
        ["NEXT", "START"].map(|word| format!("0 !TEXMAP {word} PLANAR -20 0 -20 20 0 -20 -20 0 20 x.png")).into();
    let quad = "4 16 -20 0 -20 -20 0 20 20 0 20 20 0 -20";
    let halves = "3 16 -20 0 -20 -20 0 20 20 0 20\n3 16 20 0 20 20 0 -20 -20 0 -20";
    let split = |part: &str| after("split-triangles", part, &[("scope", "part")]);
    assert_eq!(split(&format!("{next}\n{quad}\n0 // end")), format!("{start}\n{halves}\n0 !TEXMAP END\n0 // end"));
    let block = |inside: &str| format!("{start}\n{inside}\n0 !TEXMAP END");
    assert_eq!(split(&block(quad)), block(halves));
    let join = |part: &str| after("join-rectangles", part, &[("rectangles", "false")]);
    assert!(join(&block(halves)).contains("\n4 16"));
    let [one, other] = [0, 1].map(|at| halves.lines().nth(at).unwrap());
    for apart in [format!("{}\n{other}", block(one)), format!("{one}\n0 STEP\n{other}"), format!("{next}\n{halves}")] {
        assert_eq!(join(&apart), apart);
    }
    let alike = join(&format!("{next}\n{one}\n{next}\n{other}"));
    assert_eq!((alike.matches("NEXT").count(), alike.matches("4 16").count(), alike.lines().count()), (1, 1, 2));
}
