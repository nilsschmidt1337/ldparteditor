//! The handles: how they look, which one the pointer touches, and what dragging them does.
#![allow(clippy::unwrap_used, reason = "a test may stop")]

mod common;

use common::{at, number};
use decimal::Decimal;
use editor::{Act, Form, Handle, HandleLook, Handles, Handling, Role, Sketch};
use ldraw::Point;
use mesh::{Matrix, Placement, Vector};
use tools::{Axes, Motion, Snap, SnapValue};
use viewport::{Area, Camera, Frame};

const AREA: Area = Area { x: 0.0, y: 0.0, width: 600.0, height: 600.0 };
const FRONT: Frame = Frame { camera: Camera { scale: 10.0, ..Camera::FRONT }, area: AREA };
const X: Axes = Axes([true, false, false]);
const XY: Axes = Axes([true, true, false]);

/// Seen from a corner, so that all axes can be seen.
fn corner(scale: f64) -> Frame {
    Frame { camera: Camera { scale, ..Camera::turned(35.0, 25.0) }, area: AREA }
}

fn handles(act: Act, frame: Frame) -> Handles {
    Handles::new(Placement::IDENTITY, act, frame, &Handling::default())
}

/// How many lines, surfaces, dots and letters there are.
fn forms(sketches: &[Sketch]) -> [usize; 4] {
    let count = |is: fn(&Form) -> bool| sketches.iter().filter(|sketch| is(&sketch.form)).count();
    [
        count(|form| matches!(form, Form::Line { .. })),
        count(|form| matches!(form, Form::Area(_))),
        count(|form| matches!(form, Form::Dot { .. })),
        count(|form| matches!(form, Form::Words { .. })),
    ]
}

/// Where the end of an arrow is.
fn head(sketches: &[Sketch], letter: &str) -> [f64; 2] {
    let found = sketches.iter().find_map(|sketch| match &sketch.form {
        Form::Words { at, words } if words == letter => Some(*at),
        _ => None,
    });
    found.unwrap()
}

fn plain(sketches: &Handles) -> Vec<Sketch> {
    sketches.sketches(None, Axes::NONE)
}

/// The place that a unit along a direction has on the screen, seen from the middle.
fn shown(frame: &Frame, direction: Vector) -> [f64; 2] {
    let [x, y, _] = (frame.project(direction) - frame.project(Vector::ZERO)).0;
    [x, y]
}

/// proves: INT-039 INT-040 INT-041 GEB-063
#[test]
fn every_mode_has_its_own_handles_of_the_same_size_at_every_zoom() {
    // The dots are the heads of the arrows and the middle with its outline.
    assert_eq!(forms(&plain(&handles(Act::Select, corner(10.0)))), [0; 4]);
    assert_eq!(forms(&plain(&handles(Act::Move, corner(10.0)))), [3, 3, 5, 3]);
    assert_eq!(forms(&plain(&handles(Act::Rotate, corner(10.0)))), [4, 0, 2, 0]);
    assert_eq!(forms(&plain(&handles(Act::Scale, corner(10.0)))), [3, 6, 2, 3]);
    assert_eq!(forms(&plain(&handles(Act::All, corner(10.0)))), [7, 3, 5, 6], "without the squares for two axes");
    for act in [Act::Move, Act::Rotate, Act::Scale, Act::All] {
        assert_eq!(plain(&handles(act, corner(0.1))), plain(&handles(act, corner(900.0))));
    }
    let move_ = plain(&handles(Act::Move, FRONT));
    assert_eq!(forms(&move_), [2, 1, 4, 2], "the axis that points at the viewer isn't drawn");
    assert_eq!(head(&move_, "X"), [368.0, 300.0]);
    assert_eq!(head(&move_, "Y"), [300.0, 368.0]);
}

/// proves: RND-067
#[test]
fn handles_point_along_the_pivot_or_along_the_part() {
    let turned = Placement { matrix: Matrix([at(0, 1, 0), at(-1, 0, 0), at(0, 0, 1)]), offset: at(1, 0, 0) };
    let own = Handles::new(turned, Act::Move, FRONT, &Handling::default());
    let global = Handles::new(turned, Act::Move, FRONT, &Handling { is_global: true, ..Handling::default() });
    assert_eq!(head(&plain(&own), "X"), [310.0, 232.0]);
    assert_eq!(head(&plain(&global), "X"), [378.0, 300.0]);
    let drag = |handles: &Handles| {
        let motion = handles.motion(Handle::Move(X), [310.0, 300.0], [330.0, 290.0], &Snap::default());
        motion.placement(handles.pivot()).offset
    };
    assert_eq!(drag(&own), at(0, -1, 0), "it moves as the handles are drawn");
    assert_eq!(drag(&global), at(2, 0, 0));
}

/// proves: RND-068
#[test]
fn the_handle_under_the_pointer_is_held_and_chosen_axes_go_first() {
    let handles = handles(Act::Move, FRONT);
    assert_eq!(handles.at(350.0, 313.0), Some(Handle::Move(X)));
    assert_eq!(handles.at(350.0, 285.0), None, "too far away");
    assert_eq!(handles.at(325.0, 325.0), Some(Handle::Move(XY)));
    let roles = |touched, keys| {
        let sketches = handles.sketches(touched, keys);
        let role = |letter| {
            let place = head(&sketches, letter);
            let head = |form: &Form| matches!(form, Form::Dot { at, .. } if *at == place);
            sketches.iter().find(|sketch| head(&sketch.form)).unwrap().role
        };
        [role("X"), role("Y")]
    };
    assert_eq!(roles(None, Axes::NONE), [Role::Handle(0), Role::Handle(1)]);
    assert_eq!(roles(Some(Handle::Move(X)), Axes::NONE), [Role::Grip, Role::Handle(1)]);
    assert_eq!(roles(Some(Handle::Move(X)), Axes([false, true, false])), [Role::Quiet, Role::Grip]);
    let both = Handle::Move(X).joined(Handle::Move(Axes::only(1)));
    assert_eq!((both, roles(Some(both), Axes::NONE)), (Handle::Move(XY), [Role::Grip; 2]));
    assert_eq!(
        Handle::Turn(Axes::only(1)).joined(Handle::Turn(Axes::only(0))),
        Handle::Turn(Axes::only(1)),
        "rings don't work together"
    );
}

/// proves: RND-069 RND-070
#[test]
fn every_part_of_the_handles_can_be_thicker() {
    let look = HandleLook { line: 2.0, head: 1.5, middle: 0.5, ..HandleLook::default() };
    let sketches = |look| {
        let handling = Handling { look, ..Handling::default() };
        plain(&Handles::new(Placement::IDENTITY, Act::Move, FRONT, &handling))
    };
    let sizes = |sketches: &[Sketch]| {
        let sizes = sketches.iter().filter_map(|sketch| match sketch.form {
            Form::Line { width, .. } => Some(width),
            Form::Dot { radius, .. } => Some(radius),
            _ => None,
        });
        sizes.collect::<Vec<_>>()
    };
    assert_eq!(sizes(&sketches(HandleLook::default())), [2.5, 10.0, 2.5, 10.0, 5.5, 4.0]);
    assert_eq!(sizes(&sketches(look)), [5.0, 15.0, 5.0, 15.0, 3.5, 2.0]);
    assert_eq!(sizes(&sketches(HandleLook { all: 2.0, ..look })), [10.0, 30.0, 10.0, 30.0, 5.5, 4.0]);
    assert_eq!(serde_json::from_str::<HandleLook>("{}").unwrap(), HandleLook::default());
    let of = |act, look| {
        let handling = Handling { look, ..Handling::default() };
        plain(&Handles::new(Placement::IDENTITY, act, FRONT, &handling))
    };
    let rings = |look| sizes(&of(Act::Rotate, look)).iter().filter(|size| **size == 7.5).count();
    assert_eq!(rings(HandleLook { ring: 3.0, ..HandleLook::default() }), 3);
    assert_eq!(rings(HandleLook { outer: 3.0, ..HandleLook::default() }), 1);
    let boxes = |look| {
        let widths = of(Act::Scale, look).into_iter().filter_map(|sketch| match sketch.form {
            Form::Area(corners) => Some(corners[1][0] - corners[0][0]),
            _ => None,
        });
        widths.filter(|width| *width == 36.0).count()
    };
    assert_eq!(boxes(HandleLook { box_size: 2.0, ..HandleLook::default() }), 2);
    let stored = r#"{"viewing": {"handling": {"look": {"line": -4.0, "head": 1e300}}}}"#;
    let look = serde_json::from_str::<editor::Settings>(stored).unwrap().viewing.handling.look;
    assert_eq!((look.line, look.head), (0.1, 10.0), "as far as they make sense");
}

/// proves: GEB-064
#[test]
fn moving_follows_the_pointer_along_the_axis_in_whole_steps() {
    let frame = corner(7.0);
    let handles = handles(Act::Move, frame);
    let snap = Snap::default();
    for axis in 0..3 {
        let [x, y] = shown(&frame, Vector::AXES[axis]);
        let start = [400.0, 210.0];
        // Ten units along the axis, and some way across it, which doesn't count.
        let end = [start[0] + 10.003 * x - 50.0 * y, start[1] + 10.003 * y + 50.0 * x];
        let motion = handles.motion(Handle::Move(Axes::only(axis)), start, end, &snap);
        let ten = Vector::AXES[axis] * Decimal::new(10, 0);
        assert_eq!(motion, Motion::Move(ten));
        let back = handles.motion(Handle::Move(Axes::only(axis)), end, start, &snap);
        assert_eq!(back, Motion::Move(-ten), "back is as far as forth");
    }
    let [a, b] = [0, 2].map(|axis| shown(&frame, Vector::AXES[axis]));
    let end = [0, 1].map(|at| 300.0 + 3.0 * a[at] - 2.0 * b[at]);
    let plane = handles.motion(Handle::Move(Axes::without(1)), [300.0; 2], end, &snap);
    assert_eq!(plane, Motion::Move(at(3, 0, -2)));
    let all = handles.motion(Handle::Move(Axes::ALL), [300.0; 2], [340.0, 270.0], &snap);
    let moved = shown(&frame, all.placement(&Placement::IDENTITY).offset.real());
    assert!((moved[0] - 40.0).abs() < 0.2 && (moved[1] + 30.0).abs() < 0.2, "under the pointer: {moved:?}");
}

/// proves: GEB-064
#[test]
fn an_axis_that_points_at_the_viewer_moves_with_the_pointer_up_and_down() {
    let handles = handles(Act::Move, FRONT);
    let motion = |handle, to| handles.motion(handle, [300.0; 2], to, &Snap::default());
    assert_eq!(motion(Handle::Move(Axes::only(2)), [900.0, 250.0]), Motion::Move(at(0, 0, 5)));
    assert_eq!(motion(Handle::Move(Axes::without(1)), [320.0, 250.0]), Motion::Move(at(2, 0, 0)));
}

/// proves: GEB-064 INT-040
#[test]
fn rings_turn_with_the_pointer() {
    let snap = Snap::default();
    let turned = |frame: Frame, handle: Handle, from: Vector, to: Vector| {
        let place = |direction| shown(&frame, direction).map(|value| 300.0 + value);
        handles(Act::Rotate, frame).motion(handle, place(from), place(to), &snap)
    };
    // From one axis to the next, seen from any side.
    for frame in
        [corner(9.0), FRONT, Frame { camera: Camera { scale: 9.0, ..Camera::turned(150.0, -50.0) }, area: AREA }]
    {
        for axis in 0..3 {
            let [from, to] = [1, 2].map(|step| Vector::AXES[(axis + step) % 3]);
            if frame.away().dot(Vector::AXES[axis]).abs() < 0.2 {
                continue;
            }
            let motion = turned(frame, Handle::Turn(Axes::only(axis)), from * 6.0, to * 2.0);
            assert_eq!(motion, Motion::Turn(Axes::only(axis), number("90")));
            let there = motion.placement(&Placement::IDENTITY) * from.to();
            assert_eq!(there, to.to::<Decimal>(), "what was at one axis is at the next one");
        }
    }
    let right = Vector([1.0, 0.0, 0.0]);
    let steps = turned(FRONT, Handle::Turn(Axes::only(2)), right, Vector([1.0, 0.45, 0.0]));
    assert_eq!(steps, Motion::Turn(Axes::only(2), number("22.5")), "24 degrees are two steps");
    let beside = turned(FRONT, Handle::Turn(Axes::only(2)), right, Vector([-1.0, 0.02, 0.0]));
    assert_eq!(beside, Motion::Turn(Axes::only(2), number("180")), "nobody can point exactly at the other side");
    let roll = turned(FRONT, Handle::Turn(Axes::ALL), right, Vector([0.0, 1.0, 0.0]));
    let there = roll.placement(&Placement::IDENTITY) * at(1, 0, 0);
    assert_eq!(there, at(0, 1, 0), "the outer ring turns what is seen as well");
    // Seen from its edge, the front of the ring follows the pointer.
    let motion = handles(Act::Rotate, FRONT).motion(Handle::Turn(Axes::only(1)), [300.0; 2], [320.0, 300.0], &snap);
    let front = -FRONT.away();
    let moved = motion.placement(&Placement::IDENTITY).matrix.to::<f64>() * front;
    assert!(moved[0] > 0.1, "to the right: {moved:?}");
}

/// proves: GEB-064 GEB-074
#[test]
fn scaling_goes_in_whole_steps_or_by_a_length() {
    let handles = handles(Act::Scale, FRONT);
    let mut snap = Snap::default();
    let scale = |snap: &Snap, to| match handles.motion(Handle::Scale(X), [368.0, 300.0], [to, 500.0], snap) {
        Motion::Scale(X, factor) => factor,
        other => panic!("{other:?}"),
    };
    assert_eq!([368.0, 376.0, 384.0].map(|to| scale(&snap, to)), ["1", "1.1", "1.21"].map(number));
    assert_eq!(scale(&snap, 360.0) * number("1.1"), Decimal::ONE);
    snap.set(SnapValue::Scale, Decimal::ONE);
    assert_eq!(scale(&snap, 600.0), Decimal::ONE, "a step of 1 never scales");
    snap.set(SnapValue::Length, number("4"));
    snap.set(SnapValue::Shift, Decimal::ONE);
    assert_eq!([402.0, 334.0, -900.0].map(|to| scale(&snap, to)), ["1.5", "0.5", "0.25"].map(number));
    let by = Motion::Scale(X, number("1.5"));
    snap.follow(&by);
    assert_eq!((snap.length, snap.steps().scale), (Some(number("6")), Decimal::ONE), "the usual step stays");
    let placement = by.placement(&Placement::at(at(2, 2, 2)));
    assert_eq!(placement * at(4, 4, 4), at(5, 4, 4), "seen from the pivot");
}

/// proves: GEB-066
#[test]
fn moving_across_the_picture_is_straight_or_diagonal() {
    let handles = handles(Act::Select, FRONT);
    let moved = |to| {
        let motion = handles.motion(Handle::Pan, [300.0; 2], to, &Snap::default());
        motion.placement(&Placement::IDENTITY).offset
    };
    assert_eq!(moved([350.0, 320.0]), at(5, 0, 0));
    assert_eq!(moved([310.0, 250.0]), at(0, -5, 0));
    assert_eq!(moved([350.0, 345.0]), Vector([number("5"), number("4.5"), Decimal::ZERO]));
    assert_eq!(moved([300.05, 300.0]), Point::ZERO, "nothing below a step");
    assert_eq!(forms(&plain(&handles)), [0; 4]);
}

#[test]
fn people_read_what_a_movement_does() {
    let motions = [
        Motion::Move(Vector(["1.5", "0", "-2"].map(number))),
        Motion::Turn(X, number("22.5")),
        Motion::Scale(XY, number("1.1")),
        Motion::Pan(at(3, 4, 0)),
    ];
    assert_eq!(motions.map(|motion| motion.to_string()), ["X +1.5  Z -2", "22.5°", "110%", "5"]);
}
