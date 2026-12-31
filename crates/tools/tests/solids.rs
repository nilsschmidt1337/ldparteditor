//! Solid bodies and sweeping along paths, compared with the original.
#![allow(clippy::unwrap_used, clippy::panic, reason = "a test may stop")]

#[allow(dead_code, reason = "each test uses some of it")]
mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::time::Instant;

use common::Given;
use decimal::Decimal;
use ldraw::{
    Colour, Document, Drawn, Form, Library, Meaning, Place, Solid, SolidDetail, SolidOperation, SolidSetting, compile,
};
use mesh::{Matrix, Placement, Sweep, Vector};
use oracle::Job;
use tools::{Fonts, Input, Refusal, Selection, Setup, Tool};

/// How far a point may be from a plane that it is on.
const CLOSE: f64 = 2e-4;

/// The part of a job of `oracle/java/Solids.java`.
fn part(job: &Job) -> Document {
    match job.settings.get("text") {
        Some(text) => Document::parse(&text.replace('|', "\r\n")),
        None => job.part(),
    }
}

/// What a tool makes of a part when all lines of a kind are selected; the part itself if the tool refuses.
fn made(tool: &str, document: &Document, setup: &Setup, is_selected: impl Fn(&Meaning) -> bool) -> Document {
    let selected = document.lines().filter(|line| is_selected(line.meaning()));
    let selection = Selection::of_lines(selected.map(|line| line.id()));
    let input = Input {
        document,
        file: None,
        library: &Library::default(),
        palette: &oracle::palette(),
        selection: &selection,
        hidden: &Selection::default(),
        place: Place::End,
        fonts: &Fonts::default(),
        progress: &|_| {},
    };
    match Tool::named(tool).unwrap().run(&input, setup) {
        Ok(output) => document.apply(&output.edit).unwrap().document,
        Err(Refusal::Setting(wrong)) => panic!("{wrong}"),
        Err(_) => document.clone(),
    }
}

/// The differences on purpose that `oracle/fixes.tsv` names for a job.
fn fixes(job: &Job) -> Vec<&'static str> {
    let lines = include_str!("../../../oracle/fixes.tsv").lines().map(|line| line.split('\t').collect::<Vec<_>>());
    lines.filter(|words| words[0] == job.name).map(|words| words[1]).collect()
}

/// A flat surface without dents, with the direction of its front.
struct Surface {
    corners: Vec<Vector>,
    normal: Vector,
}

impl Surface {
    fn is_flat_with(&self, other: &Self) -> bool {
        let height = |of: &Self, points: &Self| {
            points.corners.iter().map(|point| of.normal.dot(*point - of.corners[0]).abs()).fold(0.0, f64::max)
        };
        let (large, small) = if self.width() > other.width() { (self, other) } else { (other, self) };
        height(large, small) < CLOSE
    }

    fn longest(&self) -> f64 {
        let count = self.corners.len();
        (0..count).map(|at| (self.corners[at] - self.corners[(at + 1) % count]).length()).fold(0.0, f64::max)
    }

    fn area(&self) -> f64 {
        area(&self.corners).dot(self.normal)
    }

    /// The width of a sliver says how well its direction is known.
    fn width(&self) -> f64 {
        self.area() / self.longest()
    }
}

fn area(corners: &[Vector]) -> Vector {
    let fan = corners.get(1..).unwrap_or_default().windows(2);
    fan.fold(Vector::ZERO, |sum, pair| sum + (pair[0] - corners[0]).cross(pair[1] - corners[0]) * 0.5)
}

/// The area that two surfaces in one plane share.
fn shared(a: &Surface, b: &Surface) -> f64 {
    let mut left = a.corners.clone();
    for at in 0..b.corners.len() {
        let (from, to) = (b.corners[at], b.corners[(at + 1) % b.corners.len()]);
        let inward = b.normal.cross(to - from);
        let height = |point: Vector| inward.dot(point - from);
        let mut next = Vec::new();
        for (at, point) in left.iter().enumerate() {
            let other = left[(at + 1) % left.len()];
            if height(*point) >= 0.0 {
                next.push(*point);
            }
            if height(*point) * height(other) < 0.0 {
                next.push(point.toward(other, height(*point) / (height(*point) - height(other))));
            }
        }
        left = next;
    }
    area(&left).dot(b.normal).max(0.0)
}

/// Where the surfaces of two texts differ, by colour: how much area of one of them the other one doesn't cover as
/// often, with the same front. There is nothing exactly if the surfaces are the same, however they are divided. What
/// is less than the width of an edge comes from rounding the corners.
fn differences(ours: &str, theirs: &str) -> Vec<(String, f64)> {
    let surfaces = |text: &str| {
        let mut surfaces: BTreeMap<String, Vec<Surface>> = BTreeMap::new();
        for line in Document::parse(text).lines() {
            let Meaning::Shape(shape) = line.meaning() else { continue };
            let corners: Vec<_> = shape.points().iter().map(|point| point.real()).collect();
            if let Some(normal) = area(&corners).unit().filter(|_| shape.kind().is_face()) {
                surfaces.entry(shape.colour.to_string()).or_default().push(Surface { corners, normal });
            }
        }
        surfaces
    };
    let (ours, theirs) = (surfaces(ours), surfaces(theirs));
    let none = Vec::new();
    let mut found = Vec::new();
    for colour in ours.keys().chain(theirs.keys().filter(|colour| !ours.contains_key(*colour))) {
        let sides = [ours.get(colour).unwrap_or(&none), theirs.get(colour).unwrap_or(&none)];
        for (side, name) in ["only ours", "only theirs"].into_iter().enumerate() {
            let mut area = 0.0;
            for surface in sides[side] {
                let covered = |by: &[Surface]| -> f64 {
                    let facing = by.iter().filter(|other| surface.normal.dot(other.normal) > 0.0);
                    facing.filter(|other| surface.is_flat_with(other)).map(|other| shared(surface, other)).sum()
                };
                let more = covered(sides[side]) - covered(sides[1 - side]);
                area += if more > surface.longest().max(1.0) * CLOSE { more } else { 0.0 };
            }
            if area > 0.0 {
                found.push((format!("{name} in colour {colour}"), area));
            }
        }
    }
    found
}

/// The lines of a text without the triangles that a part didn't have before.
fn other_lines(text: &str, before: &str) -> Vec<String> {
    let old: Vec<&str> = before.lines().collect();
    let lines = text.trim_end().lines().filter(|line| !line.starts_with("3 ") || old.contains(line));
    lines.map(|line| line.trim_end().to_owned()).collect()
}

/// proves: GEB-077 GEB-078 GEB-079 GEB-080 GEB-081 GEB-082 GEB-083 GEB-084 GEB-085 GEB-086 GEB-087 GEB-088 GEB-089
/// proves: GEB-090 GEB-091 GEB-092 GEB-100 FMT-051a
///
/// The original divides surfaces by chance, so not the triangles are compared but what they cover.
#[test]
#[ignore = "needs oracle/setup"]
fn bodies_have_the_same_surfaces() {
    let mut failed = String::new();
    for job in oracle::jobs("solids") {
        let part = part(&job);
        let (ours, theirs) = (made("combine-solids", &part, &Setup::new(), |_| true).text(), job.result());
        let mut found: Vec<_> =
            differences(&ours, &theirs).into_iter().map(|(what, area)| (what, area.to_string())).collect();
        let (a, b) = (other_lines(&ours, &part.text()), other_lines(&theirs, &part.text()));
        if a != b {
            found.push(("other lines".into(), format!("{:?}", a.iter().zip(&b).find(|(a, b)| a != b))));
        }
        let fixes = fixes(&job);
        for (what, detail) in &found {
            if !fixes.contains(&what.as_str()) {
                writeln!(failed, "{}: {what}: {detail}", job.name).unwrap();
            }
        }
        for fix in fixes.iter().filter(|fix| !found.iter().any(|(what, _)| what == *fix)) {
            writeln!(failed, "{}: there is no longer a difference {fix}", job.name).unwrap();
        }
    }
    assert!(failed.is_empty(), "{failed}");
}

/// proves: GEA-140 GEA-141 GEA-142 GEA-143 GEA-144 GEA-145 GEA-146 GEA-147 GEA-148
#[test]
#[ignore = "needs oracle/setup"]
fn shapes_are_led_along_paths_in_the_same_way() {
    common::compare("sweep", "sweep", 1.1e-6, |given| settings(given).into_iter().collect());
    let mut failed = String::new();
    for job in oracle::jobs("sweep-lines") {
        let setup = setup(&settings(&job.settings));
        for difference in job.differences(&made("sweep", &part(&job), &setup, |_| true).text(), 1.1e-6) {
            writeln!(failed, "{}: {difference}", job.name).unwrap();
        }
    }
    assert!(failed.is_empty(), "{failed}");
}

/// The settings of the original's window for sweeping in our words.
fn settings(given: &Given) -> Vec<(&'static str, String)> {
    let names = [
        ("maxPathSegmentLength", "longest"),
        ("transitionCount", "changes"),
        ("transitionCurveControl", "curve"),
        ("transitionCurveCenter", "centre"),
        ("pathAngleForLine", "crease"),
        ("rotation", "turn"),
        ("compensation", "widened"),
        ("inverted", "inverted"),
    ];
    names.iter().filter_map(|(old, new)| Some((*new, given.get(*old)?.clone()))).collect()
}

fn setup(settings: &[(&str, String)]) -> Setup {
    settings.iter().map(|(name, value)| ((*name).to_owned(), value.clone())).collect()
}

/// Whether two lines about solid bodies say the same, as far as 32-bit floats can tell, with which the original writes
/// the places of bodies.
fn is_same_solid(ours: &Solid, theirs: &Solid) -> bool {
    let place = |solid: &Solid| {
        let mut solid = solid.clone();
        let own = solid.placement_mut().map(|own| std::mem::take(own).to::<f64>());
        let numbers = own.map(|own| [own.offset, own.matrix[0], own.matrix[1], own.matrix[2]].map(|row| row.0));
        (solid, numbers.unwrap_or_default().concat())
    };
    let ((ours, a), (theirs, b)) = (place(ours), place(theirs));
    ours == theirs && a.iter().zip(&b).all(|(a, b)| (a - b).abs() <= 2e-6 * a.abs().max(1.0))
}

/// proves: GEB-099
#[test]
#[ignore = "needs oracle/setup"]
fn bodies_move_in_the_same_way() {
    let axes = "1 0 0 0 1 0 0 0 1";
    let mut failed = String::new();
    for (tool, original) in [
        ("move", "solid-translate"),
        ("rotate", "solid-rotate"),
        ("scale", "solid-scale"),
        ("swap-axes", "solid-swap"),
        ("round", "solid-round"),
        ("", "solid-colour"),
    ] {
        let jobs = oracle::jobs(original);
        assert!(!jobs.is_empty(), "there are no jobs for {original}");
        for job in jobs {
            let given = |name: &str, usual: &str| job.settings.get(name).map_or(usual, String::as_str).to_owned();
            let point = |usual| ["x", "y", "z"].map(|axis| given(axis, usual)).join(" ");
            let frame = ("frame", format!("0 0 0 {axes}"));
            let settings = match tool {
                "move" => vec![frame, ("by", point("0"))],
                "rotate" => vec![frame, ("axis", "y".into()), ("angle", given("y", "0"))],
                "scale" => vec![frame, ("by", point("1"))],
                "swap-axes" => vec![frame, ("axes", given("pair", "").to_lowercase())],
                _ => ["coordinates", "matrices", "axes"]
                    .into_iter()
                    .filter_map(|name| Some((name, job.settings.get(name)?.clone())))
                    .collect(),
            };
            // What the original selects: copies only by a click, and never lines for programs that show pictures.
            let is_selected = |meaning: &Meaning| match meaning {
                Meaning::Textured(_) => false,
                Meaning::Solid(solid) => !matches!(**solid, Solid::Copy { .. }) || given("copies", "") == "true",
                _ => Drawn::of(meaning).is_some(),
            };
            let before = part(&job);
            let ours = if tool.is_empty() {
                let code = given("code", "");
                let colour =
                    if code == "-1" { Colour::Direct([0x33, 0x66, 0x99]) } else { Colour::parse(&code).unwrap() };
                let mut text = String::new();
                for line in before.lines() {
                    let is_wanted = matches!(line.meaning(), Meaning::Solid(_)) && is_selected(line.meaning());
                    let coloured = line.with_colour(colour).filter(|_| is_wanted);
                    writeln!(text, "{}", coloured.as_deref().unwrap_or(line.text())).unwrap();
                }
                Document::parse(&text)
            } else {
                made(tool, &before, &setup(&settings), is_selected)
            };
            let theirs = Document::parse(&job.result());
            let solids = |document: &Document| -> Vec<Solid> {
                let lines = document.lines().filter_map(|line| match line.meaning() {
                    Meaning::Solid(solid) => Some((**solid).clone()),
                    _ => None,
                });
                lines.collect()
            };
            let (a, b) = (solids(&ours), solids(&theirs));
            if a.len() != b.len() {
                writeln!(failed, "{}: {} instead of {} bodies", job.name, a.len(), b.len()).unwrap();
            }
            for (ours, theirs) in a.iter().zip(&b).filter(|(a, b)| !is_same_solid(a, b)) {
                writeln!(failed, "{}: {ours}\n  instead of {theirs}", job.name).unwrap();
            }
            // The other tools are proven for all other lines, but not here how colours are changed there.
            let others = job.differences(&ours.text(), 1e-9);
            for other in others.iter().filter(|line| !line.contains("0 !LPE CSG_") && !tool.is_empty()) {
                writeln!(failed, "{}: {other}", job.name).unwrap();
            }
        }
    }
    assert!(failed.is_empty(), "{failed}");
}

/// How many triangles the first body that is shown has, reduced and as calculated.
fn counts(text: &str) -> [usize; 2] {
    let shown = &compile(&Document::parse(text), SolidDetail::Full)[0];
    [shown.reduced().len(), shown.triangles().count()]
}

/// A box with sides of 2, whose top is divided at the middle of an edge. That point is a little too far out, but only
/// for the two surfaces that have it as a corner.
fn dented(out: &str, settings: &str) -> String {
    let sides = "3 16 -1 1 -1 -1 -1 -1 1 -1 -1\n3 16 -1 1 -1 1 -1 -1 1 1 -1\n4 16 -1 1 1 1 1 1 1 -1 1 -1 -1 1\n\
                 4 16 -1 1 -1 -1 1 1 -1 -1 1 -1 -1 -1\n4 16 1 1 -1 1 -1 -1 1 -1 1 1 1 1\n\
                 4 16 -1 -1 -1 -1 -1 1 1 -1 1 1 -1 -1";
    let top = format!("4 16 -1 1 -1 0 1 -{out} 0 1 1 -1 1 1\n4 16 0 1 -{out} 1 1 -1 1 1 1 0 1 1");
    format!("{settings}\n0 !LPE CSG_MESH a 16 0 0 0 1 0 0 0 1 0 0 0 1\n{sides}\n{top}\n0 !LPE CSG_COMPILE a\n")
}

/// proves: GEB-093
#[test]
fn corners_close_to_an_edge_are_joined_with_it() {
    assert_eq!(counts(&dented("1", "")), [12, 14]);
    // 0.0005 units are more than the usual tenth of a thousandth.
    assert_ne!(counts(&dented("1.0005", ""))[0], 12);
    assert_eq!(counts(&dented("1.0005", "0 !LPE CSG_TJUNCTION_EPSILON 1"))[0], 12);
    // What can't be used changes nothing.
    let settings = "0 !LPE CSG_TJUNCTION_EPSILON 1\n0 !LPE CSG_TJUNCTION_EPSILON 0\n0 !LPE CSG_TJUNCTION_EPSILON x";
    assert_eq!(counts(&dented("1.0005", settings))[0], 12);
}

/// proves: GEB-094
#[test]
fn edges_that_are_nearly_straight_become_one() {
    let settings = |value: &str| format!("0 !LPE CSG_TJUNCTION_EPSILON 100\n0 !LPE CSG_EDGE_COLLAPSE_EPSILON {value}");
    // 0.02 in 1 is a bend of 2.3 degrees, whose cosine is 0.9992.
    assert_ne!(counts(&dented("1.02", &settings("0.9999")))[0], 12);
    assert_eq!(counts(&dented("1.02", &settings("0.99")))[0], 12);
    let wrong = settings("0.99\n0 !LPE CSG_EDGE_COLLAPSE_EPSILON 1.5\n0 !LPE CSG_EDGE_COLLAPSE_EPSILON 0");
    assert_eq!(counts(&dented("1.02", &wrong))[0], 12);
}

/// proves: GEB-095
#[test]
fn close_corners_become_one() {
    // The corner of one triangle is 0.0004 units away from where the others have it.
    let text = |settings: &str| dented("1", settings).replacen("-1 -1 -1 1 -1 -1", "-1 -1.0004 -1 1 -1 -1", 1);
    let joined = counts(&dented("1", ""))[0];
    let gap = "0 !LPE CSG_TJUNCTION_EPSILON .0001\n";
    assert_ne!(counts(&text(gap))[0], joined);
    assert_eq!(counts(&text(&format!("{gap}0 !LPE CSG_UNIFY_EPSILON 1")))[0], joined);
    assert_eq!(counts(&text(&format!("{gap}0 !LPE CSG_UNIFY_EPSILON 1\n0 !LPE CSG_UNIFY_EPSILON 11")))[0], joined);
    assert_ne!(counts(&text(&format!("{gap}0 !LPE CSG_UNIFY_EPSILON 1\n0 !LPE CSG_UNIFY_EPSILON 0")))[0], joined);
}

/// proves: GEB-096 FMT-066a
#[test]
fn how_triangles_are_reduced_counts_for_the_whole_file_and_no_other() {
    let part = dented("1", "");
    for word in ["CSG_DONT_OPTIMISE", "CSG_DONT_OPTIMIZE"] {
        assert_eq!(counts(&format!("{part}0 !LPE {word}")), [14, 14]);
    }
    assert_eq!(counts(&part), [12, 14]);
    let late = format!("{}0 !LPE CSG_TJUNCTION_EPSILON 1", dented("1.0005", ""));
    assert_eq!(counts(&late)[0], 12);
    assert_ne!(counts(&dented("1.0005", ""))[0], 12);
}

/// proves: GEB-097 TXT-141
#[test]
fn settings_for_extruding_count_from_their_line_on() {
    let lines = "2 1 0 0 0 0 0 20\n2 2 0 -10 0 0 -10 20\n2 4 0 0 0 0 -10 0\n2 5 -3 0 0 3 0 0";
    let extruded = |settings: &str| {
        let text = format!("{settings}\n0 !LPE CSG_EXTRUDE a 7 0 0 0 1 0 0 0 1 0 0 0 1\n{lines}\n0 !LPE CSG_COMPILE a");
        counts(&text)[1]
    };
    let words = |length: &str| {
        format!("0 !LPE CSG_EXT_CFG any {length} words 1 are 10.0 good 0.5 in 0.0 their false places false")
    };
    assert_eq!(extruded(""), 2);
    assert_eq!(extruded(&words("6")), 8);
    assert_eq!(extruded(&format!("{}\n{}", words("6"), words("12"))), 4);
    for usual in [words("x"), "0 !LPE CSG_EXT_CFG DEFAULT".into()] {
        assert_eq!(extruded(&format!("{}\n{usual}", words("6"))), 2);
    }
    // Written by the original, which spells the same numbers longer.
    let theirs =
        "0 !LPE CSG_EXT_CFG seg_len= 100000.0 no_of_tr= 1 curve= 10.0 center= 0.5 rot= 0.0 comp= false invert= false";
    let Meaning::Solid(theirs) = Document::parse(theirs).line_at(0).unwrap().meaning().clone() else {
        panic!("not a solid line")
    };
    let ours = Solid::Setting(SolidSetting::Extrusion(Sweep::default()));
    assert_eq!(*theirs, ours);
    assert_eq!(
        ours.to_string(),
        "0 !LPE CSG_EXT_CFG seg_len= 100000 no_of_tr= 1 curve= 10 center= .5 rot= 0 comp= false invert= false"
    );
}

/// proves: TXT-138 TXT-139 TXT-140 TXT-142 TXT-143 TXT-144 TXT-145 TXT-146 TXT-147 TXT-148
#[test]
fn lines_are_written_like_the_original_does() {
    let numbers: Vec<Decimal> = (1..=11).chain([13]).map(|number| Decimal::new(number, 0)).collect();
    let rows: Vec<Vector<Decimal>> = numbers.chunks(3).map(|row| Vector([row[0], row[1], row[2]])).collect();
    let placement = Placement { offset: rows[0], matrix: Matrix([rows[1], rows[2], rows[3]]) };
    let words = "MESH EXTRUDE CUBOID ELLIPSOID ELLIPSOID2 QUAD CYLINDER CIRCLE CONE".split(' ');
    let forms = [
        Form::Mesh,
        Form::Extrusion,
        Form::Cuboid,
        Form::Ellipsoid,
        Form::RingedEllipsoid,
        Form::Quad,
        Form::Cylinder,
        Form::Circle,
        Form::Cone,
    ];
    let name = || "c".to_owned();
    let mut lines: Vec<(Solid, String)> = Vec::new();
    for (form, word) in forms.into_iter().zip(words) {
        let body = Solid::Body { form, name: name(), colour: Some(Colour::MAIN), placement };
        lines.push((body, format!("{word} c 16 1 2 3 4 5 6 7 8 9 10 11 13")));
    }
    let copy = Solid::Copy { source: "a".into(), name: name(), colour: Some(Colour::Code(4)), placement };
    lines.push((copy, "TRANSFORM a c 4 1 2 3 4 7 10 5 8 11 6 9 13".into()));
    for (operation, word) in [
        (SolidOperation::Union, "UNION"),
        (SolidOperation::Difference, "DIFFERENCE"),
        (SolidOperation::Intersection, "INTERSECTION"),
    ] {
        let combine = Solid::Combine { operation, sources: ["a".into(), "b".into()], name: name() };
        lines.push((combine, format!("{word} a b c")));
    }
    lines.push((Solid::Compile(name()), "COMPILE c".into()));
    for (setting, text) in [
        (SolidSetting::Quality(3), "QUALITY 3"),
        (SolidSetting::PlaneDistance(0.001), "EPSILON 0.001"),
        (SolidSetting::GapDistance(0.1), "TJUNCTION_EPSILON 0.1"),
        (SolidSetting::Straightness(0.9999), "EDGE_COLLAPSE_EPSILON 0.9999"),
        (SolidSetting::JoinDistance(0.1), "UNIFY_EPSILON 0.1"),
        (SolidSetting::Raw, "DONT_OPTIMISE"),
    ] {
        lines.push((Solid::Setting(setting), text.into()));
    }
    for (solid, text) in lines {
        let line = format!("0 !LPE CSG_{text}");
        assert_eq!(solid.to_string(), line);
        let read = Document::parse(&line);
        assert_eq!(read.line_at(0).unwrap().meaning(), &Meaning::Solid(Box::new(solid)));
    }
}

/// proves: GEB-091
#[test]
fn a_draft_is_rougher_and_knows_where_surfaces_come_from() {
    let text = "0 !LPE CSG_QUALITY 48\n0 !LPE CSG_CUBOID a 1 0 0 0 9 0 0 0 9 0 0 0 9\n\
                0 !LPE CSG_CYLINDER b 2 0 -20 0 5 0 0 0 40 0 0 0 5\n0 !LPE CSG_DIFFERENCE a b c\n0 !LPE CSG_COMPILE c";
    let part = Document::parse(text);
    let lines: Vec<_> = part.lines().map(|line| line.id()).collect();
    for (detail, segments) in [(SolidDetail::Full, 48), (SolidDetail::Draft, 12)] {
        let shown = compile(&part, detail);
        assert_eq!((shown.len(), shown[0].line), (1, lines[4]));
        let walls = shown[0].triangles().filter(|(_, origin)| origin.line == lines[2]);
        let directions = walls.map(|([a, b, c], origin)| {
            assert_eq!(origin.colour, Colour::Code(2));
            let normal = (b - a).cross(c - a).unit().unwrap();
            assert!(normal.dot(a) < 0.0);
            normal[0].atan2(normal[2]).to_degrees().round() as i64
        });
        assert_eq!(directions.collect::<BTreeSet<_>>().len(), segments);
    }
}

/// Bodies are calculated faster than by the original, and those with fewer than 1,000 triangles in less than 0.1 s.
#[test]
#[ignore = "needs oracle/setup"]
fn compiling_is_fast() {
    if cfg!(debug_assertions) {
        return; // Only an optimised program is as fast as it has to be.
    }
    for job in oracle::jobs("solids").iter().filter(|job| !job.settings.contains_key("text")) {
        let part = part(job);
        let run = || {
            let start = Instant::now();
            let count: usize = compile(&part, SolidDetail::Full).iter().map(|body| body.reduced().len()).sum();
            (start.elapsed().as_secs_f64() * 1000.0, count)
        };
        // Other programs on the machine can only make it slower.
        let (time, count) = (0..5).map(|_| run()).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
        let times = include_str!("../../../oracle/times.tsv").lines();
        let own = times.filter_map(|line| line.strip_prefix(&job.name)?.split('\t').nth(2)?.parse::<f64>().ok()).next();
        println!("{}: {count} triangles in {time:.1} ms, the original {own:?} ms", job.name);
        assert!(time < own.unwrap() && (count >= 1000 || time < 100.0), "{}: {time} ms", job.name);
    }
}

/// What the tool makes of the lines of a part.
fn combined(text: &str) -> String {
    made("combine-solids", &Document::parse(text), &Setup::new(), |_| true).text()
}

const CYLINDER: &str = "0 !LPE CSG_CYLINDER a 4 0 0 0 10 0 0 0 10 0 0 0 10\n0 !LPE CSG_COMPILE a";

/// proves: GEB-100
#[test]
#[ignore = "needs oracle/setup"]
fn coordinates_are_as_short_as_32_bit_floats() {
    let text = combined(CYLINDER);
    let numbers = text.lines().filter(|line| line.starts_with("3 ")).flat_map(|line| line.split(' ').skip(2));
    assert!(numbers.clone().any(|number| number == "3.8268344"));
    assert_eq!(numbers.filter(|number| number.trim_start_matches(['-', '.']).len() > 10).collect::<Vec<_>>(), [""; 0]);
}

/// proves: GEB-092 GEB-097
#[test]
fn settings_with_a_wrong_number_of_words_say_nothing() {
    for words in ["EPSILON", "EPSILON 1 1", "EXT_CFG", "EXT_CFG 1", "EXT_CFG default", "EXT_CFG DEFAULT 1", "QUALITY"] {
        let line = Document::parse(&format!("0 !LPE CSG_{words}"));
        assert!(!matches!(line.line_at(0).unwrap().meaning(), Meaning::Solid(_)), "{words}");
    }
}

/// proves: GEB-077 GEB-097
#[test]
fn constants_can_stand_for_colours_and_counts() {
    let text = "0 !LPE CONST two = 2\n0 !LPE CSG_CUBOID a two 0 0 0 1 0 0 0 1 0 0 0 1\n\
                0 !LPE CSG_EXT_CFG a 6 a two a 10 a 0.5 a 0 a true a false";
    let part = Document::parse(text);
    let solids = [1, 2].map(|at| match part.line_at(at).unwrap().meaning() {
        Meaning::Solid(solid) => (**solid).clone(),
        other => panic!("{other:?}"),
    });
    assert!(matches!(solids[0], Solid::Body { colour: Some(Colour::Code(2)), .. }));
    assert!(matches!(solids[1], Solid::Setting(SolidSetting::Extrusion(Sweep { changes: 2, widened: true, .. }))));
}

/// proves: GEB-100
#[test]
#[ignore = "needs oracle/setup"]
fn lines_without_a_body_stay() {
    for place in ["0 0 0 1e300 0 0 0 1e300 0 0 0 1e300", "1e300 0 0 1 0 0 0 1 0 0 0 1", "0 0 1e30 1 0 0 0 1 0 0 0 1"] {
        for form in ["CUBOID", "ELLIPSOID", "ELLIPSOID2", "CYLINDER", "CONE"] {
            let text = format!("0 !LPE CSG_{form} a 1 {place}\n0 !LPE CSG_COMPILE a");
            assert_eq!(combined(&text), text);
        }
    }
}

/// Bodies that are far from each other don't have to be cut.
#[test]
fn many_bodies_can_be_joined() {
    let mut text = String::from("0 !LPE CSG_CUBOID a 1 0 0 0 1 0 0 0 1 0 0 0 1\n");
    for step in 0..14 {
        let offset = 10 << step;
        writeln!(text, "0 !LPE CSG_TRANSFORM a b 1 {offset} 0 0 1 0 0 0 1 0 0 0 1\n0 !LPE CSG_UNION a b a").unwrap();
    }
    let shown = compile(&Document::parse(&(text + "0 !LPE CSG_COMPILE a")), SolidDetail::Full);
    assert_eq!(shown[0].triangles().count(), 12 << 14);
}

/// How much is inside of the triangles of a part, less than nothing if their fronts are there.
fn volume(text: &str) -> f64 {
    let document = Document::parse(text);
    let corners = document.lines().filter_map(|line| match line.meaning() {
        Meaning::Shape(shape) => <[ldraw::Point; 3]>::try_from(shape.points()).ok(),
        _ => None,
    });
    corners.map(|corners| corners.map(Vector::real)).map(|[a, b, c]| a.dot(b.cross(c)) / 6.0).sum()
}

/// Bodies in a file whose corners go clockwise around the front.
///
/// proves: GEB-100
#[test]
#[ignore = "needs oracle/setup"]
fn fronts_are_outside_in_clockwise_files_too() {
    let cuboid = "0 !LPE CSG_CUBOID a 16 0 0 0 10 0 0 0 10 0 0 0 10\n0 !LPE CSG_COMPILE a";
    let outside = volume(&combined(&format!("0 BFC CERTIFY CCW\n{cuboid}")));
    let clockwise = volume(&combined(&format!("0 BFC CERTIFY CW\n{cuboid}")));
    assert!((outside.abs() - 8000.0).abs() < 1.0 && (outside + clockwise).abs() < 1e-6, "{outside} {clockwise}");
    // A mesh whose own surfaces are written like that is the same body.
    let written: Vec<_> = combined(cuboid).lines().filter(|line| line.starts_with('3')).map(str::to_owned).collect();
    let flipped = written.iter().map(|line| {
        let words: Vec<_> = line.split(' ').collect();
        [&words[..2], &words[8..], &words[5..8], &words[2..5]].concat().join(" ")
    });
    let mesh = |facing: &str, lines: Vec<String>| {
        let place = "0 0 0 1 0 0 0 1 0 0 0 1";
        let cut = "0 !LPE CSG_CUBOID b 16 0 0 0 5 0 0 0 5 0 0 0 5\n0 !LPE CSG_DIFFERENCE a b c\n0 !LPE CSG_COMPILE c";
        let made =
            combined(&format!("0 BFC CERTIFY {facing}\n0 !LPE CSG_MESH a 16 {place}\n{}\n{cut}", lines.join("\n")));
        volume(made.split_once("// Inlined:").unwrap().1)
    };
    let (here, there) = (mesh("CCW", written.clone()), mesh("CW", flipped.collect()));
    assert!((here.abs() - 7000.0).abs() < 1.0 && (here + there).abs() < 1e-6, "{here} {there}");
}
