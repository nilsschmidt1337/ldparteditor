use serde::{Deserialize, Serialize};

use crate::Camera;

/// A direction to look at a part from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Viewpoint {
    /// From the front.
    Front,
    /// From the back.
    Back,
    /// From the left.
    Left,
    /// From the right.
    Right,
    /// From above.
    Top,
    /// From below.
    Bottom,
    /// The first of the eight corners of a box, which follow each other as in the original program.
    FrontTopLeft,
    /// The second one, and so on.
    FrontTopRight,
    /// The third.
    BackTopRight,
    /// The fourth.
    BackTopLeft,
    /// The fifth.
    BackBottomRight,
    /// The sixth.
    FrontBottomRight,
    /// The seventh.
    FrontBottomLeft,
    /// The last one.
    BackBottomLeft,
}

impl Viewpoint {
    /// All of them, with how far to turn to the side and to the top from the front, in degrees.
    const ALL: [(Self, f64, f64); 14] = [
        (Self::Front, 0.0, 0.0),
        (Self::Back, 180.0, 0.0),
        (Self::Left, 90.0, 0.0),
        (Self::Right, -90.0, 0.0),
        (Self::Top, 0.0, 90.0),
        (Self::Bottom, 0.0, -90.0),
        (Self::FrontTopLeft, -45.0, 45.0),
        (Self::FrontTopRight, 45.0, 45.0),
        (Self::BackTopRight, 135.0, 45.0),
        (Self::BackTopLeft, -135.0, 45.0),
        (Self::BackBottomRight, -135.0, -45.0),
        (Self::FrontBottomRight, -45.0, -45.0),
        (Self::FrontBottomLeft, 45.0, -45.0),
        (Self::BackBottomLeft, 135.0, -45.0),
    ];

    /// The ones with a name of their own. Any corner stands for all of them.
    pub const NAMED: [(Self, &str); 7] = [
        (Self::FrontTopRight, "Three quarters"),
        (Self::Front, "Front"),
        (Self::Back, "Back"),
        (Self::Left, "Left"),
        (Self::Right, "Right"),
        (Self::Top, "Top"),
        (Self::Bottom, "Bottom"),
    ];

    /// Whether it is a corner, and not straight in front of a side.
    pub const fn is_corner(self) -> bool {
        self as usize >= Self::FrontTopLeft as usize
    }

    /// What people read.
    pub fn name(self) -> &'static str {
        let is_this = |other: Self| other == self || (self.is_corner() && other.is_corner());
        Self::NAMED.iter().find(|(other, _)| is_this(*other)).map_or("", |(_, name)| name)
    }

    /// From here to the origin, as large as before.
    pub fn camera(self, scale: f64) -> Camera {
        let (_, yaw, pitch) = Self::ALL[self as usize];
        Camera { scale, ..Camera::turned(yaw, pitch) }
    }

    /// Where a camera looks from, if that is one of these.
    pub fn of(camera: &Camera) -> Option<Self> {
        Self::ALL.into_iter().map(|(viewpoint, ..)| viewpoint).find(|viewpoint| {
            let other = viewpoint.camera(1.0).orientation;
            let pairs = camera.orientation.0.iter().zip(&other.0);
            pairs.into_iter().all(|(axis, other)| axis.dot(*other) > 1.0 - 1e-9)
        })
    }

    /// The corner to look from after another direction: the next one after a corner, otherwise the first.
    pub fn next_corner(before: Option<Self>) -> Self {
        let next = before.filter(|before| before.is_corner()).and_then(|before| Self::ALL.get(before as usize + 1));
        next.map_or(Self::FrontTopLeft, |(viewpoint, ..)| *viewpoint)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Area, Frame};
    use mesh::Vector;

    /// `PerspectiveCalculator.setPerspective` of the original: its matrices, column by column.
    const ORIGINAL: [(Viewpoint, [[f64; 3]; 3]); 14] = [
        (Viewpoint::Front, [[-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]]),
        (Viewpoint::Back, [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]),
        (Viewpoint::Left, [[0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]]),
        (Viewpoint::Right, [[0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]]),
        (Viewpoint::Top, [[-1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, -1.0, 0.0]]),
        (Viewpoint::Bottom, [[-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]]),
        (Viewpoint::FrontTopLeft, [[-C, 0.5, 0.5], [0.0, C, -C], [-C, -0.5, -0.5]]),
        (Viewpoint::FrontTopRight, [[-C, -0.5, -0.5], [0.0, C, -C], [C, -0.5, -0.5]]),
        (Viewpoint::BackTopRight, [[C, -0.5, -0.5], [0.0, C, -C], [C, 0.5, 0.5]]),
        (Viewpoint::BackTopLeft, [[C, 0.5, 0.5], [0.0, C, -C], [-C, 0.5, 0.5]]),
        (Viewpoint::BackBottomRight, [[C, -0.5, 0.5], [0.0, C, C], [-C, -0.5, 0.5]]),
        (Viewpoint::FrontBottomRight, [[-C, -0.5, 0.5], [0.0, C, C], [-C, 0.5, -0.5]]),
        (Viewpoint::FrontBottomLeft, [[-C, 0.5, -0.5], [0.0, C, C], [C, 0.5, -0.5]]),
        (Viewpoint::BackBottomLeft, [[C, 0.5, -0.5], [0.0, C, C], [C, -0.5, 0.5]]),
    ];
    const C: f64 = std::f64::consts::FRAC_1_SQRT_2;

    /// proves: RND-044 RND-045
    #[test]
    fn every_direction_shows_points_where_the_original_does() {
        let area = Area { x: 0.0, y: 0.0, width: 400.0, height: 300.0 };
        for (viewpoint, columns) in ORIGINAL {
            let frame = Frame { camera: viewpoint.camera(10.0), area };
            for point in [[3.0, 5.0, 7.0], [-2.0, 11.0, 1.0], [4.0, -6.0, 9.0]] {
                let along = |row: usize| (0..3).map(|at| columns[at][row] * point[at]).sum::<f64>();
                // `getScreenCoordinatesFrom3D`
                let expected = [200.0 - along(0) * 10.0, 150.0 + along(1) * 10.0];
                let [x, y, _] = frame.project(Vector(point)).0;
                let distance = (x - expected[0]).hypot(y - expected[1]);
                assert!(distance < 0.02, "{viewpoint:?} {point:?}: {x} {y}, not {expected:?}");
            }
            assert_eq!(Viewpoint::of(&frame.camera), Some(viewpoint));
        }
    }

    /// proves: RND-045
    #[test]
    fn corners_follow_each_other() {
        let mut now = Some(Viewpoint::Top);
        for (corner, ..) in Viewpoint::ALL[6..].iter().chain([&Viewpoint::ALL[6]]) {
            now = Some(Viewpoint::next_corner(now));
            assert_eq!(now, Some(*corner));
        }
        let turned = Viewpoint::Front.camera(1.0).orbited(3.0, 0.0);
        assert_eq!(Viewpoint::of(&turned), None, "a turned view has no name");
    }
}
