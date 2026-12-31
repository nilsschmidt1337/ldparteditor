use std::f64::consts::{FRAC_PI_2, PI, TAU};

use super::Solid;
use crate::{Matrix, Placement, Vector};

impl<T: Copy> Solid<T> {
    /// A box around the origin that reaches this far along each axis.
    pub fn cuboid(reach: Vector, mark: T) -> Self {
        let side = |axis: usize, end: f64| {
            let corner = |[a, b]: [f64; 2]| {
                let mut corner = Vector::ZERO;
                (corner[axis], corner[(axis + 1) % 3], corner[(axis + 2) % 3]) = (end, a * end, b);
                corner.zip(reach, |end, reach| end * reach)
            };
            ([[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]].map(corner).to_vec(), mark)
        };
        Self::new((0..3).flat_map(|axis| [-1.0, 1.0].map(|end| side(axis, end))))
    }

    /// A round body around the y axis, closed by flat surfaces. Its outline is given by radii and rising heights; each
    /// is a ring with so many segments, whose first corner is in the direction `start`.
    pub fn turned(segments: u8, start: Vector, outline: &[[f64; 2]], mark: T) -> Self {
        let segments = usize::from(segments);
        let ring = |[radius, height]: &[f64; 2]| -> Vec<Vector> {
            let point = |at: usize| {
                let (sin, cos) = (TAU * at as f64 / segments as f64).sin_cos();
                (start * cos + start.cross(Vector::AXES[1]) * sin) * *radius + Vector::AXES[1] * *height
            };
            (0..segments).map(point).collect()
        };
        let mut rings: Vec<_> = outline.iter().map(ring).collect();
        let side = |at: usize, pair: &[Vec<Vector>]| {
            let next = (at + 1) % segments;
            let mut corners = vec![pair[0][next], pair[0][at], pair[1][at], pair[1][next]];
            corners.dedup(); // At a tip.
            corners
        };
        let sides = (0..segments).flat_map(|at| rings.windows(2).map(move |pair| (at, pair)));
        let mut faces: Vec<_> = sides.map(|(at, pair)| side(at, pair)).collect();
        if let Some(mut top) = rings.pop() {
            top.reverse();
            faces.extend(rings.into_iter().next().into_iter().chain([top]));
        }
        Self::new(faces.into_iter().map(|corners| (corners, mark)))
    }

    /// A ball of radius 1 around the origin made of rings around the y axis, half as many as each has segments.
    pub fn ringed_ball(segments: u8, mark: T) -> Self {
        let rings = segments / 2;
        let angle = |ring: u8| PI * f64::from(ring) / f64::from(rings);
        // The same width on both sides of the middle, so that it is exactly nothing at both ends.
        let outline: Vec<_> =
            (0..=rings).map(|ring| [angle(ring.min(rings - ring)).sin(), -angle(ring).cos()]).collect();
        Self::turned(segments, Vector::AXES[0], &outline, mark)
    }

    /// A ball of radius 1 around the origin made of eight curved triangles, like the official 1-8sphe. A full circle
    /// has this many segments, rounded down to a multiple of four.
    pub fn ball(segments: u8, mark: T) -> Self {
        let count = usize::from(segments / 4);
        // How far a point is on the way between two axes, on the straight line there instead of the arc.
        let share = |at: usize| {
            let (sin, cos) = (FRAC_PI_2 * at as f64 / count as f64).sin_cos();
            sin / (sin + cos)
        };
        // Points by how many steps they are from the planes between the axes, which together are always `count`.
        let point = |[i, j]: [usize; 2]| {
            let steps = [count - i - j, j, i];
            let missing = 1.0 - steps.iter().map(|at| share(*at)).sum::<f64>();
            Vector(steps.map(|at| if at == 0 { 0.0 } else { 3.0 * share(at) + missing })).unit()
        };
        let rows = (0..count).flat_map(|j| (0..count - j).map(move |i| [i, j]));
        let triangles = rows.flat_map(|[i, j]| {
            let upper = (i + j + 1 < count).then_some([[i, j + 1], [i + 1, j + 1], [i + 1, j]]);
            [Some([[i, j], [i, j + 1], [i + 1, j]]), upper].into_iter().flatten()
        });
        let eighth = Self::new(
            triangles.filter_map(|corners| Some((corners.into_iter().map(point).collect::<Option<_>>()?, mark))),
        );
        let mirrored = (0..8_u8).filter_map(|mirrored| {
            let signs = Vector([1, 2, 4].map(|axis| if mirrored & axis == 0 { 1.0 } else { -1.0 }));
            eighth.placed(&Placement { matrix: Matrix::scale(signs), offset: Vector::ZERO })
        });
        Self { faces: mirrored.flat_map(|part| part.faces).collect() }
    }
}
