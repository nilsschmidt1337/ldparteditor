//! Compares what is done by hand with what the original program made of the same.
#![allow(clippy::unwrap_used, clippy::panic, reason = "a test may stop")]

mod common;

use common::Bench;
use decimal::Decimal;
use editor::{Act, Adding, Addition, Problem, Step, Touch, Viewing};
use ldraw::{Colour, Document, Drawn, Point, ShapeKind};
use mesh::{Matrix, Placement, Vector};
use oracle::Job;
use tools::{Axes, Selection, SnapSize, SnapValue, keyed};
use viewport::{Area, Camera, Frame, Held};

/// Points that are written one after the other.
fn points(text: &str) -> Vec<Point> {
    let numbers: Vec<Decimal> =
        text.split([' ', ';']).filter(|word| !word.is_empty()).map(|word| word.parse().unwrap()).collect();
    numbers.as_chunks::<3>().0.iter().copied().map(Vector).collect()
}

/// Whether a job has a switch on.
fn is_set(job: &Job, name: &str) -> bool {
    job.settings.get(name).is_some_and(|value| value == "true")
}

/// Does all jobs of a tool with `act`, which is what a page would do, and compares the part afterwards.
fn compare_parts(tool: &str, tolerance: f64, act: impl Fn(&mut Bench, &Job)) {
    compare(tool, |bench, job| {
        act(bench, job);
        job.differences(&bench.text(), tolerance)
    });
}

/// Fails if `differences` finds any in one of the jobs of a tool.
fn compare(tool: &str, differences: impl Fn(&mut Bench, &Job) -> Vec<String>) {
    let mut bench = Bench::new("");
    bench.editor.update_library(|library| *library = oracle::library());
    let jobs = oracle::jobs(tool);
    assert!(!jobs.is_empty(), "there are no jobs for {tool}");
    let mut failed = Vec::new();
    for job in jobs {
        prepare(&mut bench, &job);
        let differences = differences(&mut bench, &job);
        if !differences.is_empty() {
            let first: Vec<_> = differences.iter().take(6).map(String::as_str).collect();
            failed.push(format!("{}: {} differences\n  {}", job.name, differences.len(), first.join("\n  ")));
        }
    }
    assert!(failed.is_empty(), "{} jobs\n{}", failed.len(), failed.join("\n"));
}

/// Opens the part of a job with its selection, view and pivot.
fn prepare(bench: &mut Bench, job: &Job) {
    let text = job.settings.get("with").map(|line| format!("{}\n{line}", job.part().text().trim_end()));
    let document = text.map_or_else(|| job.part(), |text| Document::parse(&text));
    bench.editor.update_library(|library| {
        oracle::add_neighbours(library, job);
        oracle::load(library, &document);
    });
    bench
        .editor
        .parts()
        .iter()
        .map(editor::Part::id)
        .collect::<Vec<_>>()
        .into_iter()
        .for_each(|id| bench.editor.close(id));
    bench.editor.open(&job.name, None, document);
    bench.viewing = Viewing::default();
    bench.viewing.follow(&bench.editor);
    if let Some(lines) = &job.lines {
        let document = bench.editor.part().unwrap().document();
        let lines = lines.iter().filter_map(|number| document.line_at(number - 1));
        let lines = lines.filter(|line| Drawn::of(line.meaning()).is_some()).map(|line| line.id()).collect();
        let points = keyed(job.points.iter().copied());
        bench.editor.select(Selection { lines, points, ..Selection::default() }).unwrap();
    } else {
        bench.run("select-all");
    }
    if let Some(view) = job.settings.get("view") {
        // The original's directions are left, down and toward the viewer.
        let rows = points(view).iter().map(|row| -row.real()).collect::<Vec<_>>();
        bench.viewing.eye_mut().camera.orientation = Matrix([rows[0], rows[1], rows[2]]);
    } else {
        bench.viewing.eye_mut().camera.orientation = Matrix(Vector::AXES.map(|row: Point| -row.real()));
    }
    let [offset, x, y, z] = points(job.settings.get("handle").map_or("0 0 0 1 0 0 0 1 0 0 0 1", |text| text))[..]
    else {
        panic!("four points say where the handles are")
    };
    bench.editor.set_pivot(Some(Placement { offset, matrix: Matrix::from_columns([x, y, z]) })).unwrap();
}

/// proves: GEA-191 GEA-192 GEA-192a GEA-193 GEA-194 GEB-076 RND-056
#[test]
#[ignore = "needs oracle/setup"]
fn handles_and_views_go_to_the_same_places() {
    compare("handles", |bench, job| {
        let to = job.settings["to"].as_str();
        let id = match to {
            "view" => "look-along-handles".to_owned(),
            _ if to.contains('-') => format!("handles-{to}"),
            _ => format!("handles-to-{to}"),
        };
        bench.run(id.trim_start_matches("chosen-"));
        let Camera { orientation, centre, .. } = bench.viewing.eye().camera;
        let pivot = bench.editor.pivot();
        let ours = if to == "view" {
            // The original's directions are left, down and toward the viewer.
            Placement { offset: centre, matrix: Matrix(orientation.0.map(|row| -row)).transposed() }
        } else {
            Placement { offset: pivot.offset.real(), matrix: Matrix(pivot.matrix.0.map(Vector::real)) }
        };
        let theirs = job.result();
        let theirs =
            points(theirs.trim_end().strip_prefix("1 0 ").and_then(|text| text.strip_suffix(" handle")).unwrap());
        let theirs = Placement { offset: theirs[0], matrix: Matrix([theirs[1], theirs[2], theirs[3]]) };
        let near = |a: Vector, b: Point| (a - b.real()).length() < 1e-5;
        let [ours_x, ours_y, ours_z] = ours.matrix.columns();
        let [x, y, z] = theirs.matrix.columns();
        // Where only z has a meaning, the original often makes left-handed axes, and x can be any direction.
        let turns = to == "edge" || to.contains('-');
        let differences = [
            (!near(ours.offset, theirs.offset), "place"),
            (near(ours_z, -z), "fronts"),
            (!near(ours_z, z) && !near(ours_z, -z), "direction"),
            (!turns && !(near(ours_x, x) && near(ours_y, y)), "axes"),
            (turns && (ours_x.cross(ours_y) - ours_z).length() > 1e-9, "hand"),
        ];
        let differences = differences.into_iter().filter(|(is_so, _)| *is_so);
        job.unexpected(differences.map(|(_, what)| what.to_owned()).collect())
    });
}

/// proves: GEB-053
#[test]
#[ignore = "needs oracle/setup"]
fn subparts_go_to_the_pivot_in_the_same_way() {
    compare_parts("onto-handles", 1e-5, |bench, job| {
        bench.run(if is_set(job, "unscaled") { "unscaled-subpart-to-handles" } else { "subpart-to-handles" });
    });
}

/// proves: GEB-061 GEB-067 GEB-069 GEB-075 GEA-074 INT-191a
#[test]
#[ignore = "needs oracle/setup"]
fn steps_move_everything_to_the_same_places() {
    compare_parts("step", 1e-4, |bench, job| {
        let setting = |name: &str, usual: &str| job.settings.get(name).map_or(usual, String::as_str).to_owned();
        bench.viewing.act = match setting("act", "").as_str() {
            "MOVE" => Act::Move,
            "ROTATE" => Act::Rotate,
            "SCALE" => Act::Scale,
            _ => Act::All,
        };
        let snap: Vec<Decimal> = setting("snap", "1 1 22.5 1.1").split(' ').map(|word| word.parse().unwrap()).collect();
        if [snap[0], snap[1]] == [Decimal::from(8), Decimal::from(10)] {
            bench.viewing.snap.size = SnapSize::Plate;
        } else {
            bench.viewing.snap.set(SnapValue::Shift, snap[1]);
        }
        bench.viewing.snap.set(SnapValue::Turn, snap[2]);
        bench.viewing.snap.set(SnapValue::Scale, snap[3]);
        bench.viewing.handling.axes = Axes(['X', 'Y', 'Z'].map(|axis| setting("axes", "").contains(axis)));
        bench.viewing.handling.is_global = is_set(job, "global");
        bench.viewing.handling.takes_neighbours = is_set(job, "adjacent");
        let id = ["step-forward", "step-back", "copy-forward", "copy-back"];
        let id = id[usize::from(is_set(job, "back")) + 2 * usize::from(is_set(job, "copy"))];
        for _ in 0..setting("times", "1").parse().unwrap() {
            bench.run(id);
        }
    });
}

/// What a job adds.
fn addition(job: &Job) -> Addition {
    match job.settings["kind"].as_str() {
        "point" => Addition::Shape(ShapeKind::Vertex),
        "line" => Addition::Shape(ShapeKind::Line),
        "distance" => Addition::Shape(ShapeKind::Distance),
        "triangle" => Addition::Shape(ShapeKind::Triangle),
        "angle" => Addition::Shape(ShapeKind::Protractor),
        "quad" => Addition::Shape(ShapeKind::Quad),
        _ => Addition::Shape(ShapeKind::Conditional),
    }
}

/// Adds what comes of pressing a place or drawing a rectangle around some points.
fn press(bench: &mut Bench, camera: Camera, points: &[Point], at: Option<[f64; 2]>) {
    let frame = Frame { camera, area: Area { x: 0.0, y: 0.0, width: 1000.0, height: 1000.0 } };
    let held = Held { shift: false, control: false, alt: false };
    let (editor, viewing) = (&bench.editor, &bench.viewing);
    let at = at.map(|_| [0, 1].map(|axis| frame.project(points[0].real()).0[axis]));
    let pressed = viewing.adding.as_ref().unwrap().press(&Touch {
        editor,
        viewing,
        frame: &frame,
        points,
        at,
        surface: None,
        held,
    });
    bench.viewing.adding = Some(pressed.adding);
    bench.editor.add_lines(pressed.lines).unwrap();
}

/// proves: GEA-050 GEA-051 GEA-052 GEA-053 GEA-053a GEA-054 GEA-055 GEA-056 GEA-061
#[test]
#[ignore = "needs oracle/setup"]
fn pressed_points_make_the_same_shapes() {
    compare_parts("add", 1e-6, |bench, job| {
        bench.viewing.adding = Some(Adding::new(addition(job)));
        bench.viewing.snap.set(SnapValue::Shift, Decimal::new(1, 3));
        bench.viewing.rules.turns_away = is_set(job, "turned");
        bench.viewing.rules.allows_invalid = is_set(job, "invalid");
        let colour = job.settings.get("colour").map(|code| Colour::parse(code).unwrap());
        bench.editor.colour = colour.unwrap_or(Colour::MAIN);
        for point in points(&job.settings["at"]) {
            let camera = Camera { scale: 10.0, centre: point.real(), ..bench.viewing.eye().camera };
            let is_point = addition(job) == Addition::Shape(ShapeKind::Vertex);
            press(bench, camera, &[point], is_point.then_some([0.0; 2]));
        }
    });
}

/// proves: GEA-012 GEA-060
#[test]
#[ignore = "needs oracle/setup"]
fn rectangles_use_the_same_points() {
    compare_parts("press", 1e-6, |bench, job| {
        let numbers =
            |name: &str| job.settings[name].split(' ').map(|word| word.parse().unwrap()).collect::<Vec<f64>>();
        let (from, to, scale) = (numbers("from"), numbers("to"), numbers("scale")[0]);
        bench.viewing.adding = Some(Adding::new(addition(job)));
        if let Some(pixels) = job.settings.get("pixels") {
            // One pixel stands for none in the original.
            bench.viewing.merge_distance = Some(pixels.parse().unwrap()).filter(|pixels| *pixels > 1);
        }
        if let Some(apart) = job.settings.get("apart") {
            bench.viewing.rules.apart = apart.parse().unwrap();
        }
        let part = bench.editor.part().unwrap();
        let shapes = ldraw::flatten(part.document(), part.file(), bench.editor.library()).shapes;
        let is_between = |value: f64, axis: usize| (value - from[axis]) * (value - to[axis]) <= 0.0;
        let inside = shapes.iter().flat_map(|placed| placed.shape.points().iter().copied()).filter(|point| {
            let Vector([x, y, _]) = point.real();
            is_between(x, 0) && is_between(y, 1)
        });
        let inside: Vec<_> = keyed(inside).into_values().collect();
        press(bench, Camera { scale, ..Camera::FRONT }, &inside, None);
    });
}

/// proves: GEA-064 GEA-064a
#[test]
#[ignore = "needs oracle/setup"]
fn the_same_lines_are_deleted() {
    compare_parts("delete", 1e-6, |bench, job| {
        bench.viewing.handling.takes_neighbours = is_set(job, "adjacent");
        // The original says nothing when there is nothing to delete.
        let deleted = bench.editor.delete(&bench.viewing);
        assert!(matches!(deleted, Ok(()) | Err(Problem::OnlyPoints)), "{deleted:?}");
    });
}

/// proves: GEB-054 GEB-057
#[test]
#[ignore = "needs oracle/setup"]
fn the_same_lines_are_copied() {
    compare_parts("paste", 1e-6, |bench, _| {
        bench.run("copy");
        bench.run("paste");
    });
}

/// proves: GEA-070 GEA-070a GEA-070b GEA-071 INT-094 INT-095
#[test]
#[ignore = "needs oracle/setup"]
fn typed_numbers_change_lines_in_the_same_way() {
    compare("fields", |bench, job| {
        let document = bench.editor.part().unwrap().document().clone();
        let at = job.settings.get("line").map_or(document.len(), |number| number.parse().unwrap()) - 1;
        let line = bench.line(at);
        bench.viewing.handling.takes_neighbours = is_set(job, "adjacent");
        let number = |name: &str| job.settings.get(name).map(|value| value.parse::<Decimal>().unwrap());
        let result = if let Some(degrees) = number("angle") {
            bench.editor.set_angle(&bench.viewing, line, degrees, is_set(job, "locked"), Step::New)
        } else if let Some(length) = number("length") {
            bench.editor.set_length(&bench.viewing, line, length, Step::New)
        } else {
            let numbers = points(&job.settings["numbers"]);
            let shape = document.line(line).unwrap().meaning().shape().map(|shape| shape.points().to_vec());
            match shape {
                Some(before) => {
                    let mut changed = (0..before.len()).filter(|at| before[*at] != numbers[*at]);
                    let at = changed.next().unwrap();
                    assert_eq!(changed.next(), None, "only one point changes at a time");
                    bench.editor.set_point(&bench.viewing, line, at, numbers[at], Step::New)
                }
                None => {
                    let matrix = Matrix([numbers[1], numbers[2], numbers[3]]);
                    bench.editor.set_placement(line, &Placement { offset: numbers[0], matrix }, Step::New)
                }
            }
        };
        // What can't be done leaves the part as it was.
        let _refused = result.is_err();
        // Its sines are 32-bit floats.
        job.differences(&bench.text(), if job.settings.contains_key("angle") { 5e-5 } else { 1e-9 })
    });
}

/// Lets a tool work on the lines that are marked in the text, or on the point that is selected alone.
fn apply_to_text(bench: &mut Bench, job: &Job, tool: &str, settings: &[(&str, &str)]) {
    if let Some(lines) = job.lines.as_ref().filter(|lines| !lines.is_empty()) {
        let [first, last] = [lines.first(), lines.last()].map(|number| *number.unwrap());
        bench.editor.put_cursor(first - 1..last, 0).unwrap();
    } else if job.points.is_empty() {
        let all = bench.editor.part().unwrap().document().len();
        bench.editor.put_cursor(0..all, 0).unwrap();
    }
    let tool = tools::TOOLS.iter().find(|own| own.id == tool).unwrap();
    let mut setup = tool.usual_setup();
    let given = settings.iter().filter_map(|(name, own)| Some(((*own).to_owned(), job.settings.get(*name)?.clone())));
    setup.extend(given);
    bench.editor.apply_now(tool, setup).unwrap();
}

/// proves: GEA-173 GEA-174 GEA-176
#[test]
#[ignore = "needs oracle/setup"]
fn marked_lines_of_the_text_are_rounded_and_turned_around() {
    // Marked lines are neighbours of each other.
    let is_marked = |job: &Job| {
        let lines = job.lines.iter().flatten().collect::<Vec<_>>();
        lines.windows(2).all(|pair| pair[0] + 1 == *pair[1])
    };
    let names =
        [("coordinates", "coordinates"), ("matrices", "matrices"), ("axes", "axes"), ("adjacent", "neighbours")];
    for (theirs, tool, settings) in [("round", "round", &names[..]), ("winding", "flip", &[])] {
        compare(theirs, |bench, job| {
            if !is_marked(job) {
                return Vec::new();
            }
            apply_to_text(bench, job, tool, settings);
            job.differences(&bench.text(), 0.0)
        });
    }
}
