use mesh::{Matrix, Vector};

/// How a part is looked at: straight, without perspective. In parts, y points down and the front looks along z.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// Where right, up and away point, seen in the part. All have length 1 and are at right angles.
    pub orientation: Matrix<f64>,
    /// The point in the middle of the picture.
    pub centre: Vector<f64>,
    /// How many pixels one unit takes.
    pub scale: f64,
}

impl Camera {
    /// Straight from the front.
    pub const FRONT: Self = Self {
        orientation: Matrix([Vector([1.0, 0.0, 0.0]), Vector([0.0, -1.0, 0.0]), Vector([0.0, 0.0, 1.0])]),
        centre: Vector::ZERO,
        scale: 1.0,
    };

    /// Turned to the side by `yaw` and to the top by `pitch`, in degrees.
    pub fn turned(yaw: f64, pitch: f64) -> Self {
        let ((sy, cy), (sp, cp)) = (yaw.to_radians().sin_cos(), pitch.to_radians().sin_cos());
        let orientation =
            Matrix([Vector([cy, 0.0, -sy]), Vector([sy * sp, -cp, cy * sp]), Vector([sy * cp, sp, cy * cp])]);
        Self { orientation, ..Self::FRONT }
    }

    /// The same, turned around the middle of the picture by degrees around the screen's upright and level axes.
    pub fn orbited(self, across: f64, along: f64) -> Self {
        let [right, up, _] = self.orientation.0;
        self.rotated(Matrix::rotation(up, across) * Matrix::rotation(right, along))
    }

    /// The same, turned around the middle of the picture by a rotation.
    pub fn rotated(self, turn: Matrix<f64>) -> Self {
        let [right, up, away] = self.orientation.0.map(|axis| turn * axis);
        // Rounding errors must not add up over thousands of small turns.
        let away = away.unit().unwrap_or(Self::FRONT.orientation[2]);
        let right = away.cross(up).unit().unwrap_or(right);
        Self { orientation: Matrix([right, right.cross(away), away]), ..self }
    }

    /// The same, with everything moved on the screen by pixels to the right and down.
    pub fn panned(self, right: f64, down: f64) -> Self {
        let [x, y, _] = self.orientation.0;
        Self { centre: self.centre - x * (right / self.scale) + y * (down / self.scale), ..self }
    }

    /// The same, but this many times as large, while the point at this position of the screen stays where it is.
    pub fn zoomed(self, factor: f64, frame: &Frame, x: f64, y: f64) -> Self {
        let (right, down) = (x - frame.area.width / 2.0, y - frame.area.height / 2.0);
        let zoomed = Self { scale: self.scale * factor, ..self };
        zoomed.panned(right - right * factor, down - down * factor)
    }
}

/// A rectangle in pixels, from the top left corner.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    /// The left side.
    pub x: f64,
    /// The top.
    pub y: f64,
    /// The width.
    pub width: f64,
    /// The height.
    pub height: f64,
}

impl Area {
    /// Whether a point is inside.
    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.width && y < self.y + self.height
    }

    /// The point in the middle.
    pub const fn middle(&self) -> [f64; 2] {
        [self.x + self.width / 2.0, self.y + self.height / 2.0]
    }

    /// The largest rectangle in this one that is at least `gap` away from another one.
    pub fn beside(self, other: &Self, gap: f64) -> Self {
        let [right, bottom] = [self.x + self.width, self.y + self.height];
        let across = |room: f64| (room - gap).min(self.width).max(0.0);
        let down = |room: f64| (room - gap).min(self.height).max(0.0);
        let (after, below) = (across(right - other.x - other.width), down(bottom - other.y - other.height));
        let rooms = [
            Self { y: bottom - below, height: below, ..self },
            Self { x: right - after, width: after, ..self },
            Self { height: down(other.y - self.y), ..self },
            Self { width: across(other.x - self.x), ..self },
        ];
        rooms.into_iter().max_by(|a, b| (a.width * a.height).total_cmp(&(b.width * b.height))).unwrap_or(self)
    }
}

/// A camera and the place its picture has on the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    /// How the part is looked at.
    pub camera: Camera,
    /// Where the picture is.
    pub area: Area,
}

impl Frame {
    /// Where a point of the part is in the picture: pixels from its top left corner, and how far away it is.
    pub fn project(&self, point: Vector<f64>) -> Vector<f64> {
        let [right, up, away] = (self.camera.orientation * (point - self.camera.centre)).0;
        let (scale, area) = (self.camera.scale, self.area);
        Vector([area.width / 2.0 + right * scale, area.height / 2.0 - up * scale, away])
    }

    /// The same without how far away it is.
    pub fn place(&self, point: Vector<f64>) -> [f64; 2] {
        let [x, y, _] = self.project(point).0;
        [x, y]
    }

    /// The point of the part at a position of the picture, on the plane through the middle of the picture.
    pub fn unproject(&self, x: f64, y: f64) -> Vector<f64> {
        let [right, up, _] = self.camera.orientation.0;
        let scale = self.camera.scale;
        self.camera.centre + right * ((x - self.area.width / 2.0) / scale) + up * ((self.area.height / 2.0 - y) / scale)
    }

    /// The direction from the eye into the picture.
    pub fn away(&self) -> Vector<f64> {
        self.camera.orientation[2]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_covers_an_area_leaves_the_largest_rest() {
        let area = |x: f64, y: f64, width: f64, height: f64| Area { x, y, width, height };
        let room = area(10.0, 10.0, 100.0, 50.0);
        assert_eq!(room.beside(&area(0.0, 45.0, 200.0, 10.0), 5.0), area(10.0, 10.0, 100.0, 30.0), "above");
        assert_eq!(room.beside(&area(0.0, 0.0, 200.0, 25.0), 5.0), area(10.0, 30.0, 100.0, 30.0), "below");
        assert_eq!(room.beside(&area(90.0, 0.0, 50.0, 99.0), 5.0), area(10.0, 10.0, 75.0, 50.0), "to the left");
        assert_eq!(room.beside(&area(0.0, 0.0, 30.0, 99.0), 5.0), area(35.0, 10.0, 75.0, 50.0), "to the right");
        assert_eq!(room.beside(&area(0.0, 65.0, 200.0, 10.0), 5.0), room, "far enough away");
        assert_eq!(room.beside(&room, 0.0).width, 0.0, "nothing is left");
    }
}
