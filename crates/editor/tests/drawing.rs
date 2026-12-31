//! Draws small parts the way the page does, after the commands that a user gives, and looks at the pixels.
#![allow(clippy::unwrap_used, reason = "a test may stop")]

mod common;

use std::collections::BTreeSet;
use std::sync::{Arc, LazyLock, Mutex};

use common::{Bench, at};
use decimal::Decimal;
use editor::{Adding, Addition, Display, Stage, Theme, Tone};
use ldraw::{Colour, Document, FileKey, Layer, Palette, ShapeKind};
use mesh::{Bounds, Matrix, Placement, Vector};
use tools::Selection;
use viewport::{Area, Camera, Frame, Model, Picture, Renderer, Viewpoint};

const THEME: Theme = Theme::LIGHT;
const RED: [u8; 3] = [255, 0, 0];
const GREEN: [u8; 3] = [0, 255, 0];
const BLUE: [u8; 3] = [0, 0, 255];
const OWN: [u8; 3] = [170, 170, 0];
/// Pixels for one unit.
const SCALE: f64 = 2.0;

/// One for all: some drivers hang when a program opens the graphics chip several times at once.
static RENDERER: LazyLock<Mutex<Renderer>> = LazyLock::new(|| Mutex::new(pollster::block_on(Renderer::new()).unwrap()));

/// A part, how it is looked at, and the pictures of it that were made so far.
struct Easel {
    bench: Bench,
    stage: Stage,
    camera: Camera,
}

/// A picture from the front that shows 100 × 80 units around the origin.
struct Shot(Picture);

impl Easel {
    /// Without light, baseplate and anything else that would change the colours.
    fn new(text: &str) -> Self {
        Self::of(Bench::new(text))
    }

    fn of(mut bench: Bench) -> Self {
        let colours = "0 !COLOUR Main CODE 7 VALUE #808080 EDGE #0000FF\n\
                       0 !COLOUR Other CODE 4 VALUE #FF0000 EDGE #00FF00";
        bench.editor.set_palette(Palette::read(colours));
        bench.viewing.line_width = 3.0;
        bench.viewing.eye_mut().display = Display { lit: false, smooth: false, floor: false, ..Display::default() };
        Self { bench, stage: Stage::default(), camera: Camera { scale: SCALE, ..Camera::FRONT } }
    }

    fn run(&mut self, commands: &[&str]) -> &mut Self {
        commands.iter().for_each(|id| drop(self.bench.run(id)));
        self
    }

    fn select(&mut self, lines: &[usize]) -> &mut Self {
        self.bench.select(lines);
        self
    }

    fn draw(&mut self) -> Shot {
        let Bench { editor, viewing } = &self.bench;
        assert_eq!(self.stage.refresh(editor, viewing), BTreeSet::new());
        self.stage.look_around(viewing, std::iter::once(self.camera));
        let area = Area { x: 0.0, y: 0.0, width: 100.0 * SCALE, height: 80.0 * SCALE };
        let view = self.stage.view(Frame { camera: self.camera, area }, viewing.active, viewing, &THEME);
        let mut renderer = RENDERER.lock().unwrap_or_else(|failed| failed.into_inner());
        let shot = viewport::Shot { scene: self.stage.scene(), view: &view };
        Shot(pollster::block_on(renderer.picture([area.width, area.height].map(|size| size as u32), &[shot])).unwrap())
    }

    /// The picture after some commands.
    fn after(&mut self, commands: &[&str]) -> Shot {
        self.run(commands).draw()
    }
}

impl Shot {
    /// The colour at a place of the part and how much of the background it covers, with the opacity taken out.
    fn pixel(&self, x: f64, y: f64) -> [u8; 4] {
        let [column, row] = [x + 50.0, y + 40.0].map(|at| (at * SCALE) as usize);
        let first = (row * self.0.width as usize + column) * 4;
        let [red, green, blue, opacity] = self.0.pixels[first..first + 4].try_into().unwrap();
        let part = |part: u8| u8::try_from((u32::from(part) * 255 / u32::from(opacity).max(1)).min(255)).unwrap();
        [part(red), part(green), part(blue), opacity]
    }

    fn has(&self, x: f64, y: f64) -> bool {
        self.pixel(x, y)[3] > 0
    }

    #[track_caller]
    fn is(&self, x: f64, y: f64, colour: [u8; 3]) {
        let [red, green, blue, opacity] = self.pixel(x, y);
        let near = [red, green, blue].into_iter().zip(colour).all(|(a, b)| a.abs_diff(b) <= 6);
        assert!(opacity > 0 && near, "{:?} at {x} {y} instead of {colour:?}", self.pixel(x, y));
    }

    #[track_caller]
    fn is_empty(&self, x: f64, y: f64) {
        assert!(!self.has(x, y), "{:?} at {x} {y}", self.pixel(x, y));
    }
}

/// A colour under the tint of what is held.
fn held_over(colour: [u8; 3]) -> [u8; 3] {
    let held = bytes(THEME.held).map(u16::from);
    std::array::from_fn(|at| ((u16::from(colour[at]) * 85 + held[at] * 15) / 100) as u8)
}

fn bytes(tone: Tone) -> [u8; 3] {
    tone.map(|part| (part * 255.0).round() as u8)
}

/// A square with its front to the viewer, if the corners of a part go counter-clockwise around fronts.
fn square(colour: &str, x: i32, y: i32, z: i32) -> String {
    let (left, right, top, bottom) = (x - 8, x + 8, y - 8, y + 8);
    format!("4 {colour} {left} {top} {z} {left} {bottom} {z} {right} {bottom} {z} {right} {top} {z}")
}

/// The same from behind.
fn back(colour: &str, x: i32, y: i32, z: i32) -> String {
    let (left, right, top, bottom) = (x - 8, x + 8, y - 8, y + 8);
    format!("4 {colour} {left} {top} {z} {right} {top} {z} {right} {bottom} {z} {left} {bottom} {z}")
}

#[test]
fn an_empty_part_stands_on_its_baseplate() {
    let mut easel = Easel::new("0 Nothing yet");
    easel.bench.viewing.eye_mut().display.floor = true;
    easel.camera = Viewpoint::Top.camera(SCALE);
    let shot = easel.draw();
    // Two lines cross at the origin, with a stud beside each.
    let seen = [(0.0, 3.0), (3.0, 0.0), (4.0, 10.0), (10.0, 10.0)].map(|(x, z)| shot.has(x, z));
    assert_eq!(seen, [true, true, true, false]);
}

/// proves: RND-001 RND-004 RND-005 RND-006 RND-011
#[test]
fn faces_show_their_sides_as_the_chosen_style_says() {
    let own = "0x2AAAA00";
    // A front, a back, a back that may not be left out, and one without a known front.
    let text = [
        "0 BFC CERTIFY CCW".to_owned(),
        square(own, -30, 0, 0),
        back(own, -10, 0, 0),
        "0 BFC NOCLIP".to_owned(),
        back(own, 10, 0, 0),
        "0 BFC NOCERTIFY".to_owned(),
        back(own, 30, 0, 0),
    ];
    let mut easel = Easel::new(&text.join("\n"));
    let places = [-30.0, -10.0, 10.0, 30.0];
    let [front, wrong, unknown] = [THEME.front, THEME.back, THEME.unknown].map(bytes);
    for (command, colours) in [
        ("faces-own", [Some(OWN); 4]),
        ("faces-sides", [Some(front), Some(wrong), Some(OWN), Some(unknown)]),
        ("faces-marked-back", [Some(OWN), Some(wrong), Some(OWN), Some(unknown)]),
        ("faces-fronts", [Some(OWN), None, Some(OWN), Some(OWN)]),
        ("faces-wireframe", [None; 4]),
    ] {
        let shot = easel.after(&[command]);
        for (x, colour) in places.into_iter().zip(colours) {
            colour.map_or_else(|| shot.is_empty(x, 0.0), |colour| shot.is(x, 0.0, colour));
        }
    }
    let shot = easel.draw();
    places.iter().for_each(|x| shot.is(x - 8.0, 0.0, bytes(THEME.border)));
}

/// proves: RND-016 RND-017 RND-018 RND-019 RND-020a GEA-196
#[test]
fn lines_are_shown_as_the_chosen_style_says() {
    let mut easel = Easel::new(
        "2 0x2FF0000 -40 -20 0 40 -20 0\n\
         5 0x200FF00 -40 0 0 40 0 0 -40 10 0 40 10 0\n\
         5 0x20000FF -40 20 0 40 20 0 0 10 0 0 30 0\n\
         2 24 -40 30 0 40 30 0\n\
         0 !LPE DISTANCE 0x2FF00FF -40 -30 0 40 -30 0\n\
         0 !LPE PROTRACTOR 0x200FFFF -40 -10 0 -40 -15 0 40 -10 0",
    );
    // An edge, a conditional line that is seen, one that isn't, a distance and an angle.
    let shown = |shot: &Shot| [-20.0, 0.0, 20.0, -30.0, -10.0].map(|y| shot.has(5.0, y));
    assert_eq!(shown(&easel.after(&["lines-as-seen"])), [true, true, false, true, true]);
    assert_eq!(shown(&easel.after(&["lines-edges"])), [true, false, false, true, true]);
    assert_eq!(shown(&easel.after(&["lines-none"])), [false, false, false, false, true]);
    let all = easel.after(&["lines-all"]);
    assert_eq!(shown(&all), [true; 5]);
    for (y, colour) in [(-20.0, RED), (0.0, GREEN), (20.0, BLUE), (30.0, BLUE)] {
        all.is(5.0, y, colour);
    }
    let black = easel.after(&["lines-black"]);
    assert_eq!(shown(&black), [true, true, false, true, true]);
    [-20.0, 0.0, 30.0].iter().for_each(|y| black.is(5.0, *y, [5, 8, 10]));

    // The width is in pixels, however large the part is shown.
    let wide = |easel: &mut Easel, width: f32, scale: f64| {
        easel.bench.viewing.line_width = width;
        easel.camera.scale = scale;
        let shot = easel.draw();
        (-6..6).filter(|row| shot.pixel(5.0, f64::from(*row) / SCALE)[3] > 100).count()
    };
    easel.run(&["lines-edges"]).bench.viewing.eye_mut().camera = Camera::FRONT;
    easel.camera.centre = Vector([0.0, -20.0, 0.0]);
    assert_eq!([1.0, 2.0, 4.0].map(|scale| wide(&mut easel, 4.0, scale)), [4; 3]);
    assert_eq!(wide(&mut easel, 2.0, 2.0), 2);
    assert_eq!(wide(&mut easel, 0.0, 2.0), 0);
    easel.camera.centre = Vector::ZERO;
    assert_eq!(shown(&easel.draw()), [false; 5], "without a width nothing of it is left");
}

/// proves: RND-025
#[test]
fn light_can_be_switched_off() {
    let grey = "0x2808080";
    let slanted = format!("4 {grey} 0 -8 0 0 8 0 30 8 20 30 -8 20");
    let mut easel = Easel::new(&[square(grey, -30, 0, 0), slanted].join("\n"));
    let dark = easel.draw();
    dark.is(-30.0, 0.0, [128; 3]);
    dark.is(10.0, 0.0, [128; 3]);
    let lit = easel.after(&["show-light"]);
    assert!(lit.pixel(-30.0, 0.0)[0].abs_diff(lit.pixel(10.0, 0.0)[0]) > 8, "surfaces differ by their direction");
}

fn with_square_file(text: &str) -> Easel {
    Easel::of(Bench::new(text).with_file("s.dat", &square("16", 0, 0, 0)))
}

/// proves: RND-026 RND-027 RND-028 RND-030 GEA-195
#[test]
fn borders_and_points_can_be_shown_on_top() {
    let own = square("0x2AAAA00", -30, 0, 0);
    let conditional = "5 0 -10 -30 0 10 -30 0 -10 -38 0 10 -38 0";
    let mut easel = with_square_file(&format!("{own}\n1 4 20 0 0 1 0 0 0 1 0 0 0 1 s.dat\n{conditional}"));
    let plain = easel.draw();
    let edge = |shot: &Shot, x: f64, colour: [u8; 3]| shot.pixel(x - 7.75, 0.0)[..3] != colour;
    let sides = |shot: &Shot| [edge(shot, -30.0, OWN), edge(shot, 20.0, RED)];
    assert_eq!(sides(&plain), [false, false]);
    assert_eq!(sides(&easel.after(&["show-inner-borders"])), [false, false], "only together with the others");
    assert_eq!(sides(&easel.after(&["show-borders"])), [true, true]);
    assert_eq!(sides(&easel.after(&["show-inner-borders"])), [true, false]);

    let dots = |shot: &Shot| {
        [(-38.0, -8.0), (12.0, -8.0), (-10.0, -30.0), (-10.0, -38.0)]
            .map(|(x, y)| shot.pixel(x + 0.25, y + 0.25)[..3] == bytes(THEME.point))
    };
    let mut points = easel.after(&["show-borders", "lines-none"]);
    assert_eq!(dots(&points), [false; 4]);
    points = easel.after(&["show-points"]);
    assert_eq!(dots(&points), [true, true, true, false], "a control point is no point by itself");
    points = easel.after(&["show-control-points"]);
    points.is(-10.0, -38.0, bytes(THEME.control));
    assert!(easel.after(&["show-points"]).has(-10.0, -38.0), "without the others");
}

/// proves: RND-032
#[test]
fn studs_can_have_letters() {
    let stud = |text: &str, name: &str| {
        let used = format!("1 7 0 0 0 1 0 0 0 1 0 0 0 1 {name}\n1 7 0 0 0 1 0 0 0 1 0 0 0 1 plate.dat");
        let bench = Bench::new(&used).with_file(name, text).with_file("plate.dat", text);
        Easel::of(bench.with_file("logo.dat", "5 24 -10 0 5 10 0 5 0 1 5 0 -1 5"))
    };
    // Seen from above, z goes up.
    let flat = "4 16 -20 0 -20 20 0 -20 20 0 20 -20 0 20";
    for (name, reach) in [("stud.dat", 10.0), ("STUD2.DAT", 6.2)] {
        let mut easel = stud(flat, name);
        easel.camera = Camera { scale: SCALE, ..Camera::turned(0.0, 90.0) };
        let (without, with) = (easel.draw(), easel.after(&["show-logos"]));
        let y = -reach / 2.0;
        assert_eq!([0.0, reach - 1.0].map(|x| without.pixel(x, y)), [without.pixel(0.0, y); 2]);
        assert!(
            with.pixel(0.0, y) != without.pixel(0.0, y) && with.pixel(reach - 1.0, y) != without.pixel(reach - 1.0, y)
        );
        assert_eq!(
            with.pixel(reach + 1.0, y),
            without.pixel(reach + 1.0, y),
            "{name}: the smaller one has smaller letters"
        );
    }
}

/// proves: RND-033
#[test]
fn files_without_content_are_boxes() {
    let mut easel = Easel::of(Bench::new("1 7 0 0 0 20 0 0 0 20 0 0 0 20 none.dat").with_file("none.dat", "0 Nothing"));
    let side = |shot: &Shot| [shot.has(-20.0, 5.0), shot.has(19.75, 5.0), shot.has(0.0, 5.0)];
    let shot = easel.draw();
    assert_eq!(side(&shot), [true, true, false]);
    shot.is(-20.0, 5.0, bytes(THEME.ink));
    let held = easel.select(&[0]).draw();
    held.is(-20.0, 5.0, bytes(THEME.held));
    easel.bench.editor.grab(&easel.bench.viewing).unwrap();
    easel.bench.editor.drag(&Placement::at(at(20, 0, 0))).unwrap();
    easel.draw().is(40.0, 5.0, bytes(THEME.held));
    easel.bench.editor.release();
    easel.select(&[]);
    assert_eq!(side(&easel.after(&["show-empty-subparts"])), [false; 3]);
}

/// proves: RND-035 RND-071
#[test]
fn guides_go_through_the_handles_in_the_colours_of_their_axes() {
    let mut easel = Easel::new("0 !LPE VERTEX 20 10 0");
    easel.bench.select_points(&[at(20, 10, 0)]);
    easel.draw().is_empty(-40.0, 10.0);
    let grid = easel.after(&["show-space-grid"]);
    let [x, y, _] = THEME.axes.map(bytes);
    grid.is(-45.0, 10.0, x);
    grid.is(20.0, -35.0, y);
    assert!(grid.has(-45.0, 0.0) && grid.has(10.0, -35.0), "every ten units");
    assert!(!grid.has(-45.0, 5.0));

    easel.run(&["show-space-grid", "move-now", "only-x"]);
    let line = easel.draw();
    line.is(-45.0, 10.0, x);
    line.is(45.0, 10.0, x);
    line.is_empty(20.0, -35.0);
}

/// proves: RND-075 RND-076
#[test]
fn what_is_held_stands_out() {
    let grey = "0x2505050";
    let text = [
        square(grey, -30, 0, 0),
        "2 0x2FF0000 -10 30 0 40 30 0".to_owned(),
        "5 0x20000FF 0 -10 0 40 -10 0 0 -30 0 40 0 0".to_owned(),
        square(grey, -30, 0, -10),
    ];
    let mut easel = Easel::new(&text.join("\n"));
    let before = easel.after(&["lines-all"]);
    let held = easel.select(&[0, 1, 2]).draw();
    let [_, _, _, opacity] = before.pixel(-30.0, 0.0);
    assert_eq!(opacity, 255);
    assert_ne!(held.pixel(-38.0, 0.0), before.pixel(-38.0, 0.0), "its border is seen through what covers it");
    held.is(20.0, 30.0, bytes(THEME.held));
    held.is(20.0, -10.0, bytes(THEME.held));
    let control = bytes(THEME.control);
    held.is(0.0, -20.0, control);
    held.is(20.0, -5.0, control.map(|part| part / 2));
    easel.bench.select_points(&[at(-22, 8, 0)]);
    easel.draw().is(-22.0, 8.0, bytes(THEME.held));

    easel.select(&[3]);
    easel.draw().is(-30.0, 0.0, held_over([80; 3]));
    easel.after(&["faces-real"]).is(-30.0, 0.0, [80; 3]);
}

/// proves: RND-077
#[test]
fn bodies_of_solids_belong_to_their_line() {
    let text = "0 !LPE CSG_CUBOID a 0x2AAAA00 0 0 0 40 0 0 0 40 0 0 0 40\n0 !LPE CSG_COMPILE a";
    let mut easel = Easel::new(text);
    let plain = easel.draw();
    plain.is(0.0, 0.0, OWN);
    let held = easel.select(&[0]).draw();
    assert_ne!(held.pixel(0.0, 0.0), plain.pixel(0.0, 0.0));
    held.is(-40.0, 0.0, bytes(THEME.held));
    held.is(3.0, 3.0, held_over(OWN));
    easel.after(&["hide"]).is_empty(0.0, 0.0);
}

/// proves: RND-078 RND-079
#[test]
fn what_is_moved_is_shown_at_its_new_place_with_its_neighbours() {
    // Two surfaces with a common side, and one for itself.
    let text = "4 0x2AAAA00 -40 -8 0 -40 8 0 -20 8 0 -20 -8 0\n\
                4 0x20000FF -20 -8 0 -20 8 0 0 8 0 0 -8 0\n\
                4 0x20000FF 30 -8 0 30 8 0 40 8 0 40 -8 0";
    let mut easel = Easel::new(text);
    easel.draw().is(-10.0, 0.0, BLUE);
    easel.select(&[0]).bench.viewing.handling.takes_neighbours = true;
    easel.bench.editor.grab(&easel.bench.viewing).unwrap();
    easel.bench.editor.drag(&Placement::at(at(10, 0, 0))).unwrap();
    let shot = easel.draw();
    shot.is_empty(-35.0, 0.0);
    assert!(shot.has(-25.0, 0.0) && shot.has(-15.0, 0.0));
    let alone = shot.pixel(35.0, 0.0);
    assert_ne!(shot.pixel(-5.0, 0.0), alone, "the neighbour is marked");
    shot.is(0.0, 0.0, bytes(THEME.held));
    shot.is_empty(5.0, 0.0);
    assert_eq!(alone, [0, 0, 255, 255]);
    easel.bench.editor.release();
    easel.draw().is(-5.0, 0.0, BLUE);
}

/// The original puts the origin in the middle and leaves out the depth, so it cuts off parts that are seen from
/// elsewhere. Here the part itself is in the middle, and all of it can be seen.
///
/// proves: RND-054
#[test]
fn a_part_fits_into_its_view_from_every_side() {
    let corners = [at(100, 0, -300), at(140, 0, -300), at(140, 24, 500), at(100, 24, 500)];
    let mut easel = Easel::new("4 16 100 0 -300 140 0 -300 140 24 500 100 24 500");
    easel.draw();
    let area = Area { x: 0.0, y: 0.0, width: 200.0, height: 100.0 };
    for [yaw, pitch] in [[0.0, 0.0], [90.0, 0.0], [0.0, 90.0], [-35.0, 25.0], [160.0, -70.0]] {
        let camera = easel.stage.fitting(Camera::turned(yaw, pitch), [area.width, area.height], &[]);
        let frame = Frame { camera, area };
        let seen = Bounds::around(corners.map(|corner| frame.project(corner.real()))).unwrap();
        let ([x, y, _], [width, height, _]) = (seen.middle().0, seen.size().0);
        assert!((x - 100.0).abs() < 1e-6 && (y - 50.0).abs() < 1e-6, "in the middle: {x} {y}");
        let share = (width / area.width).max(height / area.height);
        assert!((share - 0.72).abs() < 1e-6, "{yaw} {pitch}: {share}");
    }
}

/// proves: RND-072
#[test]
fn a_shape_on_its_way_is_shown_between_its_points() {
    let points = [at(-30, -20, 0), at(-30, 20, 0), at(30, 20, 0), at(30, -20, 0)];
    let mut easel = Easel::new("");
    let mut shown = |kind: ShapeKind, count: usize| {
        let mut adding = Adding::new(Addition::Shape(kind));
        adding.points = points[..count - 1].to_vec();
        adding.next = Some(points[count - 1]);
        easel.bench.viewing.adding = Some(adding);
        let shot = easel.draw();
        points[..count].iter().for_each(|point| shot.is(point[0].to_f64(), point[1].to_f64(), bytes(THEME.held)));
        // Left, below, right, above, and across.
        [(-30.0, 0.0), (0.0, 20.0), (30.0, 0.0), (0.0, -20.0), (0.0, 0.0)].map(|(x, y)| shot.has(x, y))
    };
    assert_eq!(shown(ShapeKind::Vertex, 1), [false; 5]);
    assert_eq!(shown(ShapeKind::Line, 2), [true, false, false, false, false]);
    assert_eq!(shown(ShapeKind::Distance, 2), [true, false, false, false, false]);
    assert_eq!(shown(ShapeKind::Triangle, 3), [true, true, false, false, true]);
    assert_eq!(shown(ShapeKind::Quad, 3), [true, true, false, false, false]);
    assert_eq!(shown(ShapeKind::Quad, 4), [true, true, true, true, false]);
    assert_eq!(shown(ShapeKind::Protractor, 3), [true, false, false, false, true]);
    assert_eq!(shown(ShapeKind::Conditional, 4), [true, false, false, true, true]);
}

const RED_PICTURE: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR42mP4z8AAAAMBAQD3A0FDAAAAAElFTkSuQmCC";
const GREEN_PICTURE: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR42mNg+M8AAAICAQBF9FLUAAAAAElFTkSuQmCC";
const TO_PICTURE: &str = "PLANAR -50 -40 0 50 -40 0 -50 40 0";

/// The part with a red and a green picture in it.
fn with_pictures(lines: &str) -> Easel {
    Easel::new(&format!("0 !DATA red.png\n0 !: {RED_PICTURE}\n0 !DATA green.png\n0 !: {GREEN_PICTURE}\n{lines}"))
}

/// Five squares side by side, with what stands before each. An empty string means that there is no such square.
fn row(before: [&str; 5]) -> String {
    let squares = before.iter().zip([-40, -20, 0, 20, 40]);
    squares.map(|(before, x)| format!("{before}{}\n", square("0x2AAAA00", x, 0, 0))).collect()
}

/// Which colours the five squares have, by their first letters.
fn colours(shot: &Shot) -> String {
    let letter = |x: f64| match shot.pixel(x, 0.0) {
        [_, _, _, 0] => '-',
        [255, 0, 0, _] => 'r',
        [0, 255, 0, _] => 'g',
        [170, 170, 0, _] => 'o',
        _ => '?',
    };
    [-40.0, -20.0, 0.0, 20.0, 40.0].map(letter).iter().collect()
}

/// proves: RND-092 RND-093 FMT-035 FMT-037 FMT-037a FMT-037b
#[test]
fn texture_lines_reach_as_far_as_the_standard_says() {
    let (start, next) =
        (format!("0 !TEXMAP START {TO_PICTURE} red.png\n"), format!("0 !TEXMAP NEXT {TO_PICTURE} red.png\n"));
    let other = format!("0 !TEXMAP START {TO_PICTURE} green.png\n");
    let (fallback, end) = ("0 !TEXMAP FALLBACK\n", "0 !TEXMAP END\n");
    let after = |first: &str, second: &str| format!("{first}{second}");
    for (what, lines, real, working) in [
        ("a block", row(["", &start, "", end, ""]), "orroo", "ooooo"),
        ("a fallback", row([&start, "0 !: ", fallback, end, ""]), "rr-oo", "o-ooo"),
        ("no fallback", row([&start, end, "", "", ""]), "roooo", "ooooo"),
        ("the next one", row([&next, "", "", "", ""]), "roooo", "ooooo"),
        ("the next one in it", row([&after(&next, "0 !: "), "", "", "", ""]), "roooo", "-oooo"),
        ("empty and BFC lines between", row([&after(&next, "\n0 BFC CCW\n"), "", "", "", ""]), "roooo", "ooooo"),
        ("a comment between", row([&after(&next, "0 hello\n"), "", "", "", ""]), "ooooo", "ooooo"),
        ("another one before", row([&after(&next, end), "", "", "", ""]), "ooooo", "ooooo"),
        ("a block in a block", row([&start, &other, end, "", ""]), "rrooo", "ooooo"),
        ("outside of a block", row(["0 !: ", "", "", "", ""]), "-oooo", "-oooo"),
        ("no end", row([&start, "", fallback, "", ""]), "rr---", "ooooo"),
    ] {
        let mut easel = with_pictures(&lines);
        assert_eq!(colours(&easel.draw()), working, "{what}");
        assert_eq!(colours(&easel.after(&["faces-real"])), real, "{what}");
    }
}

/// proves: FMT-037a RND-092
#[test]
fn the_end_of_a_file_ends_its_picture() {
    let file = format!(
        "0 !DATA red.png\n0 !: {RED_PICTURE}\n0 !TEXMAP START {TO_PICTURE} red.png\n{}",
        square("16", -40, 0, 0)
    );
    let used = format!("1 4 0 0 0 1 0 0 0 1 0 0 0 1 t.dat\n{}", square("0x2AAAA00", -20, 0, 0));
    let mut easel = Easel::of(Bench::new(&used).with_file("t.dat", &file));
    assert_eq!(colours(&easel.after(&["faces-real"])), "ro---");
    // A picture on the line that uses a file is on all of it, and is used up by it.
    let plain = Bench::new(&with_pictures("").bench.text()).with_file("s.dat", &square("16", 0, 0, 0));
    let used = "1 0x2AAAA00 -40 0 0 1 0 0 0 1 0 0 0 1 s.dat\n1 0x2AAAA00 -20 0 0 1 0 0 0 1 0 0 0 1 s.dat";
    let text = format!("{}\n0 !TEXMAP NEXT {TO_PICTURE} green.png\n{used}", plain.text());
    let mut easel = Easel::of(Bench::new(&text).with_file("s.dat", &square("16", 0, 0, 0)));
    assert_eq!(colours(&easel.after(&["faces-real"])), "go---");
}

/// proves: FMT-040c
#[test]
fn a_changed_picture_line_changes_the_picture_at_once() {
    let mut easel = with_pictures(&row([&format!("0 !TEXMAP START {TO_PICTURE} red.png\n"), "", "", "", ""]));
    assert_eq!(colours(&easel.after(&["faces-real"])), "rrrrr");
    let line = easel.bench.line(1);
    easel.bench.editor.rewrite(line, &format!("0 !: {GREEN_PICTURE}"), editor::Step::New).unwrap();
    assert_eq!(colours(&easel.draw()), "ggggg");
    easel.bench.editor.rewrite(line, "0 !: broken", editor::Step::New).unwrap();
    assert_eq!(colours(&easel.draw()), "ooooo");
    assert_eq!(colours(&easel.after(&["undo", "undo"])), "rrrrr");
}

/// proves: RND-084 RND-085
#[test]
fn a_picture_behind_the_part_is_seen_from_its_front_or_if_it_is_held() {
    // 40 units wide and 20 high, and a second one that is upside down.
    let mut bench = Bench::new("0 !LPE PNG -20 0 0 0 0 0 10 10 two.png\n0 !LPE PNG 30 0 0 0 0 0 5 -5 two.png");
    let two = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAIAAAB7QOjdAAAAD0lEQVR42mP4z8DA8J8BAAf/Af+4BDXgAAAAAElFTkSuQmCC";
    let picture = ldraw::read_data(two, ldraw::DataLimit::default()).unwrap();
    bench.editor.update_library(|library| library.fill(FileKey::new(Layer::Beside, "two.png"), &picture));
    let mut easel = Easel::of(bench);
    let shot = easel.draw();
    shot.is(-39.0, 9.0, RED);
    shot.is(-1.0, -9.0, GREEN);
    shot.is_empty(1.0, 0.0);
    shot.is_empty(-20.0, 11.0);
    shot.is(21.0, 4.0, RED);
    shot.is(39.0, 4.0, GREEN);
    let turned = Camera { scale: SCALE, ..Camera::turned(10.0, 0.0) };
    easel.camera = turned;
    easel.draw().is_empty(-20.0, 0.0);
    let held = easel.select(&[0]).draw();
    let [red, green, blue, _] = held.pixel(-30.0, 0.0);
    assert!(red > green && red > blue && [red, green, blue] != RED, "it has the colour of what is held");
    assert!(held.has(-20.0, 9.8), "with a frame around it");
    held.is_empty(30.0, 0.0);
    easel.after(&["faces-real"]).is_empty(-30.0, 0.0);
    easel.after(&["faces-own", "show-pictures"]).is_empty(-30.0, 0.0);
}

#[test]
fn single_shapes_of_a_file_can_be_hidden_or_held() {
    let two = format!("{}\n{}", square("16", -10, 0, 0), square("16", 10, 0, 0));
    let text = "1 0x2FF0000 -25 0 0 1 0 0 0 1 0 0 0 1 two.dat\n1 0x200FF00 25 0 0 1 0 0 0 1 0 0 0 1 two.dat";
    let mut easel = Easel::of(Bench::new(text).with_file("two.dat", &two));
    let single = |easel: &Easel, at: usize, place: u32| Selection {
        inside: [(easel.bench.line(at), place)].into(),
        ..Selection::default()
    };
    let hidden = single(&easel, 0, 1);
    easel.bench.editor.select(hidden).unwrap();
    easel.bench.editor.hide().unwrap();
    let held = single(&easel, 1, 0);
    easel.bench.editor.select(held).unwrap();
    let shot = easel.draw();
    shot.is(-35.0, 0.0, RED);
    shot.is_empty(-15.0, 0.0);
    assert_ne!(shot.pixel(15.0, 0.0)[..3], GREEN);
    shot.is(35.0, 0.0, GREEN);
    let real = easel.after(&["faces-real"]);
    real.is_empty(-15.0, 0.0);
    real.is(15.0, 0.0, GREEN);
}

#[test]
fn a_yellow_part_is_held_in_another_colour() {
    let mut easel = Easel::new(&square("16", 0, 0, 0));
    easel.bench.editor.set_palette(Palette::read("0 !COLOUR Yellow CODE 14 VALUE #F2CD37 EDGE #333333"));
    easel.bench.viewing.main = Colour::Code(14);
    easel.draw().is(0.0, 0.0, [242, 205, 55]);
    let [red, _, blue, _] = easel.select(&[0]).draw().pixel(-8.0, 0.0);
    assert!(blue > red, "{red} {blue}");
}

/// proves: RND-023
#[test]
#[ignore = "needs oracle/setup"]
fn the_same_conditional_lines_are_seen() {
    let job = oracle::jobs("conditionals").remove(0);
    let part = job.part();
    // Every one alone, so that nothing else is in the picture.
    let (mut easels, mut different): (Vec<_>, Vec<_>) = Default::default();
    for (view, line) in job.result().lines().enumerate() {
        let mut words = line.split('\t');
        let turn: Vec<f64> = words.next().unwrap().split(' ').map(|word| word.parse().unwrap()).collect();
        let (right, up) = (Vector([turn[0], turn[1], turn[2]]), -Vector([turn[3], turn[4], turn[5]]));
        let orientation = mesh::Matrix([right, up, up.cross(right)]);
        for (at, word) in words.enumerate() {
            let number: i64 = word.parse().unwrap();
            if view == 0 {
                easels.push(Easel::new(part.line_at(number.unsigned_abs() as usize - 1).unwrap().text()));
            }
            easels[at].camera = Camera { orientation, ..easels[at].camera };
            let is_seen = easels[at].draw().0.pixels.iter().any(|part| *part > 0);
            if is_seen != (number > 0) {
                different.push(format!("line {}", number.abs()));
            }
        }
    }
    assert_eq!(easels.len(), 5);
    assert_eq!(job.unexpected(different), [""; 0]);
}

#[test]
fn after_every_change_a_part_looks_as_if_it_was_painted_anew() {
    // A long bent wall, so that it is cut into several chunks.
    let wall = (0..700).flat_map(|at: i32| {
        let ([y, below], [z, behind]) = ([at, at + 1], [at * at % 7, (at + 1) * (at + 1) % 7]);
        let next = (at + 2) * (at + 2) % 7;
        [
            format!("4 16 0 {y} {z} 0 {below} {behind} 9 {below} {behind} 9 {y} {z}"),
            format!("5 24 0 {below} {behind} 9 {below} {behind} 0 {y} {z} 0 {} {next}", at + 2),
        ]
    });
    let mut easel = Easel::new(&wall.collect::<Vec<_>>().join("\n"));
    let check = |easel: &mut Easel, what: &str| {
        let Bench { editor, viewing } = &easel.bench;
        easel.stage.refresh(editor, viewing);
        let mut anew = Stage::default();
        anew.refresh(editor, viewing);
        assert!(easel.stage.scene() == anew.scene(), "{what}");
    };
    easel.run(&["faces-bulges"]);
    check(&mut easel, "nothing changed");
    // The same edge twice, far apart, and then once again.
    easel.select(&[7]).run(&["copy", "paste"]);
    check(&mut easel, "pasted");
    easel.run(&["undo"]);
    check(&mut easel, "pasted and taken back");
    easel.select(&[7, 801]).run(&["delete"]);
    check(&mut easel, "without two edges");
    easel.run(&["undo", "faces-own"]);
    check(&mut easel, "with them again");
}

/// A bent wall, a file, a surface with a picture, and what only measures.
fn furnished() -> Easel {
    let bent = |at: i32| (at - 5) * (at - 5) / 2;
    let wall = (0..10).flat_map(|at: i32| {
        let ([y, below], [z, behind]) = ([4 * at - 20, 4 * at - 16], [bent(at), bent(at + 1)]);
        [
            format!("4 16 -20 {y} {z} -20 {below} {behind} 0 {below} {behind} 0 {y} {z}"),
            format!("5 24 -20 {below} {behind} 0 {below} {behind} -20 {y} {z} -20 {} {}", below + 4, bent(at + 2)),
            format!("2 24 0 {y} {z} 0 {below} {behind}"),
        ]
    });
    let rest = [
        "1 4 14 -14 0 .5 0 0 0 .5 0 0 0 .5 box.dat".to_owned(),
        "0 !TEXMAP START PLANAR 6 4 0 22 4 0 6 20 0 a.png".to_owned(),
        square("16", 14, 12, 0),
        "0 !TEXMAP END".to_owned(),
        "0 !LPE DISTANCE 24 4 -20 0 26 20 0".to_owned(),
    ];
    let text = [vec!["0 BFC CERTIFY CCW".to_owned()], wall.collect(), rest.to_vec()].concat().join("\n");
    let mut easel = Easel::of(Bench::new(&text).with_file("box.dat", &square("16", 0, 0, 0)));
    let picture = ldraw::read_data(RED_PICTURE, Default::default()).unwrap();
    easel.bench.editor.update_library(|library| library.fill(FileKey::new(Layer::Beside, "a.png"), &picture));
    easel.run(&["show-light", "show-smooth", "show-points"]);
    easel
}

fn carried(easel: &mut Easel, by: &Placement<Decimal>) {
    easel.bench.editor.drag(by).unwrap();
}

fn turned(angle: f64, offset: [i32; 3]) -> Placement<Decimal> {
    let [x, y, z] = offset;
    Placement { matrix: Matrix::rotation(Vector::AXES[2], angle).to(), offset: at(x, y, z) }
}

#[test]
fn what_is_carried_looks_as_if_it_was_painted_where_it_is() {
    let all: Vec<usize> = (1..=30).chain([31, 33, 35]).collect();
    let edges: Vec<usize> = (0..10).map(|at| 3 * at + 3).collect();
    let some = vec![7, 8, 9, 10, 11, 12];
    let large = Placement { matrix: Matrix::scale(at(2, 2, 2)), offset: at(4, 0, 0) };
    let mirrored = Placement { matrix: Matrix::scale(at(-1, 1, 1)), offset: at(0, 0, 0) };
    let places = [turned(0.0, [8, -4, 0]), turned(30.0, [2, 0, 0]), large, mirrored];
    for neighbours in [false, true] {
        for lines in [&all, &edges, &some] {
            // Only this style shows nothing that sets apart what comes along, so that the picture stays when it is let go.
            for style in ["faces-real", "faces-own", "faces-sides", "faces-random", "faces-bulges"] {
                for by in &places {
                    let what = format!("{style} {neighbours} {} {by:?}", lines.len());
                    let mut easel = furnished();
                    easel.bench.viewing.handling.takes_neighbours = neighbours;
                    // Crowded lines are thinner, and how crowded they are depends on the box around them.
                    easel.camera.scale = 4.0;
                    easel.run(&[style]).select(lines).draw();
                    easel.bench.editor.grab(&easel.bench.viewing).unwrap();
                    carried(&mut easel, &turned(0.0, [1, 0, 0]));
                    easel.draw();
                    carried(&mut easel, by);
                    let (held, size) = (easel.draw(), easel.stage.size().unwrap());
                    easel.bench.editor.release();
                    let after = easel.draw();
                    let mut anew = Easel { stage: Stage::default(), ..easel };
                    let picture = anew.draw();
                    assert!(after.0 == picture.0, "let go: {what}");
                    let is_marked = neighbours && lines.len() < all.len() && style != "faces-real";
                    // How thin crowded lines are depends on the box of their batch, which is larger while it is turned.
                    // Nothing else may differ.
                    let differ = held.0.pixels.chunks(4).zip(picture.0.pixels.chunks(4));
                    let differ = differ.filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 12)).count();
                    assert!(is_marked || differ <= 3, "{differ} pixels while carried: {what}");
                    let off = size.iter().zip(anew.stage.size().unwrap()).map(|(a, b)| (a - b).abs());
                    assert!(off.fold(0.0, f64::max) < 1e-4, "{what}");
                }
            }
        }
    }
}

#[test]
fn what_is_carried_keeps_its_models() {
    // Long enough for several chunks, with an edge after each surface.
    let text = (0..1500).map(|at| format!("{}\n2 24 {at} 0 0 {at} 9 0", square("16", at, 0, 0)));
    let text = text.collect::<Vec<_>>().join("\n");
    let everything: Vec<usize> = (0..3000).collect();
    let edges: Vec<usize> = (0..1500).map(|at| 2 * at + 1).collect();
    for (lines, all_stay) in [(everything, true), (edges, false)] {
        let mut easel = Easel::new(&text);
        easel.select(&lines);
        let models = |easel: &mut Easel| -> Vec<_> {
            let Bench { editor, viewing } = &easel.bench;
            easel.stage.refresh(editor, viewing);
            easel.stage.scene().instances.iter().map(|instance| Arc::clone(&instance.model)).collect()
        };
        let same =
            |a: &[Arc<Model>], b: &[Arc<Model>]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| Arc::ptr_eq(a, b));
        let before = models(&mut easel);
        easel.bench.editor.grab(&easel.bench.viewing).unwrap();
        assert!(same(&before, &models(&mut easel)), "taking hold changes nothing");
        carried(&mut easel, &turned(0.0, [1, 0, 0]));
        let first = models(&mut easel);
        assert!(first.len() > 3);
        assert_eq!(same(&before, &first), all_stay, "whole chunks are taken over");
        for by in [turned(0.0, [5, 2, 0]), turned(30.0, [0, 0, 7]), Placement::IDENTITY] {
            carried(&mut easel, &by);
            assert!(same(&first, &models(&mut easel)), "{by:?}");
        }
        easel.bench.editor.put_back();
        let back = models(&mut easel);
        assert_eq!(same(&before, &back), all_stay, "put back");
    }
}

#[test]
fn parts_that_ask_for_too_much_are_drawn_without_it() {
    // Thousands of folds around one point are no round surface.
    let fan = |at: i32| {
        let [a, b, c] = [at - 1, at, at + 1].map(|at| format!("{at} 10 {}", at % 5));
        format!("3 16 0 0 0 {a} {b}\n5 24 0 0 0 {b} {a} {c}")
    };
    Easel::new(&(0..2000).map(fan).collect::<Vec<_>>().join("\n")).draw();

    // Each file uses the next one often: there would be millions.
    let mut bench = Bench::new(&format!("1 16 0 0 0 1 0 0 0 1 0 0 0 1 0.dat\n{}", square("4", 0, 0, 0)));
    let uses = |at: usize| format!("1 16 0 0 0 1 0 0 0 1 0 0 0 1 {}.dat\n", at + 1).repeat(10);
    for at in 0..7 {
        bench = bench.with_file(&format!("{at}.dat"), &uses(at));
    }
    let mut easel = Easel::of(bench.with_file("7.dat", &square("4", 0, 0, 0)));
    easel.after(&["faces-own"]).is(0.0, 0.0, RED);
    assert!(easel.stage.scene().instances.len() < 10);
}

#[test]
fn only_the_part_itself_decides_how_large_it_is_shown() {
    let size = |text: &str| {
        let mut easel = Easel::new(text);
        let picture = ldraw::read_data(RED_PICTURE, Default::default()).unwrap();
        easel.bench.editor.update_library(|library| library.fill(FileKey::new(Layer::Beside, "a.png"), &picture));
        easel.draw();
        easel.stage.fitting(Camera::FRONT, [100.0, 80.0], &[])
    };
    let alone = square("4", 0, 0, 0);
    assert_eq!(size(&format!("{alone}\n0 !LPE PNG 0 0 0 0 0 0 500 500 a.png")).scale, size(&alone).scale);
    assert_eq!(size("0 !LPE VERTEX 500 400 0").centre, Vector([500.0, 400.0, 0.0]), "a point alone is seen too");
}

#[test]
fn a_view_of_another_part_shows_nothing_of_the_one_that_is_worked_on() {
    let mut bench = Bench::new(&square("4", 0, 0, 0));
    let first = bench.editor.part().unwrap().id();
    bench.run("two-views");
    bench.editor.open("b.dat", None, Document::parse(&square("4", 0, 0, 0)));
    let second = bench.editor.part().unwrap().id();
    let Bench { editor, viewing } = &mut bench;
    viewing.eyes[0].part = Some(first);
    viewing.eyes[1].part = Some(second);
    viewing.active = 1;
    let mut adding = Adding::new(Addition::Shape(ShapeKind::Line));
    (adding.points, adding.next) = (vec![at(0, 0, 0)], Some(at(9, 9, 0)));
    viewing.adding = Some(adding);
    let mut stages = editor::Stages::default();
    stages.refresh(editor, viewing);
    let frame = Frame { camera: Camera::FRONT, area: Area { x: 0.0, y: 0.0, width: 100.0, height: 80.0 } };
    let own = |eye| stages.show(viewing, &THEME, eye, frame).unwrap().view.own.len();
    assert_eq!([own(0), own(1)], [0, 1]);
}
