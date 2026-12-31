//! How long the usual actions take with the largest official part. Run with `--release -- --ignored --nocapture`.
#![allow(clippy::unwrap_used, clippy::print_stdout, reason = "a test may stop and tell")]

use std::sync::Arc;
use std::time::{Duration, Instant};

use decimal::Decimal;
use editor::{Aim, Combine, Editor, Shown, Stage, Step, Theme, Viewing, Zone};
use ldraw::{Change, Document, Place};
use mesh::{Matrix, Placement, Vector};
use tools::Selection;
use viewport::{Area, Camera, Covering, Frame, HitKind, Instance, Layer, Scene, Shot};

/// The quickest of some tries, as others may use the machine too.
fn best(name: &str, limit: Duration, mut work: impl FnMut()) {
    let time = (0..50).map(|_| {
        let start = Instant::now();
        work();
        start.elapsed()
    });
    let time = time.min().unwrap();
    println!("{name:40} {time:>12.2?}");
    assert!(time < limit, "{name} took {time:?}");
}

/// Curved parts, where every surface has a plane of its own, and parts where everything meets in one point.
#[test]
#[ignore = "only fast with --release"]
fn selecting_takes_no_time_in_unusual_parts() {
    use std::f64::consts::{PI, TAU};
    let quads = (0..170 * 168).map(|at| {
        let corner = |down: i32, around: i32| {
            let (down, around) =
                (PI * (f64::from(at / 168 + down) + 0.5) / 171.0, TAU * f64::from(at + around) / 168.0);
            let [x, y, z] = [down.sin() * around.cos(), down.cos(), down.sin() * around.sin()].map(|part| 100.0 * part);
            format!("{x:.3} {y:.3} {z:.3}")
        };
        format!("4 16 {} {} {} {}\n", corner(0, 0), corner(1, 0), corner(1, 1), corner(0, 1))
    });
    let fan = (0..28_499).map(|at| {
        let [from, to] = [at, at + 1].map(|at| TAU * f64::from(at) / 28_499.0);
        let corner = |angle: f64| format!("{:.4} {:.4} 0", 10_000.0 * angle.cos(), 10_000.0 * angle.sin());
        format!("3 16 0 0 0 {} {}\n", corner(from), corner(to))
    });
    let limit = Duration::from_millis(600);
    for (name, text) in [("sphere", quads.collect::<String>()), ("fan", fan.collect())] {
        let mut editor = Editor::new();
        editor.open("a.dat", None, Document::parse(&text));
        let lines: Vec<_> = editor.part().unwrap().document().lines().map(|line| line.id()).collect();
        for held in [1, 1_000, lines.len() / 2] {
            let selection = Selection::of_lines(lines[..held].iter().copied());
            for (id, setup) in [
                ("select-same-plane", &[][..]),
                ("select-alike", &[("same_direction", "true"), ("angle", "10")]),
                ("select-connected", &[]),
                ("select-connected", &[("stops_at_edges", "true")]),
                ("select-connected", &[("same_direction", "true"), ("angle", "10")]),
            ] {
                let setup = setup.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
                editor.select(selection.clone()).unwrap();
                let start = Instant::now();
                editor.run_with(&mut Viewing::default(), id, &setup).unwrap();
                let time = start.elapsed();
                println!("{name}, {held:5} selected, {id} {setup:?} {time:.2?}");
                assert!(time < limit);
            }
        }
    }
}

/// proves: GEA-009
#[test]
#[ignore = "needs oracle/setup"]
fn large_parts_answer_within_a_frame() {
    let job = oracle::jobs("flatten").into_iter().find(|job| job.name.starts_with("4510086c")).unwrap();
    let bytes = std::fs::read(&job.input).unwrap();
    best("read", Duration::from_millis(250), || drop(Document::read(&bytes)));
    let document = Document::read(&bytes);
    let mut editor = Editor::new();
    editor.set_palette(oracle::palette());
    let mut library = oracle::library();
    oracle::load(&mut library, &document);
    editor.update_library(|own| *own = library);
    editor.open("4510086c.dat", None, document);
    let mut viewing = Viewing::default();
    viewing.handling.takes_neighbours = true;
    best("paint all", Duration::from_millis(250), || {
        let mut stage = Stage::default();
        assert!(stage.refresh(&editor, &viewing).is_empty());
    });
    let mut limits = editor.limits;
    best("find all problems", Duration::from_millis(100), || {
        // Other limits, so that nothing is known from before.
        limits.warning += 0.001;
        editor.limits = limits;
        editor.issues();
    });
    println!("{} problems", editor.issues().len());
    let mut stage = Stage::default();
    stage.refresh(&editor, &viewing);
    let frame = Duration::from_millis(8);
    let quick = Duration::from_millis(1);
    let limit = Duration::from_millis(250);
    best("paint without a change", frame, || drop(stage.refresh(&editor, &viewing)));

    let mut at = 14_000;
    best("type a character, check and paint", frame, || {
        at += 1;
        let text = format!("{} ", editor.part().unwrap().document().line_at(at).unwrap().text());
        editor.write(&[(at..at + 1, vec![&text])], Step::New).unwrap();
        stage.refresh(&editor, &viewing);
        editor.issues();
    });
    best("add a line and paint", frame, || {
        editor.write(&[(at..at, vec!["2 24 0 0 0 1 1 1"])], Step::New).unwrap();
        stage.refresh(&editor, &viewing);
    });
    let (width, height) = (1000.0, 800.0);
    let frame_of_view = Frame {
        camera: stage.fitting(viewing.eye().camera, [width, height], &[]),
        area: Area { x: 0.0, y: 0.0, width, height },
    };
    let view = stage.view(frame_of_view, viewing.active, &viewing, &Theme::default());
    let points = [HitKind::Stroke(Layer::Point)];
    let [x, y] = [width / 2.0, height / 2.0];
    let hover = |scene: &Scene| scene.strokes_at(&view, [x, y], 8.0, &points, Covering::Every);
    best("point under the pointer, asked first", frame, || {
        let copy = |instance: &Instance| Instance { model: Arc::new((*instance.model).clone()), ..instance.clone() };
        assert!(!hover(&Scene { instances: stage.scene().instances.iter().map(copy).collect() }).is_empty());
    });
    best("point under the pointer", quick, || drop(hover(stage.scene())));
    best("point under the pointer, all of the part near it", frame, || {
        let far = Frame { camera: Camera { scale: 0.01, ..frame_of_view.camera }, ..frame_of_view };
        let far = stage.view(far, viewing.active, &viewing, &Theme::default());
        assert!(stage.scene().strokes_at(&far, [x, y], 8.0, &points, Covering::Every).len() > 10_000);
    });
    best("surface under the pointer", quick, || {
        std::hint::black_box(stage.scene().face_at(&view, x, y, Covering::Every));
    });
    for kind in [points[0], HitKind::Face] {
        best("all in a rectangle", frame, || {
            assert!(stage.scene().within(&view, [[0.0; 2], [width, height]], &[kind], Covering::Every).len() > 20_000);
        });
    }
    // Nothing takes long enough to need a way to cancel it.
    for (aim, zone) in [Aim::Points, Aim::Edges, Aim::Faces, Aim::Subparts]
        .into_iter()
        .flat_map(|aim| [Zone::At(x, y), Zone::Within([[0.0; 2], [width, height]])].map(|zone| (aim, zone)))
    {
        viewing.aim = aim;
        best(&format!("select {aim:?} by hand"), limit, || {
            let shown = Shown { eye: viewing.active, stage: &stage, view: view.clone() };
            let picked = shown.pick(&editor, &viewing, zone).unwrap();
            editor.select_by_hand(&viewing, picked, Combine::Replace).unwrap();
        });
    }
    for id in ["select-all", "select-inverse", "select-touching", "select-connected", "select-same-plane", "hide"] {
        best(id, limit, || {
            editor.run(&mut viewing, "select-next").unwrap();
            editor.run(&mut viewing, id).unwrap();
            editor.run(&mut viewing, "undo").unwrap();
        });
    }
    let point = editor.part().unwrap().document().lines().find_map(|line| match line.meaning() {
        ldraw::Meaning::Shape(shape) => Some(shape.points()[0]),
        _ => None,
    });
    editor.select(Selection::of_points(point)).unwrap();
    best("change a point in all lines", frame, || {
        editor.tie_point(point).unwrap();
    });
    editor.select(Selection::of_points(point)).unwrap();
    best("grab a point", frame, || editor.grab(&viewing).unwrap());
    let mut moved = 0;
    best("drag a point, check and paint", frame, || {
        moved += 1;
        editor.drag(&Placement::at(Vector([Decimal::new(moved, 1), Decimal::ZERO, Decimal::ZERO]))).unwrap();
        editor.issues();
        stage.refresh(&editor, &viewing);
    });
    editor.release();
    best("undo and paint", frame, || {
        editor.run(&mut Viewing::default(), "undo").unwrap();
        stage.refresh(&editor, &viewing);
    });

    editor.run(&mut Viewing::default(), "select-all").unwrap();
    best("grab everything", Duration::from_millis(100), || editor.grab(&viewing).unwrap());
    let quarter = Matrix::rotation(Vector::AXES[2], 11.25).to();
    for (name, matrix) in [("move everything", Matrix::IDENTITY), ("turn everything", quarter)] {
        best(name, frame, || {
            moved += 1;
            let offset = Vector([Decimal::new(moved, 1), Decimal::ZERO, Decimal::ZERO]);
            editor.drag(&Placement { matrix, offset }).unwrap();
            editor.issues();
        });
        best(&format!("paint while it does: {name}"), Duration::from_millis(3), || {
            drop(stage.refresh(&editor, &viewing))
        });
    }
    let turned = editor.part().unwrap().document().clone();
    editor.put_back();
    let document = editor.part().unwrap().document();
    for (name, document) in [("write every shape", document), ("write every turned shape", &turned)] {
        let shapes: Vec<_> = document.lines().filter_map(|line| line.meaning().shape()).collect();
        best(name, Duration::from_millis(30), || {
            assert!(shapes.iter().map(|shape| shape.to_string().len()).sum::<usize>() > 1_000_000);
        });
    }
    let ids: Vec<_> = document.lines().map(|line| line.id()).collect();
    let insertion = [Change::Insert(Place::Start, vec![String::new()])].into_iter().collect();
    best("find a line after one was added", quick, || {
        assert_eq!(document.apply(&insertion).unwrap().document.position(ids[at]), Some(at + 1));
    });
    best("find every line", quick, || assert!(ids.iter().all(|id| document.position(*id).is_some())));
}

#[test]
#[ignore = "needs oracle/setup"]
fn large_parts_are_drawn_within_a_frame() {
    let mut renderer = pollster::block_on(viewport::Renderer::new()).unwrap();
    let mut editor = Editor::new();
    editor.set_palette(oracle::palette());
    let mut library = oracle::library();
    for (name, colour) in [("solid", 1), ("glass", 33)] {
        let document = Document::read(format!("1 {colour} 0 0 0 1 0 0 0 1 0 0 0 1 4510086c.dat").as_bytes());
        oracle::load(&mut library, &document);
        editor.update_library(|own| *own = library.clone());
        editor.open(name, None, document);
        let viewing = Viewing::default();
        let mut stage = Stage::default();
        assert!(stage.refresh(&editor, &viewing).is_empty());
        let (width, height) = (1440.0, 900.0);
        let camera = stage.fitting(viewing.eye().camera, [width, height], &[]);
        let frame = Frame { camera, area: Area { x: 0.0, y: 0.0, width, height } };
        let view = stage.view(frame, viewing.active, &viewing, &Theme::default());
        best(&format!("draw in {name}"), Duration::from_millis(16), || {
            pollster::block_on(renderer.picture([1440, 900], &[Shot { scene: stage.scene(), view: &view }])).unwrap();
        });
    }
}

/// Taking hold and letting go draw everything anew once. Every step between them only sends where it is.
#[test]
#[ignore = "needs oracle/setup"]
fn large_parts_are_drawn_quickly_while_they_move() {
    let mut renderer = pollster::block_on(viewport::Renderer::new()).unwrap();
    let mut library = oracle::library();
    let job = oracle::jobs("flatten").into_iter().find(|job| job.name.starts_with("4510086c")).unwrap();
    let part = Document::read(&std::fs::read(&job.input).unwrap());
    oracle::load(&mut library, &part);
    let mut editor = Editor::new();
    editor.update_library(|own| *own = library);
    editor.open("4510086c.dat", None, part);
    let viewing = Viewing::default();
    editor.run(&mut Viewing::default(), "select-all").unwrap();
    let mut stage = Stage::default();
    let (width, height) = (1440.0, 900.0);
    let mut draw = |name: &str, editor: &Editor| {
        let start = Instant::now();
        stage.refresh(editor, &viewing);
        let painted = start.elapsed();
        let camera = stage.fitting(viewing.eye().camera, [width, height], &[]);
        let frame = Frame { camera, area: Area { x: 0.0, y: 0.0, width, height } };
        let view = stage.view(frame, viewing.active, &viewing, &Theme::default());
        let start = Instant::now();
        pollster::block_on(renderer.picture([1440, 900], &[Shot { scene: stage.scene(), view: &view }])).unwrap();
        println!("{name:40} paint {painted:>8.2?} draw {:>8.2?}", start.elapsed());
    };
    draw("selected", &editor);
    draw("again", &editor);
    for at in 0..3 {
        editor.grab(&viewing).unwrap();
        for step in 1..4 {
            editor
                .drag(&Placement::at(Vector([Decimal::new(at * 3 + step, 1), Decimal::ZERO, Decimal::ZERO])))
                .unwrap();
            draw("step", &editor);
        }
        editor.release();
        draw("let go", &editor);
    }
}
