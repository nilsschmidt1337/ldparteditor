use mesh::{Matrix, Vector};
use serde::{Deserialize, Serialize};

use crate::{Area, Camera, Frame};

/// How many pixels of the page one unit has at the usual size, which the original calls 1 %.
pub const USUAL_SCALE: f64 = 10.0;
/// The smallest and the largest number of pixels for one unit.
const SCALES: [f64; 2] = [0.1, 100_000.0];
/// How many steps make something ten times as large.
const STEPS: f64 = 10.0;

/// The largest step for turning around a single axis, in degrees.
const MOST: f64 = 22.5;
/// Where up is in a part.
const UP: Vector<f64> = Vector([0.0, -1.0, 0.0]);
/// What is less upside down than this is seen from straight above or below.
const LEVEL: f64 = 1e-9;
/// How far [`SteeringKind::Orbit`] turns with each pixel in every view, in degrees.
const PER_PIXEL: f64 = 0.4;

/// How the pointer moves a camera while it is dragged. It always counts from where the drag began, so small errors
/// can't add up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Steering {
    /// The camera when the drag began.
    pub camera: Camera,
    /// Where the drag began, in pixels from the corner of the view.
    pub start: [f64; 2],
    /// What it does.
    pub kind: SteeringKind,
}

/// What dragging does to a camera.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SteeringKind {
    /// Turns it freely, around the axes that the screen has when it begins.
    Turn,
    /// Turns it around the upright axis of the part and the level one of the screen, so that nothing tips over.
    Orbit,
    /// Moves it.
    Pan,
}

/// Keys that are held while something is dragged.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Held {
    /// The key Shift.
    pub shift: bool,
    /// The key Control, or Command.
    pub control: bool,
    /// The key Alt.
    pub alt: bool,
}

impl Steering {
    /// The camera when the pointer is here. What this kind of dragging doesn't change stays as it is `now`. `step` is
    /// for turning around a single axis, in degrees.
    pub fn camera(&self, now: Camera, [x, y]: [f64; 2], area: Area, held: Held, step: f64) -> Camera {
        let (right, down) = (x - self.start[0], y - self.start[1]);
        match self.kind {
            SteeringKind::Pan => {
                let (right, down) = (if held.shift { 0.0 } else { right }, if held.control { 0.0 } else { down });
                Camera { centre: self.camera.centre, ..now }.panned(right, down)
            }
            SteeringKind::Turn | SteeringKind::Orbit => {
                let [across, along, away] = self.camera.orientation.0;
                let snapped = |degrees: f64| {
                    if step > 0.0 { (degrees / step.min(MOST)).trunc() * step.min(MOST) } else { degrees }
                };
                let is_free = self.kind == SteeringKind::Turn;
                let (upright, [sideways, forwards]) = if is_free {
                    (along, [180.0 * right / area.width.max(1.0), 180.0 * down / area.height.max(1.0)])
                } else {
                    // What is upside down turns the other way under the same hand.
                    let is_over = along.dot(UP) < -LEVEL;
                    (UP, [if is_over { -right } else { right }, down].map(|pixels| pixels * PER_PIXEL))
                };
                // The camera goes the other way than what it sees.
                let turn = if held.control {
                    // Counted from the left as in the original, because that decides where the steps are after a full turn.
                    let angle = |[x, y]: [f64; 2]| (area.height / 2.0 - y).atan2(area.width / 2.0 - x).to_degrees();
                    Matrix::rotation(away, -snapped(angle([x, y]) - angle(self.start)))
                } else if held.alt {
                    Matrix::rotation(upright, -snapped(sideways))
                } else if held.shift {
                    Matrix::rotation(across, -snapped(forwards))
                } else if is_free {
                    Matrix::rotation(across, -forwards) * Matrix::rotation(along, -sideways)
                } else {
                    Matrix::rotation(UP, -sideways) * Matrix::rotation(across, -forwards)
                };
                Camera { orientation: self.camera.orientation, ..now }.rotated(turn)
            }
        }
    }
}

/// The same camera some steps nearer, or farther away if there are less than 0, around the middle of the picture. A
/// camera beyond the limits, as for a very large part, can only come back.
pub fn zoomed(camera: Camera, steps: f64) -> Camera {
    let [least, most] = [SCALES[0].min(camera.scale), SCALES[1].max(camera.scale)];
    Camera { scale: (camera.scale * 10_f64.powf(steps / STEPS)).clamp(least, most), ..camera }
}

/// The same, but around a point of the picture.
pub fn zoomed_at(frame: &Frame, steps: f64, [x, y]: [f64; 2]) -> Camera {
    let Frame { camera, .. } = *frame;
    camera.zoomed(zoomed(camera, steps).scale / camera.scale, frame, x, y)
}

/// How many steps make something so many times as large.
pub fn steps_of(factor: f64) -> f64 {
    STEPS * factor.log10()
}

/// How deep the places at the borders of a view are that move the picture, and how far they reach to both sides of the
/// middle of a border, in pixels.
const BORDER: [f64; 2] = [25.0, 75.0];

/// Where the picture goes while the pointer rests at this place of a view: towards the border that it is at, as a
/// direction to the right and down.
pub fn border(area: Area, [x, y]: [f64; 2]) -> Option<[f64; 2]> {
    let [depth, reach] = BORDER;
    let is_middle = |at: f64, size: f64| (at - size / 2.0).abs() <= reach;
    let side = |at: f64, size: f64| match at {
        at if (0.0..=depth).contains(&at) => Some(-1.0),
        at if (size - depth..=size).contains(&at) => Some(1.0),
        _ => None,
    };
    let across = side(x, area.width).filter(|_| is_middle(y, area.height)).map(|right| [right, 0.0]);
    across.or_else(|| side(y, area.height).filter(|_| is_middle(x, area.width)).map(|down| [0.0, down]))
}

/// The camera on the shortest way from one to another, after this part of the way, from 0 to 1.
pub fn between(from: &Camera, to: &Camera, part: f64) -> Camera {
    if part >= 1.0 {
        return *to;
    }
    let turn = Matrix::from_columns(to.orientation.0) * from.orientation;
    let [x, y, z] = turn.0;
    let angle = ((x[0] + y[1] + z[2] - 1.0) / 2.0).clamp(-1.0, 1.0).acos().to_degrees();
    let axis = if angle < 179.0 {
        Vector([z[1] - y[2], x[2] - z[0], y[0] - x[1]])
    } else {
        // Half a turn: the axis is what doesn't change its direction.
        let stays = [0, 1, 2].map(|at| turn.columns()[at] + Vector::AXES[at]);
        stays.into_iter().fold(Vector::ZERO, |most, next| if next.length() > most.length() { next } else { most })
    };
    // Every moment makes it as many times as large as the one before.
    let scale = from.scale * (to.scale / from.scale).powf(part);
    Camera { scale, centre: from.centre.toward(to.centre, part), ..*from }.rotated(Matrix::rotation(axis, angle * part))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Viewpoint;

    const AREA: Area = Area { x: 0.0, y: 0.0, width: 400.0, height: 200.0 };

    fn dragged(kind: SteeringKind, to: [f64; 2], held: Held, step: f64) -> Frame {
        let start = Steering { camera: Camera::FRONT, start: [200.0, 100.0], kind };
        Frame { camera: start.camera(start.camera, to, AREA, held, step), area: AREA }
    }

    fn near(found: Vector<f64>, expected: [f64; 3]) {
        let distance = (found - Vector(expected)).length();
        assert!(distance < 1e-9, "{found:?} instead of {expected:?}");
    }

    const TOWARDS_VIEWER: Vector<f64> = Vector([0.0, 0.0, -1.0]);
    const NOTHING_HELD: Held = Held { shift: false, control: false, alt: false };

    /// proves: RND-047
    #[test]
    fn the_whole_view_is_half_a_turn_and_the_front_follows_the_pointer() {
        let side = dragged(SteeringKind::Turn, [400.0, 100.0], NOTHING_HELD, 11.25);
        near(side.project(TOWARDS_VIEWER), [201.0, 100.0, 0.0]);
        let below = dragged(SteeringKind::Turn, [200.0, 200.0], NOTHING_HELD, 11.25);
        near(below.project(TOWARDS_VIEWER), [200.0, 101.0, 0.0]);
        // First up and down, then to the side, as the original does.
        let both = dragged(SteeringKind::Turn, [400.0, 200.0], NOTHING_HELD, 11.25);
        near(both.project(TOWARDS_VIEWER), [200.0, 101.0, 0.0]);
        near(both.project(Vector([0.0, 1.0, 0.0])), [199.0, 100.0, 0.0]);
    }

    #[test]
    fn an_orbit_keeps_the_part_upright_and_forgets_the_way() {
        let from = Viewpoint::FrontTopRight.camera(1.0);
        let orbit = |camera, to: [f64; 2]| {
            let steering = Steering { camera, start: [0.0, 0.0], kind: SteeringKind::Orbit };
            Frame { camera: steering.camera(camera, to, AREA, NOTHING_HELD, 11.25), area: AREA }
        };
        for right in [-700.0, -90.0, 3.0, 200.0, 450.0] {
            let [x, y, _] = orbit(from, [right, 40.0]).project(UP).0;
            assert!((x - 200.0).abs() < 1e-9 && y < 100.0, "up is straight up after {right} pixels");
        }
        // The front goes where the pointer goes, however far it went to the side before.
        for right in [0.0, 225.0, 450.0] {
            let nearest = |frame: Frame| frame.camera.centre - frame.away();
            let before = orbit(from, [right, 0.0]);
            let after = orbit(from, [right, 10.0]);
            let [x, y, _] = after.project(nearest(before)).0;
            assert!((x - 200.0).abs() < 1e-9 && y > 100.0, "it goes down after {right} pixels to the side");
        }
        let there = orbit(from, [120.0, -35.0]).camera;
        let back = orbit(there, [-120.0, 35.0]).camera;
        back.orientation.0.into_iter().zip(from.orientation.0).for_each(|(axis, wanted)| near(axis, wanted.0));
        // As far to the side as up and down, whatever the shape of the view.
        let turned = |to| orbit(Camera::FRONT, to).away().dot(Camera::FRONT.orientation[2]);
        assert!((turned([50.0, 0.0]) - turned([0.0, 50.0])).abs() < 1e-12);
        assert!((turned([50.0, 0.0]) - 20_f64.to_radians().cos()).abs() < 1e-12);
    }

    #[test]
    fn what_is_seen_upside_down_follows_the_pointer_too() {
        for pitch in [0.0, 90.0, 170.0] {
            let camera = Camera::turned(30.0, pitch);
            let steering = Steering { camera, start: [0.0, 0.0], kind: SteeringKind::Orbit };
            let frame = Frame { camera: steering.camera(camera, [5.0, 0.0], AREA, NOTHING_HELD, 11.25), area: AREA };
            // Seen from straight above, what is below the middle is what follows.
            let near = if pitch == 90.0 { camera.orientation[1] * -1.0 } else { camera.orientation[2] * -1.0 };
            assert!(frame.project(near)[0] > 200.0, "at {pitch}");
        }
    }

    #[test]
    fn a_point_stays_where_it_is_while_everything_grows_within_limits() {
        let frame = Frame { camera: Camera::turned(20.0, 30.0), area: AREA };
        let at = [320.0, 40.0];
        let point = frame.unproject(at[0], at[1]);
        for steps in [3.0, -8.0, 500.0, -500.0] {
            let after = Frame { camera: zoomed_at(&frame, steps, at), ..frame };
            assert_eq!(after.place(point).map(f64::round), at);
            assert_eq!(after.camera.scale, zoomed(frame.camera, steps).scale);
        }
        assert!((steps_of(10.0) - 10.0).abs() < 1e-12);
    }

    /// proves: RND-048
    #[test]
    fn held_keys_turn_around_one_axis_in_steps() {
        let held = |shift, control, alt| Held { shift, control, alt };
        let orientation = |to, held| dragged(SteeringKind::Turn, to, held, 30.0).camera.orientation;
        // 40 of 400 pixels are 18 degrees, 90 are 40.5, and no step is larger than 22.5.
        assert_eq!(orientation([240.0, 190.0], held(false, false, true)), Camera::FRONT.orientation);
        let expected = Camera::FRONT.rotated(Matrix::rotation(Vector([0.0, -1.0, 0.0]), -22.5)).orientation;
        assert_eq!(orientation([290.0, 190.0], held(false, false, true)), expected);
        assert_eq!(orientation([290.0, 190.0], held(true, false, true)), expected, "Alt wins over Shift");
        let expected = Camera::FRONT.rotated(Matrix::rotation(Vector([1.0, 0.0, 0.0]), -22.5)).orientation;
        assert_eq!(orientation([300.0, 140.0], held(true, false, false)), expected);
        let from = Steering { camera: Camera::FRONT, start: [300.0, 100.0], kind: SteeringKind::Turn };
        let rolled =
            Frame { camera: from.camera(from.camera, [200.0, 150.0], AREA, held(true, true, true), 30.0), area: AREA };
        near(rolled.project(Vector([1.0, 0.0, 0.0])), [200.0, 101.0, 0.0]);
    }

    /// proves: RND-049
    #[test]
    fn the_part_moves_with_the_pointer() {
        let held = |shift, control| Held { shift, control, alt: false };
        let origin = |held| dragged(SteeringKind::Pan, [230.0, 60.0], held, 11.25).project(Vector::ZERO);
        near(origin(held(false, false)), [230.0, 60.0, 0.0]);
        near(origin(held(true, false)), [200.0, 60.0, 0.0]);
        near(origin(held(false, true)), [230.0, 100.0, 0.0]);
    }

    /// proves: RND-051
    #[test]
    fn ten_steps_make_it_ten_times_as_large_within_limits() {
        let usual = Camera { scale: USUAL_SCALE, ..Camera::FRONT };
        assert!((zoomed(usual, 1.0).scale - 12.589_254_117_941_675).abs() < 1e-12);
        assert!((zoomed(usual, -10.0).scale - 1.0).abs() < 1e-12);
        assert_eq!(zoomed(usual, 41.0).scale, 100_000.0);
        assert_eq!(zoomed(usual, -21.0).scale, 0.1);
        assert_eq!(zoomed(usual, 1.0).centre, usual.centre);
        let far = Camera { scale: 0.003, ..usual };
        assert_eq!(zoomed(far, -1.0).scale, 0.003, "a part that is too large never jumps nearer");
        assert!(zoomed(far, 1.0).scale > 0.003);
    }

    /// proves: RND-057
    #[test]
    fn the_middle_of_each_border_moves_the_picture() {
        let found = [[5.0, 100.0], [395.0, 30.0], [200.0, 10.0], [130.0, 199.0], [5.0, 10.0], [200.0, 100.0]];
        let expected = [Some([-1.0, 0.0]), Some([1.0, 0.0]), Some([0.0, -1.0]), Some([0.0, 1.0]), None, None];
        assert_eq!(found.map(|at| border(AREA, at)), expected);
    }

    #[test]
    fn the_way_between_two_directions_is_short_and_ends_there() {
        use crate::Viewpoint::{Back, Bottom, Front, Left, Top};
        for (from, to, degrees) in [(Front, Left, 90.0), (Front, Back, 180.0), (Top, Bottom, 180.0), (Left, Top, 120.0)]
        {
            let (from, to) = (from.camera(3.0), Camera { centre: Vector([8.0, 0.0, 0.0]), ..to.camera(12.0) });
            let halfway = between(&from, &to, 0.5);
            assert!((halfway.scale - 6.0).abs() < 1e-9);
            near(halfway.centre, [4.0, 0.0, 0.0]);
            let steps: Vec<_> = (0..=8).map(|step| between(&from, &to, f64::from(step) / 8.0)).collect();
            assert_eq!(steps[8], to);
            for pair in steps.windows(2) {
                let turned = pair[0].orientation.0.into_iter().zip(pair[1].orientation.0);
                let most = turned.map(|(before, after)| before.dot(after).clamp(-1.0, 1.0).acos().to_degrees());
                let most = most.fold(0.0, f64::max);
                assert!(most <= degrees / 8.0 + 0.01, "{most} at once from {from:?}");
            }
        }
    }
}
