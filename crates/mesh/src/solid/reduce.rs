use std::collections::{HashMap, VecDeque};

use super::{Solid, THINNEST, Triangle};
use crate::{Vector, cells::Cells};

/// Neighbouring surfaces are flat together if the cosine between their fronts is at least this.
const FLAT: f64 = 1.0 - 1e-7;
/// Smaller differences come from the calculation itself.
const SMALLEST: f64 = 1e-6;
/// How many corners are looked at to close gaps before the others are left: about a second.
const MOST_LOOKS: usize = 300_000_000;
/// How many looks a side costs at least, which also limits the memory.
const SIDE_LOOKS: usize = 300;

/// Describes the same body with fewer triangles: every corner goes that isn't needed for its shape and its marks.
#[derive(Clone, Copy, Debug)]
pub struct Reduction {
    /// Corners that are at most this far apart along each axis become one.
    pub join: f64,
    /// A corner this close to the edge of another surface becomes a corner of that one too, which closes the gap.
    pub gap: f64,
    /// Two edges in a row become one if the cosine between their directions is more than this.
    pub straightness: f64,
}

impl Reduction {
    /// The triangles of the body. The same body always gives the same ones.
    pub fn triangles<T: Copy + PartialEq>(&self, solid: &Solid<T>) -> Vec<(Triangle, T)> {
        let mut net = Net::new(solid, self.join.max(SMALLEST));
        net.close_gaps(self.gap.max(SMALLEST));
        net.simplify(self);
        let parts = net.parts.iter().enumerate().filter(|(at, part)| net.around[part.corners[0]].contains(at));
        parts.map(|(_, part)| (part.corners.map(|corner| net.points[corner]), part.mark)).collect()
    }
}

struct Part<T> {
    corners: [usize; 3],
    /// That of the surface it comes from.
    normal: Vector,
    mark: T,
}

/// A triangle, starting with each of its corners.
fn turns([a, b, c]: [usize; 3]) -> [[usize; 3]; 3] {
    [[a, b, c], [b, c, a], [c, a, b]]
}

/// Triangles that know their neighbours.
struct Net<T> {
    points: Vec<Vector>,
    parts: Vec<Part<T>>,
    /// The triangles at each point. Those that are nowhere are gone.
    around: Vec<Vec<usize>>,
}

impl<T: Copy + PartialEq> Net<T> {
    /// Corners that are this close along each axis become the same point.
    fn new(solid: &Solid<T>, distance: f64) -> Self {
        let mut points: Vec<Vector> = Vec::new();
        let mut cells = Cells::new(distance);
        let mut number = |corner: Vector| {
            let is_same = |at: &usize| (points[*at] - corner).0.iter().all(|value| value.abs() <= distance);
            let known = cells.near(corner).find(is_same);
            known.unwrap_or_else(|| {
                cells.add(corner, points.len());
                points.push(corner);
                points.len() - 1
            })
        };
        let mut parts = Vec::new();
        for face in &solid.faces {
            let triangles = face.triangles().map(|corners| corners.map(&mut number));
            let triangles = triangles.filter(|[a, b, c]| a != b && b != c && c != a);
            parts.extend(triangles.map(|corners| Part { corners, normal: face.plane.normal, mark: face.mark }));
        }
        Self { points, parts, around: Vec::new() }
    }

    /// Divides triangles at corners of others that lie on their sides. Only sides without a triangle beyond have any.
    /// Several bodies may touch at a side, so it counts how many go along it there and back.
    fn close_gaps(&mut self, distance: f64) {
        let points = &self.points;
        // How many triangles go along a side in this direction.
        let mut along: HashMap<[usize; 2], usize> = HashMap::new();
        for [a, b, _] in self.parts.iter().flat_map(|part| turns(part.corners)) {
            *along.entry([a, b]).or_default() += 1;
        }
        let is_open = |along: &HashMap<_, _>, [a, b]: [usize; 2]| along.get(&[a, b]) > along.get(&[b, a]);
        let mut open: Vec<_> = along.keys().filter(|side| is_open(&along, **side)).flatten().copied().collect();
        open.sort_by(|a, b| points[*a][0].total_cmp(&points[*b][0]).then(a.cmp(b)));
        open.dedup();
        // The first corner of others on the way from one corner to the next one.
        let mut left = MOST_LOOKS;
        let mut between = |[a, b, c]: [usize; 3]| {
            let (start, end) = (points[a], points[b]);
            let length = (end - start).length();
            let first = open.partition_point(|corner| points[*corner][0] < start[0].min(end[0]) - distance);
            let last = open.partition_point(|corner| points[*corner][0] <= start[0].max(end[0]) + distance);
            let near = open.get(first..last)?;
            left = left.checked_sub(near.len() + SIDE_LOOKS)?;
            let place = |corner: &usize| {
                let [from, to] = [points[*corner] - start, points[*corner] - end];
                let is_on = from.length() < length
                    && to.length() < length
                    && from.cross(to).length() <= distance * length
                    && ![a, b, c].contains(corner);
                is_on.then_some((from.length(), *corner))
            };
            near.iter().filter_map(place).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, corner)| corner)
        };
        let mut waiting = std::mem::take(&mut self.parts);
        while let Some(part) = waiting.pop() {
            let open = turns(part.corners).into_iter().filter(|[a, b, _]| is_open(&along, [*a, *b]));
            let cut = { open }.find_map(|[a, b, c]| Some(([a, b, c], between([a, b, c])?)));
            if let Some(([a, b, c], corner)) = cut {
                along.entry([a, b]).and_modify(|count| *count -= 1);
                [a, corner, b].windows(2).for_each(|side| *along.entry([side[0], side[1]]).or_default() += 1);
                waiting.extend([[a, corner, c], [corner, b, c]].map(|corners| Part { corners, ..part }));
            } else {
                self.parts.push(part);
            }
        }
    }

    /// Takes out every point that nothing needs.
    fn simplify(&mut self, limits: &Reduction) {
        self.around = vec![Vec::new(); self.points.len()];
        for (at, part) in self.parts.iter().enumerate() {
            part.corners.iter().for_each(|corner| self.around[*corner].push(at));
        }
        let mut waiting: VecDeque<usize> = (0..self.points.len()).collect();
        let mut is_waiting = vec![true; self.points.len()];
        while let Some(point) = waiting.pop_front() {
            is_waiting[point] = false;
            let targets = self.targets(point, limits);
            let Some(target) = targets.into_iter().find(|target| self.can_move(point, *target, limits)) else {
                continue;
            };
            for at in std::mem::take(&mut self.around[point]) {
                let corners = self.parts[at].corners;
                if corners.contains(&target) {
                    corners.iter().for_each(|corner| self.around[*corner].retain(|other| *other != at));
                } else {
                    self.parts[at].corners = corners.map(|corner| if corner == point { target } else { corner });
                    self.around[target].push(at);
                }
                for corner in corners {
                    if corner != point && !std::mem::replace(&mut is_waiting[corner], true) {
                        waiting.push_back(corner);
                    }
                }
            }
        }
    }

    /// The sides at a point: their other ends and a triangle that has them, in the order of the ends.
    fn sides(&self, point: usize) -> Vec<(usize, &Part<T>)> {
        let parts = self.around[point].iter().map(|at| &self.parts[*at]);
        let ends = |part: &'_ Part<T>| part.corners.into_iter().filter(move |corner| *corner != point);
        let mut sides: Vec<_> = parts.flat_map(|part| ends(part).map(move |end| (end, part))).collect();
        sides.sort_by_key(|(end, _)| *end);
        sides
    }

    /// The neighbours that a point could move to without changing a border. None if the point is needed.
    fn targets(&self, point: usize, limits: &Reduction) -> Vec<usize> {
        let sides = self.sides(point);
        let (flat, borders): (Vec<_>, Vec<_>) =
            sides.chunk_by(|a, b| a.0 == b.0).partition(|side| matches!(side, [(_, a), (_, b)] if a.is_flat_with(b)));
        let ends = |sides: Vec<&[(usize, &Part<T>)]>| sides.into_iter().map(|side| side[0].0).collect();
        let at = self.points[point];
        match borders[..] {
            [] => ends(flat),
            [&[(a, _), ..], &[(b, _), ..]] => match [at - self.points[a], self.points[b] - at].map(Vector::unit) {
                [Some(there), Some(on)] if there.dot(on) > limits.straightness => ends(borders),
                _ => Vec::new(),
            },
            _ => Vec::new(),
        }
    }

    /// How high a triangle is compared to its longest side; below zero if it faces the other way.
    fn shape(&self, corners: [usize; 3], front: Vector) -> f64 {
        let [a, b, c] = corners.map(|corner| self.points[corner]);
        let longest = [b - a, c - b, a - c].map(Vector::length).into_iter().fold(0.0, f64::max);
        (b - a).cross(c - a).dot(front) / (longest * longest)
    }

    /// Whether a point can move to a neighbour so that all surfaces stay where they are.
    fn can_move(&self, point: usize, target: usize, limits: &Reduction) -> bool {
        // Joining may have moved corners a little out of the plane.
        let flat = limits.gap.max(limits.join).max(SMALLEST);
        let way = self.points[target] - self.points[point];
        let parts = self.around[point].iter().map(|at| &self.parts[*at]);
        let (between, others): (Vec<_>, Vec<_>) = parts.partition(|part| part.corners.contains(&target));
        let keeps = |part: &&Part<T>| {
            let corners = part.corners.map(|corner| if corner == point { target } else { corner });
            part.normal.dot(way).abs() <= flat && self.shape(corners, part.normal) > THINNEST
        };
        // Neighbours of both are corners of the triangles between them, or surfaces would touch.
        let [mut own, theirs] =
            [point, target].map(|at| self.sides(at).into_iter().map(|(end, _)| end).collect::<Vec<_>>());
        own.dedup();
        own.retain(|end| theirs.contains(end));
        own.len() <= between.len() && others.iter().all(keeps)
    }
}

impl<T: PartialEq> Part<T> {
    /// Whether nobody sees the border between both.
    fn is_flat_with(&self, other: &Self) -> bool {
        self.mark == other.mark && self.normal.dot(other.normal) >= FLAT
    }
}
