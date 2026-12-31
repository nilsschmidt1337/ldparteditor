//! Draws small scenes and looks at the pixels. Needs a graphics chip, or a program that stands in for one.
#![allow(clippy::unwrap_used, reason = "a test may stop")]

use std::sync::{Arc, LazyLock, Mutex};

use mesh::{Matrix, Placement, Vector};
use viewport::{
    Area, Camera, Covering, Decal, Face, FaceMode, Finish, Frame, Grain, HitKind, Image, Ink, Instance, Layer, Look,
    Mark, Model, Occasion, Pattern, Picture, Projection, Renderer, Scene, Shadow, Shot, Side, Stroke, StrokeColour,
    StrokeRule, StrokeStyle, Tag, View,
};

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const NOTHING: [u8; 4] = [0; 4];

fn look() -> Look {
    let [front, back, unknown, held] = [[0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 1.0, 0.0]];
    Look {
        faces: FaceMode::Own,
        lit: false,
        smooth: false,
        strokes: Vec::new(),
        front,
        back,
        unknown,
        held,
        preview: held,
        lights: [[1.0; 3]; 3],
        bends: [1.0, 3.0],
        seen_from: Vec::new(),
        backdrops: true,
        patterns: Vec::new(),
        stereo: false,
        density: 1.0,
    }
}

fn view(camera: Camera, look: Look) -> View {
    let area = Area { x: 0.0, y: 0.0, width: 100.0, height: 80.0 };
    View { frame: Frame { camera, area }, look, own: Vec::new() }
}

/// A square around a point, with its front towards the viewer in front.
fn square(middle: [f32; 3], half: f32, colour: [u8; 4], tag: u64) -> Face {
    let [x, y, z] = middle;
    let corner = |right: f32, down: f32| Vector([x + right * half, y + down * half, z]);
    // Down is positive, so this order goes counter-clockwise for the viewer.
    let corners = [corner(-1.0, -1.0), corner(-1.0, 1.0), corner(1.0, 1.0), corner(1.0, -1.0)];
    let side = Side::Known { clipped: true };
    Face {
        corners,
        normals: None,
        bulges: [0.0; 4],
        ink: Ink::Fixed(colour),
        finish: Finish::Plain,
        side,
        mark: Mark::None,
        tag: Tag(tag),
    }
}

fn line(from: [f32; 3], to: [f32; 3]) -> Stroke {
    Stroke { ends: [Vector(from), Vector(to)], controls: None, ink: Ink::Edge, tag: Tag(0) }
}

fn style(layer: Layer, width: f32) -> StrokeStyle {
    StrokeStyle { layer, width, colour: StrokeColour::Own, rule: StrokeRule::Always, covered: 0.0, is_outline: false }
}

fn scene(faces: Vec<Face>, strokes: Vec<(Layer, Stroke)>) -> Scene {
    let mut model = Model { faces, ..Model::default() };
    strokes.into_iter().for_each(|(layer, stroke)| model.draw(layer, stroke));
    Scene { instances: vec![Instance::plain(Arc::new(model), RED, BLUE)] }
}

/// One for all: some drivers hang when a program opens the graphics chip several times at once.
static RENDERER: LazyLock<Mutex<Renderer>> = LazyLock::new(|| Mutex::new(pollster::block_on(Renderer::new()).unwrap()));

fn drawn(scene: &Scene, view: &View) -> Picture {
    all_drawn([100, 80], &[Shot { scene, view }]).unwrap()
}

fn all_drawn(size: [u32; 2], shots: &[Shot<'_>]) -> Option<Picture> {
    let mut renderer = RENDERER.lock().unwrap_or_else(|failed| failed.into_inner());
    pollster::block_on(renderer.picture(size, shots))
}

fn pixel(picture: &Picture, x: u32, y: u32) -> [u8; 4] {
    let at = ((y * picture.width + x) * 4) as usize;
    picture.pixels[at..at + 4].try_into().unwrap()
}

#[test]
fn nearer_surfaces_cover_farther_ones_where_they_are() {
    let scene = scene(vec![square([10.0, 5.0, -3.0], 10.0, GREEN, 1), square([0.0, 0.0, 3.0], 20.0, RED, 2)], vec![]);
    let picture = drawn(&scene, &view(Camera::FRONT, look()));
    assert_eq!(pixel(&picture, 60, 45), GREEN, "right and below the middle");
    assert_eq!(pixel(&picture, 35, 25), RED);
    assert_eq!(pixel(&picture, 5, 5), NOTHING);
    let from_behind = drawn(&scene, &view(Camera::turned(180.0, 0.0), look()));
    assert_eq!(pixel(&from_behind, 40, 45), RED, "from behind the other one is nearer");
}

#[test]
fn pointing_finds_what_the_picture_shows() {
    let tags = [RED, GREEN, BLUE, [255, 255, 0, 255], [0, 255, 255, 255]];
    // Squares through each other, turned and stretched.
    let instances = (0u8..40).map(|at| {
        let near = |step: usize| (usize::from(at) * step % 41) as f64 - 20.0;
        let turn = Matrix::rotation(Vector([1.0, near(7), near(5)]), near(11) * 8.0);
        let placement = Placement { matrix: turn, offset: Vector([near(13), near(17), near(19)]) };
        let colour = usize::from(at) % tags.len();
        let model = Model { faces: vec![square([0.0; 3], 9.0, tags[colour], colour as u64)], ..Model::default() };
        Instance { placement: placement.to(), ..Instance::plain(Arc::new(model), RED, BLUE) }
    });
    let scene = Scene { instances: instances.collect() };
    // The same squares in one model, where a tree finds them.
    let faces = scene.instances.iter().flat_map(|instance| {
        let placed = |face: &Face| Face { corners: face.corners.map(|corner| instance.placement * corner), ..*face };
        instance.model.faces.iter().map(placed)
    });
    let one = Instance::plain(Arc::new(Model { faces: faces.collect(), ..Model::default() }), RED, BLUE);
    let together = Scene { instances: vec![one] };
    let view = view(Camera { scale: 1.3, ..Camera::turned(30.0, 25.0) }, look());
    let picture = drawn(&scene, &view);
    let (mut same, mut covered) = (0, 0);
    for (x, y) in (0..100).flat_map(|x| (0..80).map(move |y| (x, y))) {
        let at = |scene: &Scene| scene.face_at(&view, f64::from(x) + 0.5, f64::from(y) + 0.5, Covering::Every);
        let hit = at(&scene);
        assert_eq!(hit.map(|hit| hit.tag), at(&together).map(|hit| hit.tag));
        let shown = hit.map_or(NOTHING, |hit| tags[hit.tag.0 as usize]);
        covered += u32::from(shown != NOTHING);
        same += u32::from(shown == pixel(&picture, x, y));
    }
    assert!(covered > 2000, "{covered} pixels show something");
    // Only pixels on a border are a mixture.
    assert!(same > 8000 * 85 / 100, "{same} of 8000 pixels agree");
}

#[test]
fn backs_are_shown_as_the_mode_says() {
    let scene = scene(vec![square([0.0; 3], 20.0, [9, 9, 9, 255], 1)], vec![]);
    let shown = |turn: f64, faces: FaceMode, inverted: bool| {
        let mut scene = scene.clone();
        scene.instances[0].inverted = inverted;
        let view = view(Camera::turned(turn, 0.0), Look { faces, ..look() });
        let picked = scene.face_at(&view, 50.0, 40.0, Covering::Every).is_some();
        let colour = pixel(&drawn(&scene, &view), 50, 40);
        assert_eq!(picked, colour != NOTHING, "pointing and drawing agree");
        colour
    };
    assert_eq!(shown(0.0, FaceMode::Sides, false), GREEN);
    assert_eq!(shown(180.0, FaceMode::Sides, false), RED);
    assert_eq!(shown(0.0, FaceMode::Sides, true), RED);
    assert_eq!(shown(180.0, FaceMode::MarkedBack, false), RED);
    assert_eq!(shown(0.0, FaceMode::MarkedBack, false), [9, 9, 9, 255]);
    assert_eq!(shown(0.0, FaceMode::FrontOnly, false), [9, 9, 9, 255]);
    assert_eq!(shown(180.0, FaceMode::FrontOnly, false), NOTHING);
    assert_eq!(shown(180.0, FaceMode::FrontOnly, true), [9, 9, 9, 255]);
}

#[test]
fn a_mirrored_use_shows_its_front_if_it_says_so() {
    let mut scene = scene(vec![square([0.0; 3], 20.0, RED, 1)], vec![]);
    // A mirror from front to back leaves the corners where they are, but its surface now faces away.
    scene.instances[0].placement.matrix.0[2] = Vector([0.0, 0.0, -1.0]);
    let sides = view(Camera::FRONT, Look { faces: FaceMode::Sides, ..look() });
    assert_eq!(pixel(&drawn(&scene, &sides), 50, 40), GREEN, "corners still go counter-clockwise");
    scene.instances[0].inverted = true;
    assert_eq!(pixel(&drawn(&scene, &sides), 50, 40), RED);
}

#[test]
fn lines_have_their_width_whatever_the_scale() {
    let scene = scene(vec![], vec![(Layer::Edge, line([-10.0, 0.0, 0.0], [10.0, 0.0, 0.0]))]);
    for scale in [1.0, 3.0] {
        let look = Look { strokes: vec![style(Layer::Edge, 4.0)], ..look() };
        let picture = drawn(&scene, &view(Camera { scale, ..Camera::FRONT }, look));
        let rows = (0..80).filter(|y| pixel(&picture, 50, *y) == BLUE).count();
        assert_eq!(rows, 4, "at scale {scale}");
    }
}

#[test]
fn conditional_lines_are_seen_and_found_while_their_controls_are_on_one_side() {
    let with = |controls: [[f32; 3]; 2]| {
        let stroke = Stroke { controls: Some(controls.map(Vector)), ..line([-10.0, 0.0, 0.0], [10.0, 0.0, 0.0]) };
        let rule = StrokeRule::Controls;
        let look = Look { strokes: vec![StrokeStyle { rule, ..style(Layer::Conditional, 4.0) }], ..look() };
        let (scene, view) = (scene(vec![], vec![(Layer::Conditional, stroke)]), view(Camera::FRONT, look));
        let kinds = [HitKind::Stroke(Layer::Conditional)];
        let is_found = !scene.strokes_at(&view, [50.0, 40.0], 3.0, &kinds, Covering::Nothing).is_empty();
        assert_eq!(is_found, pixel(&drawn(&scene, &view), 50, 40) == BLUE, "{controls:?}");
        is_found
    };
    assert!(with([[-5.0, 5.0, 0.0], [5.0, 5.0, 0.0]]));
    assert!(!with([[-5.0, 5.0, 0.0], [5.0, -5.0, 0.0]]));
    // One surface is seen from its edge.
    assert!(with([[-5.0, 5.0, 0.0], [5.0, 0.0, 5.0]]));
    // Both are: folded back, and as one flat surface.
    assert!(with([[-5.0, 0.0, 5.0], [5.0, 0.0, 7.0]]));
    assert!(!with([[-5.0, 0.0, 5.0], [5.0, 0.0, -5.0]]));
}

#[test]
fn surfaces_hide_lines_behind_them_but_not_on_them() {
    let on = line([-30.0, 0.0, 0.0], [30.0, 0.0, 0.0]);
    let behind = line([-30.0, 10.0, 9.0], [30.0, 10.0, 9.0]);
    let scene = scene(vec![square([0.0; 3], 20.0, RED, 1)], vec![(Layer::Edge, on), (Layer::Edge, behind)]);
    let mut shown = view(Camera::FRONT, Look { strokes: vec![style(Layer::Edge, 4.0)], ..look() });
    let picture = drawn(&scene, &shown);
    assert_eq!(pixel(&picture, 50, 40), BLUE);
    assert_eq!(pixel(&picture, 50, 50), RED);
    assert_eq!(pixel(&picture, 25, 50), BLUE);
    let hits =
        |y: f64, covering| scene.strokes_at(&shown, [50.0, y], 3.0, &[HitKind::Stroke(Layer::Edge)], covering).len();
    let found = [hits(40.0, Covering::Every), hits(50.0, Covering::Every), hits(50.0, Covering::Nothing)];
    assert_eq!(found, [1, 0, 1]);
    shown.look.faces = FaceMode::Hidden;
    assert_eq!(pixel(&drawn(&scene, &shown), 50, 50), BLUE);
}

fn is_near(a: [u8; 4], b: [u8; 4]) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 3)
}

/// proves: RND-015
#[test]
fn a_line_on_a_surface_is_never_cut_however_steep_that_is() {
    // The foot of a stud: a tube of 48 flat pieces on a plate, and the circle where they meet.
    let at = |step: i32, y: f32| {
        let (sin, cos) = (step as f32 * std::f32::consts::TAU / 48.0).sin_cos();
        Vector([cos * 12.0, y, sin * 12.0])
    };
    let mut model = Model::default();
    for step in 0..48 {
        let corners = [at(step, 0.0), at(step + 1, 0.0), at(step + 1, -8.0), at(step, -8.0)];
        model.faces.push(Face { corners, ..square([0.0; 3], 1.0, RED, 1) });
        let ends = [at(step, 0.0), at(step + 1, 0.0)];
        model.draw(Layer::Edge, Stroke { ends, ..line([0.0; 3], [0.0; 3]) });
    }
    let plate = [[-30.0, -30.0], [30.0, -30.0], [30.0, 30.0], [-30.0, 30.0]].map(|[x, z]| Vector([x, 0.0, z]));
    model.faces.push(Face { corners: plate, ..square([0.0; 3], 1.0, GREEN, 2) });
    let scene = Scene { instances: vec![Instance::plain(Arc::new(model), RED, BLUE)] };
    for pitch in [3.0, 12.0, 25.0, 50.0, 80.0] {
        let camera = Camera { scale: 3.0, ..Camera::turned(17.0, pitch) };
        let shown = view(camera, Look { strokes: vec![style(Layer::Edge, 2.0)], ..look() });
        let picture = drawn(&scene, &shown);
        let (mut front, mut back) = (0, 0);
        for step in 0..480 {
            let angle = f64::from(step).to_radians() * 0.75;
            // Along the straight pieces between the corners of the circle.
            let part = f64::from(step % 10) / 10.0;
            let middle = at(step / 10, 0.0).real().toward(at(step / 10 + 1, 0.0).real(), part);
            let [x, y, _] = shown.frame.project(middle).0;
            let seen = pixel(&picture, x as u32, y as u32);
            let facing = Vector([angle.cos(), 0.0, angle.sin()]).dot(shown.frame.away());
            let level = pitch.to_radians().cos();
            if facing < -0.2 * level {
                front += 1;
                assert!(seen[2] > 100, "a gap at step {step}, pitch {pitch}: {seen:?}");
            } else if facing > 0.5 * level && pitch < 20.0 {
                back += 1;
                assert!(seen[2] < 60, "the tube hides its back at step {step}, pitch {pitch}");
            }
        }
        assert!(front > 150 && (back > 100 || pitch >= 20.0), "{front} in front, {back} behind");
    }
}

/// proves: RND-007
#[test]
fn transparent_surfaces_are_right_in_every_order_and_through_each_other() {
    let glass = |tag: usize, turn: f64, z: f64| {
        let colour = [[255, 0, 0, 128], [0, 255, 0, 128], [0, 0, 255, 128]][tag];
        let model = Model { faces: vec![square([0.0; 3], 30.0, colour, 1)], ..Model::default() };
        let placement =
            Placement { matrix: Matrix::rotation(Vector([0.0, 1.0, 0.0]), turn), offset: Vector([0.0, 0.0, z]) };
        Instance { placement: placement.to(), ..Instance::plain(Arc::new(model), RED, BLUE) }
    };
    // Two go through each other along the middle, a third is behind them.
    let instances = [glass(0, 40.0, 0.0), glass(1, -40.0, 0.0), glass(2, 0.0, 40.0)];
    let over = |colours: &[[u8; 3]]| {
        let half = |under: [f64; 4], colour: &[u8; 3]| {
            let [r, g, b] = colour.map(|part| f64::from(part) * 128.0 / 255.0);
            let left = 1.0 - 128.0 / 255.0;
            [r + under[0] * left, g + under[1] * left, b + under[2] * left, 128.0 + under[3] * left]
        };
        colours.iter().rev().fold([0.0; 4], half).map(|part| part.round() as u8)
    };
    let (red, green, blue) = ([255, 0, 0], [0, 255, 0], [0, 0, 255]);
    let order = [[0, 1, 2], [2, 1, 0], [1, 2, 0]];
    for order in order {
        let scene = Scene { instances: order.map(|at: usize| instances[at].clone()).into() };
        let picture = drawn(&scene, &view(Camera::FRONT, look()));
        let [left, right] = [pixel(&picture, 40, 40), pixel(&picture, 60, 40)];
        let expected = [over(&[red, green, blue]), over(&[green, red, blue])];
        assert!(
            is_near(left, expected[0]) && is_near(right, expected[1])
                || is_near(left, expected[1]) && is_near(right, expected[0]),
            "{left:?} {right:?} are not {expected:?}"
        );
        assert_ne!(left, right, "another one is in front on each side");
    }
}

/// proves: RND-007
#[test]
fn lines_are_seen_through_glass_and_between_its_layers() {
    let glass = |z: f32| square([0.0, 0.0, z], 30.0, [255, 0, 0, 128], 1);
    let line_at = |y: f32, z: f32| (Layer::Edge, line([-30.0, y, z], [30.0, y, z]));
    let solid = square([0.0, 0.0, 30.0], 30.0, [0, 255, 0, 255], 2);
    let lines =
        vec![line_at(-20.0, -5.0), line_at(-10.0, 0.0), line_at(0.0, 5.0), line_at(10.0, 20.0), line_at(20.0, 40.0)];
    let scene = scene(vec![glass(0.0), glass(10.0), solid], lines);
    let picture = drawn(&scene, &view(Camera::FRONT, Look { strokes: vec![style(Layer::Edge, 3.0)], ..look() }));
    let at = |y: u32| pixel(&picture, 50, y);
    assert_eq!([at(20), at(30)], [BLUE, BLUE], "in front of the glass and on it");
    assert!(is_near(at(40), [128, 0, 127, 255]), "behind one pane: {:?}", at(40));
    assert!(is_near(at(50), [191, 0, 64, 255]), "behind two: {:?}", at(50));
    assert!(is_near(at(60), at(65)), "a solid surface hides it: {:?}", at(60));
    assert!(is_near(at(65), [191, 64, 0, 255]), "{:?}", at(65));
}

/// proves: RND-002 RND-003
#[test]
fn random_colours_belong_to_shapes_or_to_what_they_come_with() {
    let file = Arc::new(Model {
        faces: vec![
            square([-10.0, 0.0, 0.0], 9.0, [1, 2, 3, 255], 0),
            square([10.0, 0.0, 0.0], 9.0, [1, 2, 3, 128], 1),
        ],
        ..Model::default()
    });
    let used = |tag: u64, y: f32| Instance {
        placement: Placement::at(Vector([0.0, y, 0.0])),
        tag: Some(Tag(tag)),
        ..Instance::plain(Arc::clone(&file), RED, BLUE)
    };
    let own = scene(vec![square([-30.0, 0.0, 0.0], 9.0, GREEN, 7), square([30.0, 0.0, 0.0], 9.0, GREEN, 8)], vec![]);
    let mut all = Scene { instances: vec![used(3, -20.0), used(4, 20.0)] };
    all.instances.extend(own.instances);
    let shown = |faces: FaceMode, scene: &Scene| {
        let picture = drawn(scene, &view(Camera::FRONT, Look { faces, ..look() }));
        [(40, 20), (60, 20), (40, 60), (60, 60), (20, 40), (80, 40)].map(|(x, y)| pixel(&picture, x, y))
    };
    let shapes = shown(FaceMode::RandomShapes, &all);
    let solid = [shapes[0], shapes[2], shapes[4], shapes[5]];
    for (at, colour) in solid.iter().enumerate() {
        assert!(solid[..at].iter().all(|other| !is_near(*colour, *other)), "{solid:?}");
    }
    assert_eq!([shapes[1][3], shapes[3][3]], [128, 128], "opacity stays");
    all.instances.reverse();
    assert_eq!(shown(FaceMode::RandomShapes, &all), shapes, "the order of drawing doesn't matter");

    let used = shown(FaceMode::RandomInstances, &all);
    let half = |colour: [u8; 4]| colour.map(|part| (u32::from(part) * 128 / 255) as u8);
    assert!(is_near(half(used[0]), used[1]) && is_near(half(used[2]), used[3]), "a file has one colour: {used:?}");
    assert!(!is_near(used[0], used[2]) && !is_near(used[4], used[5]), "{used:?}");
}

/// proves: RND-009
#[test]
fn bent_surfaces_get_warmer_with_their_angle() {
    let bent = |degrees: f64| {
        // Turning the last corner around the diagonal of a square bends it by exactly this angle.
        let mut face = square([0.0; 3], 20.0, [9, 9, 9, 128], 1);
        let [a, _, c, d] = face.corners.map(Vector::real);
        let turn = Placement { matrix: Matrix::rotation(c - a, degrees), offset: Vector::ZERO }.around(a);
        face.corners[3] = (turn * d).to();
        let mean = face.bend();
        let look = Look { faces: FaceMode::Flatness, ..look() };
        (f64::from(mean), pixel(&drawn(&scene(vec![face], vec![]), &view(Camera::FRONT, look)), 45, 45))
    };
    let opaque = |[r, g, b]: [f64; 3]| [r, g, b, 1.0].map(|part| (part * 128.0).round() as u8);
    for degrees in [0.0, 0.9, 1.2, 2.0, 2.9, 3.1, 40.0] {
        let (angle, shown) = bent(degrees);
        assert!((angle - degrees).abs() < 0.01, "{degrees} is measured as {angle}");
        // The formula of GData4.java:1339-1350 with its usual limits.
        let heat = match angle {
            angle if angle >= 3.0 => 1.0,
            angle if angle < 1.0 => 0.0,
            angle => ((angle - 1.0) / 2.0 / 2.7 + 0.5).min(1.0),
        };
        let expected =
            if heat < 0.5 { [0.0, heat * 2.0, 1.0 - heat * 2.0] } else { [heat * 2.0 - 1.0, 2.0 - heat * 2.0, 0.0] };
        assert!(is_near(shown, opaque(expected)), "{degrees}: {shown:?} is not {:?}", opaque(expected));
    }
}

/// proves: RND-008 RND-012
#[test]
fn conditional_lines_remember_from_where_they_were_seen() {
    // Seen from the front only if both controls are on one side of it there, and so on.
    let stroke = |controls: [[f32; 3]; 2]| Stroke {
        controls: Some(controls.map(Vector)),
        ..line([0.0, -20.0, 0.0], [0.0, 20.0, 0.0])
    };
    let colours = [[1.0, 1.0, 1.0], [1.0, 0.0, 1.0], [1.0, 0.5, 0.0]];
    let shown = |controls, seen_from: Vec<Vector<f32>>| {
        let colour = StrokeColour::Memory(colours);
        let strokes = vec![StrokeStyle { colour, ..style(Layer::Conditional, 4.0) }];
        let view = view(Camera::FRONT, Look { strokes, seen_from, ..look() });
        pixel(&drawn(&scene(vec![], vec![(Layer::Conditional, stroke(controls))]), &view), 50, 40)
    };
    let now = [[5.0, 0.0, 9.0], [5.0, 0.0, -9.0]];
    let from_the_side = [[5.0, 0.0, 9.0], [-5.0, 0.0, 9.0]];
    let side = vec![Vector([0.0, 0.0, 1.0]), Vector([1.0, 0.0, 0.0])];
    assert_eq!(shown(now, vec![]), [255; 4]);
    assert!(is_near(shown(from_the_side, vec![]), [255, 128, 0, 255]), "never");
    assert!(is_near(shown(from_the_side, side[..1].to_vec()), [255, 128, 0, 255]), "not from there either");
    assert_eq!(shown(from_the_side, side), [255, 0, 255, 255], "earlier");
}

/// proves: RND-029
#[test]
fn covered_points_are_paler_and_others_disappear() {
    let dot = |x: f32, z: f32| (Layer::Point, line([x, 0.0, z], [x, 0.0, z]));
    let scene = scene(vec![square([0.0; 3], 20.0, [0, 0, 0, 255], 1)], vec![dot(-10.0, -9.0), dot(10.0, 9.0)]);
    let shown = |covered: f32| {
        let look = Look { strokes: vec![StrokeStyle { covered, ..style(Layer::Point, 6.0) }], ..look() };
        let picture = drawn(&scene, &view(Camera::FRONT, look));
        [pixel(&picture, 40, 40), pixel(&picture, 60, 40)]
    };
    assert_eq!(shown(0.0), [BLUE, [0, 0, 0, 255]]);
    let half = shown(0.5);
    assert!(half[0] == BLUE && is_near(half[1], [0, 0, 128, 255]), "{half:?}");
    assert_eq!(shown(1.0), [BLUE, BLUE]);
}

#[test]
fn lines_are_as_wide_from_every_side() {
    // The back and one side of a long box, with so many lines at its bottom that all of them get thinner.
    let around = |y: f32| {
        let corners = [[-40.0, y, 10.0], [-40.0, y, -10.0], [40.0, y, -10.0]];
        [0, 1].map(|at| (Layer::Edge, line(corners[at], corners[at + 1])))
    };
    let lines = around(-10.0).into_iter().chain((0..3).flat_map(|_| around(10.0)));
    let scene = scene(vec![], lines.collect());
    // How wide the line at the top is in the middle of the picture.
    let width = |yaw: f64| {
        let look = Look { strokes: vec![style(Layer::Edge, 4.0)], ..look() };
        let picture = drawn(&scene, &view(Camera::turned(yaw, 0.0), look));
        (0..40).map(|y| f64::from(pixel(&picture, 50, y)[2])).sum::<f64>() / 255.0
    };
    let [front, side] = [0.0, 90.0].map(width);
    assert!((0.5..3.0).contains(&front), "they are thinner: {front}");
    assert!((front - side).abs() < 0.1, "{front} from the front, {side} from the side");
}

/// proves: RND-020
#[test]
fn many_lines_get_thinner_when_there_is_little_room() {
    let lines = (-20..=20).map(|at| (Layer::Edge, line([-20.0, at as f32, 0.0], [20.0, at as f32, 0.0])));
    let scene = scene(vec![square([0.0, 0.0, 1.0], 20.0, RED, 1)], lines.collect());
    let shown = |scale: f64| {
        let look = Look { strokes: vec![style(Layer::Edge, 3.0)], ..look() };
        let picture = drawn(&scene, &view(Camera { scale, ..Camera::FRONT }, look));
        let blue: u32 = (0..80).map(|y| u32::from(pixel(&picture, 50, y)[2])).sum();
        f64::from(blue) / 255.0 / (40.0 * scale).min(80.0)
    };
    assert!(shown(0.8) < 0.3, "far away the surface stays visible: {}", shown(0.8));
    assert!((shown(20.0) - 3.0 / 20.0).abs() < 0.03, "nearby they are as wide as wanted: {}", shown(20.0));
}

/// proves: RND-034
#[test]
fn a_grid_lies_behind_everything_and_a_floor_has_a_shadow_and_fades() {
    let sheet = Pattern {
        origin: Vector::ZERO,
        axes: [Vector([1.0, 0.0, 0.0]), Vector([0.0, 1.0, 0.0])],
        step: 10.0,
        strong: 2,
        circles: 0.0,
        colour: [0.0, 0.0, 1.0, 1.0],
        fade: None,
        shadow: None,
        is_before: false,
    };
    let scene = scene(vec![square([0.0, 0.0, 9.0], 5.0, RED, 1)], vec![]);
    let shown = |camera: Camera, sheet: Pattern| {
        // The middle of a pixel and not its border.
        let camera = Camera { centre: Vector([-0.5, -0.5, 0.0]), ..camera };
        drawn(&scene, &view(camera, Look { patterns: vec![sheet], ..look() }))
    };
    let picture = shown(Camera::FRONT, sheet);
    let row: Vec<u32> = (0..100).filter(|x| pixel(&picture, *x, 25) == BLUE).collect();
    let places = (0..100).filter(|x| x % 10 == 0).collect::<Vec<_>>();
    assert!(places.iter().all(|x| row.contains(x)), "a line every 10 units: {row:?}");
    assert!(pixel(&picture, 21, 25)[3] == 0 && pixel(&picture, 31, 25)[3] > 100, "every second one is wider");
    assert_eq!(pixel(&picture, 50, 40), RED, "the surface covers it");
    let before = shown(Camera::FRONT, Pattern { is_before: true, ..sheet });
    assert_eq!(pixel(&before, 50, 40), BLUE);

    // Seen from above, as a floor.
    let shadow = Some(Shadow { range: [[-15.0, 15.0], [-15.0, 15.0]], softness: 6.0, strength: 0.6 });
    let axes = [Vector([1.0, 0.0, 0.0]), Vector([0.0, 0.0, 1.0])];
    let floor = Pattern { axes, circles: 3.0, strong: 0, fade: Some(40.0), shadow, ..sheet };
    let picture = shown(Camera::turned(0.0, 90.0), floor);
    let circle = [(58, 45), (52, 45), (55, 42), (55, 45)].map(|(x, y)| pixel(&picture, x, y)[2]);
    assert!(circle[..3].iter().all(|blue| *blue > 90) && circle[3] == 0, "circles between the lines: {circle:?}");
    let dark = |x: u32| pixel(&picture, x, 36)[3];
    assert!(dark(54) > 140 && dark(68) < dark(63) && dark(85) < 8, "{} {} {}", dark(54), dark(63), dark(68));
    assert_eq!(pixel(&picture, 90, 40), NOTHING, "it fades away");
}

/// proves: RND-042
#[test]
fn glasses_get_one_picture_for_each_eye() {
    let grey = [128, 128, 128, 255];
    let scene =
        scene(vec![square([0.0, 0.0, -300.0], 5.0, grey, 1), square([0.0, 0.0, 0.0], 30.0, [0, 0, 0, 255], 1)], vec![]);
    let picture = drawn(&scene, &view(Camera::FRONT, Look { stereo: true, ..look() }));
    let row = |part: usize| (0..100).filter(|x| pixel(&picture, *x, 40)[part] > 100).collect::<Vec<_>>();
    let [red, green, blue] = [row(0), row(1), row(2)];
    assert_eq!(green, blue);
    assert!((9..=11).contains(&red.len()) && (9..=11).contains(&green.len()), "{red:?} {green:?}");
    assert!(red[0].abs_diff(green[0]) == 13, "what is near is far apart: {} and {}", red[0], green[0]);
    let border = |part: usize| (0..100).filter(|x| pixel(&picture, *x, 15)[part] > 0).count();
    assert_eq!([border(0), border(3)], [0, 60], "at the middle both see the same");
}

/// proves: RND-007 FMT-101 RND-097 RND-098 RND-099
#[test]
fn every_finish_looks_different() {
    let grain = Grain { colour: [255, 255, 255], fraction: 0.4, smallest: 1.0, largest: 3.0 };
    let finishes = [
        Finish::Plain,
        Finish::Chrome,
        Finish::Pearl,
        Finish::Rubber,
        Finish::Matte,
        Finish::Metal,
        Finish::Glitter(grain),
        Finish::Speckle(grain),
    ];
    let shown = |finish: Finish, faces: FaceMode, pitch: f64| {
        let scene = scene(vec![Face { finish, ..square([0.0; 3], 20.0, [40, 80, 160, 255], 1) }], vec![]);
        let camera = Camera { scale: 2.0, ..Camera::turned(20.0, pitch) };
        let picture = drawn(&scene, &view(camera, Look { faces, lit: true, ..look() }));
        let square = (30..70).flat_map(|x| (25..55).map(move |y| (x, y)));
        square.map(|(x, y)| pixel(&picture, x, y)).collect::<Vec<_>>()
    };
    let mean = |pixels: &[[u8; 4]]| {
        [0, 1, 2].map(|part| pixels.iter().map(|pixel| f64::from(pixel[part])).sum::<f64>() / pixels.len() as f64)
    };
    let far = |a: [f64; 3], b: [f64; 3]| a.iter().zip(b).map(|(a, b)| (a - b).abs()).sum::<f64>();
    let all: Vec<_> =
        finishes.map(|finish| [-30.0, 5.0, 40.0].map(|pitch| mean(&shown(finish, FaceMode::Real, pitch)))).into();
    for (at, one) in all.iter().enumerate() {
        for other in &all[..at] {
            let most = one.iter().zip(other).map(|(one, other)| far(*one, *other)).fold(0.0, f64::max);
            assert!(most > 6.0, "{one:?} is the same as {other:?}");
        }
    }
    let range = |at: usize| far(all[at][0], all[at][2]);
    assert!(range(1) > 3.0 * range(3), "a mirror depends on the direction, rubber hardly: {} {}", range(1), range(3));
    let plain = shown(Finish::Plain, FaceMode::Own, 5.0);
    assert_eq!(shown(Finish::Chrome, FaceMode::Own, 5.0), plain, "only the real look has materials");
    // As much of the surface as the colour says is covered by grains.
    let dots = shown(Finish::Speckle(grain), FaceMode::Real, 5.0);
    let bright = dots.iter().filter(|pixel| pixel[0] > 140).count() as f64 / dots.len() as f64;
    assert!((bright - 0.4).abs() < 0.08, "{bright}");
}

/// A picture with four colours: red and green above, blue and white below.
fn four() -> Arc<Image> {
    let part = |at: usize| [RED, GREEN, BLUE, [255; 4]][at / 64 / 32 * 2 + at % 64 / 32];
    Arc::new(Image::new(64, 64, (0..64 * 64).flat_map(part).collect()).unwrap())
}

fn real() -> Look {
    Look { faces: FaceMode::Real, ..look() }
}

fn with_picture(faces: Vec<Face>, decal: Decal, placement: Placement<f32>) -> Scene {
    let mut scene = scene(faces, vec![]);
    scene.instances[0].decal = Some((Arc::new(decal), placement));
    scene
}

/// proves: RND-089 RND-096
#[test]
fn a_flat_picture_covers_the_surface_and_its_border_goes_on() {
    let decal = Decal { picture: four(), gloss: None, projection: Projection::Planar, is_material: true };
    // From -20 to 20 in both directions.
    let placement = Placement { matrix: Matrix::scale(Vector([0.025, 0.025, 1.0])), offset: Vector([0.5, 0.5, 0.0]) };
    let shown = |decal: &Decal, look: Look| {
        let scene = with_picture(vec![square([0.0; 3], 35.0, [90, 90, 90, 255], 1)], decal.clone(), placement);
        let picture = drawn(&scene, &view(Camera::FRONT, look));
        [(33, 23), (67, 23), (33, 57), (67, 57), (18, 8), (82, 72)].map(|(x, y)| pixel(&picture, x, y))
    };
    let white = [255; 4];
    assert_eq!(shown(&decal, look()), [[90, 90, 90, 255]; 6], "only the real look shows it");
    let own = shown(&Decal { is_material: false, ..decal.clone() }, Look { lit: true, ..look() });
    assert_eq!(own, [RED, GREEN, BLUE, white, RED, white], "a picture by itself is always seen, and without light");
    assert_eq!(shown(&decal, real()), [RED, GREEN, BLUE, white, RED, white]);

    let clear = Image::new(1, 1, vec![255, 0, 0, 0]).unwrap();
    let clear = shown(&Decal { picture: Arc::new(clear), ..decal.clone() }, real());
    assert_eq!(clear, [[90, 90, 90, 255]; 6], "where the picture is transparent the surface is seen");

    // Turned so that the lamp shines right into the eye.
    let mut scene = with_picture(vec![square([0.0; 3], 60.0, [90, 90, 90, 255], 1)], decal, placement);
    let mut shine = |gloss: Option<[u8; 4]>| {
        let gloss = gloss.map(|pixel| Arc::new(Image::new(1, 1, pixel.to_vec()).unwrap()));
        let picture = Arc::new(Image::new(1, 1, vec![60, 60, 60, 255]).unwrap());
        let decal = Decal { picture, gloss, projection: Projection::Planar, is_material: true };
        scene.instances[0].decal = Some((Arc::new(decal), placement));
        let look = Look { lit: true, ..real() };
        u32::from(pixel(&drawn(&scene, &view(Camera::turned(-14.0, -20.0), look)), 50, 40)[0])
    };
    let [none, black, grey, white, clear, opaque] = [
        None,
        Some([0, 0, 0, 255]),
        Some([128, 128, 128, 255]),
        Some([255; 4]),
        Some([255, 255, 255, 0]),
        Some([0, 0, 0, 200]),
    ]
    .map(&mut shine);
    assert!(black < grey && grey < white && black < none, "{none} {black} {grey} {white}");
    assert!(clear == black && opaque > grey, "the opacity counts if there is any: {clear} {opaque}");
}

/// proves: RND-090 RND-091
#[test]
fn round_pictures_have_no_seam_and_end_at_their_angle() {
    // A ring of walls around the axis, one unit away.
    let ring: Vec<Face> = (0..32)
        .map(|step| {
            let at = |step: i32, y: f32| {
                let (sin, cos) = (step as f32 * std::f32::consts::TAU / 32.0).sin_cos();
                Vector([sin * 20.0, y, cos * 20.0])
            };
            let corners = [at(step, -20.0), at(step, 20.0), at(step + 1, 20.0), at(step + 1, -20.0)];
            Face { corners, ..square([0.0; 3], 1.0, [90, 90, 90, 255], 1) }
        })
        .collect();
    let own = [90, 90, 90, 255];
    let shown = |projection: Projection, yaw: f64| {
        let decal = Decal { picture: four(), gloss: None, projection, is_material: true };
        // The picture is upright while y points down, and its middle looks to the viewer.
        let upright = Vector([0.05, -0.05, -0.05]);
        let offset = if matches!(projection, Projection::Spherical { .. }) { 0.0 } else { 0.5 };
        let scale = if offset == 0.0 { upright } else { Vector([0.05, -0.025, -0.05]) };
        let placement = Placement { matrix: Matrix::scale(scale), offset: Vector([0.0, offset, 0.0]) };
        drawn(&with_picture(ring.clone(), decal, placement), &view(Camera::turned(yaw, 0.0), real()))
    };
    for projection in [Projection::Cylindrical { angle: 120.0 }, Projection::Spherical { across: 120.0, along: 60.0 }] {
        let front = shown(projection, 0.0);
        let near = [(44, 34), (56, 34), (44, 46), (56, 46)].map(|(x, y)| pixel(&front, x, y));
        assert_eq!(near, [RED, GREEN, BLUE, [255; 4]]);
        assert_eq!(pixel(&front, 31, 40), own, "beyond the angle");
        assert_eq!(pixel(&shown(projection, 180.0), 50, 40), own, "on the other side");
    }
    let behind = shown(Projection::Cylindrical { angle: 360.0 }, 180.0);
    let colours: Vec<_> = (40..60).map(|x| pixel(&behind, x, 30)).collect();
    assert!(colours.iter().all(|colour| *colour == GREEN || *colour == RED), "no seam: {colours:?}");
    assert_eq!([colours[0], colours[19]], [GREEN, RED]);
}

/// proves: RND-095a
#[test]
fn a_picture_too_large_for_the_chip_gets_smaller() {
    let (width, height) = (40_000, 2);
    let half = |at: u32| if at % width < width / 2 { RED } else { GREEN };
    let pixels: Vec<u8> = (0..width * height).flat_map(half).collect();
    let picture = Arc::new(Image::new(width, height, pixels).unwrap());
    let decal = Decal { picture, gloss: None, projection: Projection::Planar, is_material: true };
    let placement = Placement { matrix: Matrix::scale(Vector([0.025, 0.025, 1.0])), offset: Vector([0.5, 0.5, 0.0]) };
    let scene = with_picture(vec![square([0.0; 3], 20.0, BLUE, 1)], decal, placement);
    let picture = drawn(&scene, &view(Camera::FRONT, real()));
    assert_eq!([pixel(&picture, 40, 40), pixel(&picture, 60, 40)], [RED, GREEN]);
}

/// proves: RND-084 RND-031
#[test]
fn some_things_are_seen_in_some_looks_only() {
    let shown = |occasion: Occasion, faces: FaceMode, yaw: f64| {
        let mut scene = scene(vec![square([0.0; 3], 20.0, RED, 1)], vec![]);
        scene.instances[0].occasion = occasion;
        let view = view(Camera::turned(yaw, 0.0), Look { faces, ..look() });
        let is_drawn = pixel(&drawn(&scene, &view), 50, 40) == RED;
        let is_found = scene.face_at(&view, 50.0, 40.0, Covering::Every).is_some();
        // A picture behind the part must not be in the way of the part.
        assert_eq!(is_found, is_drawn && !matches!(occasion, Occasion::Backdrop(_)), "pointing agrees");
        is_drawn
    };
    let (own, real) = (FaceMode::Own, FaceMode::Real);
    assert_eq!([own, real].map(|faces| shown(Occasion::Real, faces, 0.0)), [false, true]);
    assert_eq!([own, real].map(|faces| shown(Occasion::Working, faces, 0.0)), [true, false]);
    let facing = Occasion::Backdrop(Some(Vector([0.0, 0.0, 1.0])));
    assert_eq!([0.0, 0.03, 0.1, 180.0].map(|yaw| shown(facing, own, yaw)), [true, true, false, false]);
    assert_eq!([own, real].map(|faces| shown(Occasion::Backdrop(None), faces, 180.0)), [true, false]);

    // Directions of light at the corners only count where the look says so.
    let mut face = square([0.0; 3], 20.0, [128, 128, 128, 255], 1);
    face.normals = Some([-1.0, -1.0, 1.0, 1.0].map(|side| Vector([side, 0.0, -1.0])));
    let round = |smooth: bool| {
        let picture = drawn(&scene(vec![face], vec![]), &view(Camera::FRONT, Look { lit: true, smooth, ..look() }));
        [32, 50, 68].map(|x| pixel(&picture, x, 40)[0])
    };
    let [flat, smooth] = [round(false), round(true)];
    assert!(flat[0] == flat[1] && flat[1] == flat[2], "{flat:?}");
    assert!(smooth[1] > smooth[0] + 8 && smooth[1] > smooth[2] + 8, "{smooth:?}");

    // The dark foot of a round mirror. Past its edge, which goes through a pixel, it would show the bright sky.
    let foot = [0.05, 0.35, 0.65, 0.95].map(|part: f32| {
        let mut face = square([0.0; 3], 4.0, [255; 4], 1);
        face.finish = Finish::Chrome;
        face.corners = face.corners.map(|corner| corner + Vector([0.0, part, 0.0]));
        face.normals =
            Some(face.corners.map(|corner| Vector(if corner[1] > 0.0 { [0.0, 1.0, 0.0] } else { [0.0, 1.0, -0.8] })));
        let picture = drawn(
            &scene(vec![face], vec![]),
            &view(Camera::FRONT, Look { faces: FaceMode::Real, smooth: true, lit: true, ..look() }),
        );
        (30..50).map(|y| pixel(&picture, 50, y)[0]).max()
    });
    assert!(foot.iter().all(|brightest| *brightest < Some(60)), "{foot:?}");
}

/// Points before, on and behind a square, and a line that leaves it.
fn table() -> Scene {
    let points = [[-10.0, 0.0, -5.0], [0.0, 0.0, 0.0], [10.0, 0.0, 5.0], [10.0, 5.0, 5.0], [30.0, 0.0, 5.0]];
    let dots = points.map(|at| (Layer::Point, line(at, at)));
    let lines = [(Layer::Edge, line(points[0], points[1])), (Layer::Edge, line(points[1], points[2]))];
    scene(vec![square([0.0; 3], 20.0, [9, 9, 9, 100], 1)], dots.into_iter().chain(lines).collect())
}

#[test]
fn a_rectangle_finds_what_is_all_inside_and_not_behind_something() {
    let (scene, view) = (table(), view(Camera::FRONT, look()));
    let found = |corners: [[f64; 2]; 2], kind: HitKind, covering: Covering| {
        scene.within(&view, corners, &[kind], covering).into_iter().map(|hit| hit.at[0]).collect::<Vec<_>>()
    };
    let (all, point, edge) = ([[100.0, 80.0], [0.0, 0.0]], HitKind::Stroke(Layer::Point), HitKind::Stroke(Layer::Edge));
    let sorted = |mut found: Vec<f64>| {
        found.sort_by(f64::total_cmp);
        found
    };
    assert_eq!(sorted(found(all, point, Covering::Every)), [-10.0, 0.0, 30.0]);
    assert_eq!(sorted(found(all, point, Covering::Opaque)), [-10.0, 0.0, 10.0, 10.0, 30.0]);
    assert_eq!(sorted(found(all, point, Covering::Nothing)).len(), 5);
    assert_eq!(found([[45.0, 35.0], [55.0, 45.0]], point, Covering::Every), [0.0]);
    assert_eq!(found(all, edge, Covering::Every), [-10.0], "one end of the other one is covered");
    assert_eq!(found([[45.0, 35.0], [100.0, 45.0]], edge, Covering::Nothing), [0.0], "one end is outside");
    assert_eq!(found(all, HitKind::Face, Covering::Every), [-20.0]);
    assert_eq!(found([[31.0, 0.0], [100.0, 80.0]], HitKind::Face, Covering::Every), [0.0; 0]);
    assert_eq!(scene.at_point(&view, Vector([10.0, 0.0, 5.0]), &[point, edge]).len(), 2);
    assert!(scene.face_at(&view, 50.0, 40.0, Covering::Opaque).is_none(), "one can see through it");
}

#[test]
fn a_conditional_line_without_controls_is_decided_by_its_ends() {
    let model = scene(vec![], vec![(Layer::Conditional, line([-5.0, 0.0, 0.0], [5.0, 0.0, 0.0]))]);
    let controls =
        model.within(&view(Camera::FRONT, look()), [[0.0; 2], [100.0; 2]], &[HitKind::Control], Covering::Every);
    assert_eq!(controls.len(), 2);
}

#[test]
fn views_side_by_side_show_their_own_scene_in_their_own_way() {
    let glass =
        scene(vec![square([0.0; 3], 100.0, [0, 0, 255, 128], 1), square([0.0, 0.0, 5.0], 100.0, RED, 2)], vec![]);
    let solid = scene(vec![square([0.0; 3], 100.0, GREEN, 1)], vec![]);
    let at = |x: f64, width: f64, faces: FaceMode| {
        let look = Look { faces, ..look() };
        View {
            frame: Frame { camera: Camera::FRONT, area: Area { x, y: 0.0, width, height: 80.0 } },
            look,
            own: vec![],
        }
    };
    let views = [
        at(0.0, 20.0, FaceMode::Own),
        at(20.0, 20.0, FaceMode::Hidden),
        at(40.0, 20.0, FaceMode::Own),
        View { look: Look { stereo: true, ..look() }, ..at(60.0, 20.0, FaceMode::Own) },
        // One reaches out of the picture, one is beside it, and one has no size.
        at(90.0, 20.0, FaceMode::Own),
        at(200.0, 20.0, FaceMode::Own),
        at(85.0, 0.0, FaceMode::Own),
    ];
    let scenes = [&glass, &glass, &solid, &solid, &glass, &solid, &solid];
    let shots: Vec<_> = scenes.into_iter().zip(&views).map(|(scene, view)| Shot { scene, view }).collect();
    let picture = all_drawn([100, 80], &shots).unwrap();
    let found = [10, 30, 50, 70, 85, 95].map(|x| pixel(&picture, x, 40));
    let mixed = [127, 0, 128, 255];
    assert!(is_near(found[0], mixed) && is_near(found[4 + 1], mixed), "{found:?}");
    assert_eq!([found[1], found[2], found[4]], [NOTHING, GREEN, NOTHING]);
    assert!(is_near(found[3], [150, 255, 0, 255]), "green for one eye, its brightness for the other: {found:?}");
}

#[test]
fn a_size_that_no_chip_has_and_an_empty_scene_do_no_harm() {
    let view = view(Camera::FRONT, look());
    let shot = [Shot { scene: &Scene::default(), view: &view }];
    assert_eq!(all_drawn([1_000_000, 80], &shot), None);
    assert_eq!(all_drawn([0, 80], &shot), None);
    assert_eq!(pixel(&all_drawn([100, 80], &shot).unwrap(), 50, 40), NOTHING);
    // A view larger than the chip can take is left out; the renderer goes on.
    let mut large = view.clone();
    large.frame.area.width = 1e6;
    let square = scene(vec![square([0.0; 3], 20.0, RED, 1)], vec![]);
    all_drawn([100, 80], &[Shot { scene: &square, view: &large }]);
    assert_eq!(pixel(&drawn(&square, &view), 50, 40), RED);
}

#[test]
fn surfaces_in_the_edge_colour_may_be_transparent_too() {
    for ink in [Ink::Main, Ink::Edge] {
        let mut scene = scene(vec![Face { ink, ..square([0.0; 3], 20.0, RED, 1) }], vec![]);
        (scene.instances[0].main, scene.instances[0].edge) = ([0, 255, 0, 128], [0, 255, 0, 128]);
        let found = pixel(&drawn(&scene, &view(Camera::FRONT, look())), 50, 40);
        assert!(is_near(found, [0, 128, 0, 128]), "{ink:?}: {found:?}");
    }
}

#[test]
fn only_what_a_view_shows_counts_for_the_width_of_lines_and_everything_it_shows_for_depth() {
    let lines = (-20..=20).map(|x| (Layer::Edge, line([x as f32, -20.0, 0.0], [x as f32, 20.0, 0.0])));
    let mut scene = scene(vec![], lines.collect());
    let mut view = view(Camera::FRONT, Look { strokes: vec![style(Layer::Edge, 4.0)], ..look() });
    let before = drawn(&scene, &view);
    let far = |z: f32| square([0.0, 0.0, z], 900.0, RED, 1);
    let model = Arc::new(Model { faces: vec![far(-900.0), far(900.0)], ..Model::default() });
    let hidden = Instance { occasion: Occasion::Real, ..Instance::plain(model, RED, RED) };
    scene.instances.push(hidden.clone());
    assert_eq!(drawn(&scene, &view), before, "what isn't shown changes nothing");
    view.own = vec![Instance { occasion: Occasion::Always, ..hidden }];
    assert_eq!(pixel(&drawn(&scene, &view), 95, 5), RED, "what only this view shows is not cut off");
}
