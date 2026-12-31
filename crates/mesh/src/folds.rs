//! Where surfaces meet, so that round ones can look round.

use std::collections::{HashMap, HashSet};

use crate::{Vector, VertexKey};

/// Directions that differ less, as a part of their length, are the same.
const SAME: f64 = 1e-3;
/// Edges that rise less than this over a surface lie in it.
const FLAT: f64 = 0.05;
/// Where more folds than this meet, all are sharp. Round primitives have 48 around a point at most, twice if they touch.
const MOST: usize = 128;

/// An edge between two surfaces.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fold {
    /// Where it begins and ends.
    pub ends: [Vector<f32>; 2],
    /// A point of the surface on each side, if both are one round surface. Otherwise the edge is sharp.
    pub beside: Option<[Vector<f32>; 2]>,
}

impl Fold {
    fn bits(&self) -> [u32; 13] {
        let [c, d] = self.beside.unwrap_or_default();
        let points = [self.ends[0], self.ends[1], c, d];
        std::array::from_fn(|at| match points.get(at / 3) {
            Some(point) => point[at % 3].to_bits(),
            None => u32::from(self.beside.is_some()),
        })
    }
}

/// Folds that give light to each other, by the points at their ends.
#[derive(Debug, Default)]
pub struct Folds(HashMap<VertexKey, Vec<Fold>>);

impl Folds {
    /// Puts new ones in the place of old ones, and tells at which points something is different now. Several lines may
    /// make the same fold, which stays until the last of them is gone.
    pub fn exchange(&mut self, old: impl Iterator<Item = Fold>, new: impl Iterator<Item = Fold>) -> HashSet<VertexKey> {
        let mut changes: HashMap<[u32; 13], (Fold, i32)> = HashMap::new();
        for (fold, by) in old.map(|fold| (fold, -1)).chain(new.map(|fold| (fold, 1))) {
            changes.entry(fold.bits()).or_insert((fold, 0)).1 += by;
        }
        let mut touched = HashSet::new();
        for (bits, (fold, change)) in changes.into_iter().filter(|(_, (_, change))| *change != 0) {
            for end in fold.ends.map(VertexKey::from_floats) {
                let folds = self.0.entry(end).or_default();
                // They have an order of their own, so that it doesn't matter when they came.
                let start = folds.partition_point(|other| other.bits() < bits);
                if change > 0 {
                    folds.splice(start..start, (0..change).map(|_| fold));
                } else {
                    let same = folds[start..].iter().take_while(|other| other.bits() == bits).count();
                    folds.drain(start..start + same.min(change.unsigned_abs() as usize));
                }
                if folds.is_empty() {
                    self.0.remove(&end);
                }
                touched.insert(end);
            }
        }
        touched
    }

    /// Whether the same folds meet at this point in both.
    pub fn is_same_at(&self, other: &Self, point: &VertexKey) -> bool {
        self.0.get(point) == other.0.get(point)
    }

    /// The directions of light at the corners of a surface that faces along `normal`, or nothing if it is flat.
    pub fn normals(&self, corners: &[Vector<f32>], normal: Vector<f32>) -> Option<[Vector<f32>; 4]> {
        let own = normal.real().unit()?;
        let mut is_round = false;
        let count = corners.len();
        let at_corner = |at: usize| {
            let corner = corners[at % count];
            let folds = self.0.get(&VertexKey::from_floats(corner)).filter(|folds| folds.len() <= MOST);
            let Some(folds) = folds else { return own };
            let toward = |other: Vector<f32>| (other - corner).real().unit();
            let ways: Vec<Way> = folds
                .iter()
                .filter_map(|fold| {
                    let [a, b] = fold.ends;
                    let is_first = VertexKey::from_floats(a) == VertexKey::from_floats(corner);
                    let direction = toward(if is_first { b } else { a })?;
                    let beside = match fold.beside {
                        Some([c, d]) => Some([toward(c)?, toward(d)?]),
                        None => None,
                    };
                    Some(Way { direction, beside })
                })
                .collect();
            let (Some(next), Some(last)) =
                (toward(corners[(at + 1) % count]), toward(corners[(at + count - 1) % count]))
            else {
                return own;
            };
            let mut sum = own;
            if !around(&ways, [last, next], own, 1.0, &mut sum) {
                around(&ways, [next, last], own, -1.0, &mut sum);
            }
            sum.unit().unwrap_or(own)
        };
        let normals = [0, 1, 2, 3].map(|at| {
            // A triangle has its last corner twice.
            let normal = at_corner(at.min(count - 1));
            is_round |= normal != own;
            normal.to()
        });
        is_round.then_some(normals)
    }
}

/// A fold as it is seen from one of its ends.
struct Way {
    direction: Vector,
    beside: Option<[Vector; 2]>,
}

/// Walks around a point, from one side of a surface over all folds up to a sharp one or to the other side, and adds
/// the directions of the surfaces on the way. `sense` is 1 for a walk around `plane` and -1 for one the other way.
/// Answers whether it got to the other side.
fn around(ways: &[Way], [start, end]: [Vector; 2], mut plane: Vector, sense: f64, sum: &mut Vector) -> bool {
    let is_same = |a: Vector, b: Vector| (a - b).length() < SAME;
    let mut at = start;
    for _ in 0..=ways.len() {
        let mut here = ways.iter().filter(|way| is_same(way.direction, at)).peekable();
        if here.peek().is_some() {
            let Some(beside) = here.map(|way| way.beside).reduce(|a, b| a.and(b)).flatten() else { return false };
            // One of both points belongs to the surface where this comes from, the other one to the next surface.
            let rise = beside.map(|point| plane.dot(point).abs());
            let is_ahead = |point: Vector| at.cross(point).dot(plane) * sense > 0.0;
            let first = if rise[0].max(rise[1]) < FLAT { is_ahead(beside[0]) } else { rise[0] > rise[1] };
            let Some(next) = at.cross(beside[usize::from(!first)]).unit() else { return false };
            plane = next * sense;
            *sum = *sum + plane;
        }
        // The next fold in the same plane.
        let turn = |direction: Vector| (at.cross(direction).dot(plane) * sense).atan2(at.dot(direction));
        let next = ways
            .iter()
            .map(|way| way.direction)
            .chain([end])
            .filter(|direction| {
                plane.dot(*direction).abs() < FLAT && !is_same(*direction, at) && turn(*direction) > 0.0
            })
            .min_by(|a, b| turn(*a).total_cmp(&turn(*b)));
        match next {
            Some(next) => at = next,
            None => return false,
        }
        if is_same(at, end) {
            return true;
        }
    }
    false
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "a test may stop")]
mod tests {
    use super::*;

    fn folds(all: impl IntoIterator<Item = Fold>) -> Folds {
        let mut folds = Folds::default();
        folds.exchange(std::iter::empty(), all.into_iter());
        folds
    }

    const fn at(x: i16, y: i16, z: i16) -> Vector<f32> {
        Vector([x as f32, y as f32, z as f32])
    }

    /// proves: RND-031
    #[test]
    fn light_is_blended_over_conditional_lines_and_never_over_edges() {
        // A roof: one half rises to the ridge, the other one falls behind it.
        let left = [at(-1, 0, 0), at(0, -1, 0), at(0, -1, 9), at(-1, 0, 9)];
        let normal = (left[2] - left[0]).cross(left[3] - left[1]);
        let own = normal.unit().unwrap();
        let sharp = Fold { ends: [at(0, -1, 0), at(0, -1, 9)], beside: None };
        let round = Fold { beside: Some([at(-1, 0, 0), at(1, 0, 0)]), ..sharp };
        assert_eq!(folds([sharp]).normals(&left, normal), None);
        let normals = folds([round]).normals(&left, normal).unwrap();
        assert_eq!([normals[0], normals[3]], [own; 2]);
        for normal in [normals[1], normals[2]] {
            assert!(
                normal[0].abs() < 1e-6 && normal[1].abs() > 0.999,
                "it points straight up at the ridge: {normal:?}"
            );
        }
        assert_eq!(folds([round, sharp]).normals(&left, normal), None);
    }

    /// proves: RND-031
    #[test]
    fn all_surfaces_around_a_point_get_the_same_light() {
        // The top of a pyramid with four sides, each with a crease to the next.
        let foot = [at(2, 1, 2), at(-2, 1, 2), at(-2, 1, -2), at(2, 1, -2)];
        let crease = |side: usize| Fold {
            ends: [at(0, 0, 0), foot[side]],
            beside: Some([foot[(side + 1) % 4], foot[(side + 3) % 4]]),
        };
        let folds = folds((0..4).map(crease));
        for side in 0..4 {
            let corners = [at(0, 0, 0), foot[side], foot[(side + 1) % 4]];
            let normal = (corners[1] - corners[0]).cross(corners[2] - corners[0]);
            let top = folds.normals(&corners, normal).unwrap()[0];
            assert!((top.real() - Vector([0.0, normal[1].signum().into(), 0.0])).length() < 1e-6, "{top:?}");
        }
    }
}
