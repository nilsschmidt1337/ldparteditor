//! Calculating with solid bodies: joining them, cutting one out of another, keeping what they share.

mod forms;
mod reduce;
mod tree;

pub use reduce::Reduction;

use crate::{Placement, Vector};
use tree::{Knife, Side, part};

/// Nothing exact can be said about bodies that reach farther out than this.
const FARTHEST: f64 = 1e30;

/// A surface lower than this part of its length is none: its corners don't tell where its front is.
const THINNEST: f64 = 1e-9;

/// A plane that is the front of a surface.
#[derive(Clone, Copy, Debug)]
struct Plane {
    normal: Vector,
    /// How far it is from the origin, along the normal.
    distance: f64,
}

impl Plane {
    /// How far a point is in front of it.
    fn height(self, point: Vector) -> f64 {
        self.normal.dot(point) - self.distance
    }
}

/// A flat surface without dents.
#[derive(Clone, Debug)]
struct Face<T> {
    /// They go counter-clockwise around the front.
    corners: Vec<Vector>,
    /// Stays the same when the surface is cut, so that small pieces don't lose their direction.
    plane: Plane,
    mark: T,
}

impl<T: Copy> Face<T> {
    /// Nothing if it spans nothing.
    fn new(corners: Vec<Vector>, front: Vector, mark: T) -> Option<Self> {
        let normal = front.unit().filter(|normal| normal.is_finite())?;
        let distance = normal.dot(*corners.first()?);
        Some(Self { corners, plane: Plane { normal, distance }, mark })
    }

    fn flipped(mut self) -> Self {
        self.corners.reverse();
        let Plane { normal, distance } = self.plane;
        Self { plane: Plane { normal: -normal, distance: -distance }, ..self }
    }

    fn triangles(&self) -> impl Iterator<Item = Triangle> {
        self.corners[1..].windows(2).map(|pair| [self.corners[0], pair[0], pair[1]])
    }
}

/// Three corners, counter-clockwise around the front.
pub type Triangle = [Vector; 3];

/// How two bodies become one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    /// Both together.
    Union,
    /// The first without the second.
    Difference,
    /// Where both are.
    Intersection,
}

/// A body, described by the surfaces around it. Each has a mark, which it keeps in everything made from the body.
///
/// Surfaces must enclose something and show their fronts to the outside; for others the results mean nothing, but
/// there always are some.
#[derive(Clone, Debug)]
pub struct Solid<T> {
    faces: Vec<Face<T>>,
}

impl<T: Copy> Solid<T> {
    /// The body inside these flat surfaces without dents. Those that span nothing are left out.
    pub fn new(faces: impl IntoIterator<Item = (Vec<Vector>, T)>) -> Self {
        let face = |(corners, mark): (Vec<Vector>, T)| {
            let first = *corners.first()?;
            let spanned = corners.windows(2).map(|pair| (pair[0] - first).cross(pair[1] - first));
            let front = spanned.fold(Vector::ZERO, |sum, part| sum + part);
            let length = corners.iter().map(|corner| (*corner - first).length()).fold(0.0, f64::max);
            if front.length() > THINNEST * length * length { Face::new(corners, front, mark) } else { None }
        };
        Self { faces: faces.into_iter().filter_map(face).collect() }
    }

    /// How many surfaces it has.
    pub fn size(&self) -> usize {
        self.faces.len()
    }

    /// The body put somewhere else. Mirroring keeps its fronts outside. Nothing if that is too far out to calculate with.
    pub fn placed(&self, placement: &Placement) -> Option<Self> {
        let mirrors = placement.matrix.determinant() < 0.0;
        let mut faces = Vec::with_capacity(self.faces.len());
        for Face { corners, plane, mark } in &self.faces {
            let corners: Vec<_> = corners.iter().map(|corner| *placement * *corner).collect();
            if !corners.iter().all(|corner| corner.length() < FARTHEST) {
                return None;
            }
            let face = Face::new(corners, placement.matrix.turn_normal(plane.normal), *mark);
            faces.extend(face.map(|face| if mirrors { face.flipped() } else { face }));
        }
        Some(Self { faces })
    }

    /// The same body with other marks.
    pub fn marked<U: Copy>(&self, change: impl Fn(T) -> U) -> Solid<U> {
        let mark = |face: &Face<T>| Face { corners: face.corners.clone(), plane: face.plane, mark: change(face.mark) };
        Solid { faces: self.faces.iter().map(mark).collect() }
    }

    /// The body made of this one and another one. Points closer to a plane than `tolerance` count as on it. Nothing if
    /// the bodies are too complicated.
    ///
    /// Where surfaces of both lie on each other, that of the first is kept, if any.
    pub fn combined(&self, operation: Operation, other: &Self, tolerance: f64) -> Option<Self> {
        let (of_self, beside, of_other) = match operation {
            Operation::Union => (Side::Front, Side::Front, Side::Front),
            Operation::Difference => (Side::Front, Side::Back, Side::Back),
            Operation::Intersection => (Side::Back, Side::Back, Side::Back),
        };
        let mut knife = Knife::new(tolerance);
        let mut faces = part(&self.faces, of_self, &other.faces, &[beside], &mut knife)?;
        let rest = part(&other.faces, of_other, &self.faces, &Side::BOTH, &mut knife)?;
        let is_cut_out = operation == Operation::Difference;
        faces.extend(rest.into_iter().map(|face| if is_cut_out { face.flipped() } else { face }));
        Some(Self { faces })
    }

    /// Its surfaces as triangles, as they come from the calculation. [`Reduction`] makes fewer.
    pub fn triangles(&self) -> impl Iterator<Item = (Triangle, T)> {
        self.faces.iter().flat_map(|face| face.triangles().map(|corners| (corners, face.mark)))
    }
}
