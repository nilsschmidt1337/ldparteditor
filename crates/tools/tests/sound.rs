//! What tools make is as the check wants it: no surface without area, dented or twice, no line that never shows.
#![allow(clippy::unwrap_used, clippy::panic, reason = "a test may stop")]

mod common;

use std::sync::Arc;

use common::change;
use ldraw::{Author, Checks, Document, IssueKind, Library, Limits, Palette, Severity, ShapeKind, Subject};
use mesh::Vector;
use tools::{MakePrimitive, Refusal, Settings};

/// What is wrong with the shapes of a part, each with its line.
fn faults(part: &str) -> Vec<String> {
    let document = Document::parse(part);
    let subject = Subject {
        document: &document,
        name: "",
        file: None,
        library: &Arc::new(Library::default()),
        palette: &Arc::new(Palette::default()),
        limits: Limits::default(),
        author: &Author::default(),
    };
    let about_shapes = |kind: IssueKind| kind.severity() == Severity::Error || kind == IssueKind::Double;
    let issues = Checks::default().follow(&subject);
    let wrong = issues.iter().filter(|issue| issue.line.is_some() && about_shapes(issue.kind));
    wrong.map(|issue| format!("{:?}: {}", issue.kind, document.line(issue.line.unwrap()).unwrap().text())).collect()
}

/// The sum of the areas of all surfaces, and of the ways their fronts point, by whose length surfaces that face each
/// other don't count.
fn areas(part: &str) -> [f64; 2] {
    let document = Document::parse(part);
    let faces = document.lines().filter_map(|line| line.meaning().shape()).filter(|shape| shape.kind().is_face());
    let front = |points: Vec<Vector>| {
        let around = points.windows(2).map(|side| (side[0] - points[0]).cross(side[1] - points[0]) * 0.5);
        around.fold(Vector::ZERO, |sum, one| sum + one)
    };
    let fronts: Vec<_> = faces.map(|face| front(face.points().iter().map(|point| point.real()).collect())).collect();
    [fronts.iter().map(|front| front.length()).sum(), fronts.into_iter().fold(Vector::ZERO, |a, b| a + b).length()]
        .map(|area| (area * 1e4).round() / 1e4)
}

fn count(part: &str, kind: ShapeKind) -> usize {
    Document::parse(part).lines().filter_map(|line| line.meaning().shape()).filter(|shape| shape.kind() == kind).count()
}

/// What a tool adds to or makes of lines.
fn made(tool: &str, part: &str, setup: &[(&str, &str)]) -> String {
    change(tool, part, setup).unwrap().0
}

#[test]
fn a_wall_through_a_plane_is_two_triangles_with_one_front() {
    for (toward, area) in [("plane", 25.0), ("mirrored", 50.0)] {
        let part = made("extrude", "2 24 0 -5 0 10 5 0", &[("toward", toward), ("axis", "y")]);
        assert_eq!((areas(&part), faults(&part)), ([area, area], vec![]), "{part}");
        // The front stays also if a point of the chain is in the plane, or the walls go through it more than once.
        let chain = "2 24 0 -5 0 5 0 0\n2 24 5 0 0 10 5 0\n2 24 10 5 0 30 -5 0";
        let [all, front] = areas(&made("extrude", chain, &[("toward", toward), ("axis", "y")]));
        assert_eq!(all, front, "{toward}");
    }
}

#[test]
fn where_three_lines_meet_there_is_one_edge() {
    let part = "2 24 0 0 0 10 0 0\n2 24 10 0 0 20 0 0\n2 24 10 0 0 10 0 10\n2 24 20 0 0 10 0 0";
    let part = made("extrude", part, &[("toward", "along"), ("axis", "y"), ("distance", "5")]);
    assert_eq!(count(&part, ShapeKind::Quad), 3);
    assert_eq!(part.lines().filter(|line| *line == "2 24 10 0 0 10 5 0").count(), 1, "{part}");
}

#[test]
fn flat_walls_have_nothing_between_them() {
    let corner = |at: f64| (at * std::f64::consts::TAU / 16.0).sin_cos();
    let line = |at: u32| {
        let [(z, x), (dz, dx)] = [corner(at.into()), corner((at + 1).into())];
        format!("2 24 {:.4} 0 {:.4} {:.4} 0 {:.4}\n", 10.0 * x, 10.0 * z, 10.0 * dx, 10.0 * dz)
    };
    let circle: String = (0..16).map(line).collect();
    let flat = made("extrude", &circle, &[("toward", "outward"), ("axis", "y"), ("distance", "2")]);
    assert_eq!((count(&flat, ShapeKind::Quad), count(&flat, ShapeKind::Conditional), faults(&flat)), (16, 0, vec![]));
    let round = made("extrude", &circle, &[("toward", "along"), ("axis", "y"), ("distance", "2")]);
    assert_eq!((count(&round, ShapeKind::Conditional), faults(&round)), (16, vec![]));
}

#[test]
fn only_a_diagonal_that_stays_inside_is_turned() {
    let square = "3 16 0 0 0 10 0 0 10 0 10\n3 16 10 0 10 0 0 10 0 0 0";
    assert_eq!(areas(&made("turn-diagonal", square, &[])), [100.0, 100.0]);
    let dented = [
        "3 16 0 0 0 10 0 0 0 0 10\n3 16 0 0 0 0 0 10 -10 0 -10",
        "3 16 0 0 0 20 0 0 5 0 5\n3 16 0 0 0 5 0 5 0 0 20",
        // Beside the diagonal there is no room for another triangle.
        "3 16 0 0 0 10 0 0 0 0 10\n3 16 0 0 0 0 0 10 -10 0 0",
    ];
    for part in dented {
        assert!(matches!(change("turn-diagonal", part, &[]), Err(Refusal::Impossible(_))), "{part}");
    }
    // Others are turned, and what stays is told.
    let stays = "3 2 50 0 0 60 0 0 50 0 10\n3 2 50 0 0 50 0 10 40 0 -10";
    let (text, output) = change("turn-diagonal", &format!("{}\n{stays}", square.replace("3 16", "3 4")), &[]).unwrap();
    assert!(text.ends_with(stays) && !text.starts_with("3 4 0 0 0 10 0 0"), "{text}");
    assert_eq!(output.counts.iter().map(|count| count.number).collect::<Vec<_>>(), [1, 0, 1]);
}

/// Surfaces of the sticker 4510086c.dat of the library.
const STICKER: &str = "4 15 -57.2 -.25 -27.65 -57.55 -.25 -28.3 -57.2 -.25 -28.35 -56.7 -.25 -27.75
4 15 -56.7 -.25 -27.75 -57.2 -.25 -28.35 -56.2 -.25 -28.3 -56.4 -.25 -28
4 15 -57.2 -.25 -28.35 -56.9 -.25 -28.55 -56.05 -.25 -28.8 -56.2 -.25 -28.3
4 0 -57.55 -.25 -29.9 -57.15 -.25 -29.85 -57.2 -.25 -28.35 -57.55 -.25 -28.3
4 0 -57.2 -.25 -28.35 -57.15 -.25 -29.85 -56.9 -.25 -29.65 -56.9 -.25 -28.55";

#[test]
fn smaller_surfaces_are_as_sound_as_the_large_ones() {
    assert_eq!(faults(STICKER), <[String; 0]>::default());
    for into in ["quads", "triangles"] {
        let mut part = STICKER.to_owned();
        for _ in 0..3 {
            part = made("subdivide", &part, &[("into", into)]);
            assert_eq!(faults(&part), <[String; 0]>::default(), "{into}");
            let [all, front] = areas(&part);
            assert!((all - front).abs() < 1e-3, "{into}: {all} {front}");
        }
        let (text, output) =
            change("subdivide", "4 16 0 0 0 1 0 0 1 0 .000001 0 0 .000001", &[("into", into)]).unwrap();
        assert!(text.is_empty() && output.counts.iter().any(|count| count.words[1].contains("without size")), "{text}");
    }
}

#[test]
fn primitives_with_any_number_of_edges_are_sound() {
    let looks = "circle ring cone torus cylinder plain-cylinder sloped-cylinder convex-sloped-cylinder helical-cylinder \
                 helical-edge disc negative-disc truncated-negative-disc chord tangent sphere";
    for look in looks.split(' ') {
        for divisions in ["8", "16", "48", "100", "200", "360"] {
            let own = [("detail", "own"), ("divisions", divisions), ("mixed", "true"), ("across", divisions)];
            for more in [
                [("minor", "1"), ("side", "tube")],
                [("minor", "2"), ("side", "tube")],
                [("minor", ".1"), ("side", "inside")],
            ] {
                if look != "torus" && more[0].1 != "1" {
                    continue;
                }
                let setup = [&[("look", look)], &own[..], &more].concat();
                let setup = setup.into_iter().map(|(name, value)| (name.to_owned(), value.to_owned())).collect();
                let shapes = MakePrimitive::read(&setup).unwrap().primitive().unwrap().shapes();
                let part = shapes.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n");
                let wrong = faults(&part);
                assert!(
                    wrong.is_empty(),
                    "{look} {divisions} {more:?}: {} of {}, {}",
                    wrong.len(),
                    shapes.len(),
                    wrong[0]
                );
            }
        }
    }
}
