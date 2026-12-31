use std::collections::{BTreeSet, HashMap};

use crate::crossing::{crossing, sides};
use crate::drawing::turn;
use crate::groups::{groups, pair};
use crate::{Exact, Vector};

/// Points closer than this are one point, and a given line this close to a point goes through it.
const APART: f64 = 1e-3;
/// A line that is even closer to a point only misses it by the limits of calculation.
const ON_IT: f64 = 1e-9;

/// What is joined first shapes the triangles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Join {
    /// Every point in its turn with all others: first the corners, then all other points by their coordinates.
    InOrder,
    /// Points that are close to each other. Makes the least narrow triangles.
    Nearest,
}

/// A divided area.
#[derive(Clone, Debug)]
pub struct Divided {
    points: Vec<Exact>,
    /// The numbers of the corners of each triangle.
    triangles: Vec<[usize; 3]>,
    /// The given lines in their final pieces, by the numbers of their ends.
    lines: BTreeSet<[usize; 2]>,
}

impl Divided {
    fn triangle(&self, number: usize) -> [Exact; 3] {
        self.triangles[number].map(|corner| self.points[corner])
    }

    /// The triangles, counter-clockwise as seen from the front.
    pub fn triangles(&self) -> impl Iterator<Item = [Exact; 3]> {
        (0..self.triangles.len()).map(|number| self.triangle(number))
    }

    /// Whether one of the given lines ends where no other one is.
    pub fn has_open_end(&self) -> bool {
        let mut uses = vec![0; self.points.len()];
        self.lines.iter().flatten().for_each(|point| uses[*point] += 1);
        uses.contains(&1)
    }

    /// The triangles of each area that the given lines enclose.
    pub fn areas(&self) -> Vec<Vec<[Exact; 3]>> {
        // The sides of a triangle that aren't given lines.
        let open = |triangle: usize| {
            let pairs = sides(&self.triangles[triangle]).map(|[a, b]| pair(a, b));
            pairs.filter(|side| !self.lines.contains(side)).collect::<Vec<_>>()
        };
        let mut beside: HashMap<[usize; 2], Vec<usize>> = HashMap::new();
        for triangle in 0..self.triangles.len() {
            open(triangle).into_iter().for_each(|side| beside.entry(side).or_default().push(triangle));
        }
        let mut areas = groups(self.triangles.len(), |triangle| {
            open(triangle).iter().flat_map(|side| &beside[side]).copied().collect::<Vec<_>>()
        });
        // An open side without a neighbour is the end of everything, so nothing encloses this.
        areas.retain(|area| area.iter().flat_map(|triangle| open(*triangle)).all(|side| beside[&side].len() > 1));
        areas.into_iter().map(|area| area.into_iter().map(|triangle| self.triangle(triangle)).collect()).collect()
    }
}

/// Divides a flat area into triangles, without gaps: everything between the outermost points. The lines stay edges of
/// triangles; they may cross and touch each other. All must be in one plane, whose front points in this direction.
/// Nothing if the direction has no length.
pub fn divide(
    front: Vector,
    corners: &[Exact],
    lines: impl IntoIterator<Item = [Exact; 2]>,
    join: Join,
) -> Option<Divided> {
    let front = front.unit()?;
    let aside = Vector::AXES.into_iter().min_by(|a, b| a.dot(front).abs().total_cmp(&b.dot(front).abs()))?;
    let right = aside.cross(front).unit()?;
    let mut plan = Plan { across: [right, front.cross(right)], points: Vec::new(), seen: Vec::new() };
    corners.iter().for_each(|corner| _ = plan.number(*corner));
    let corners = plan.points.len();
    let lines = plan.split(lines);
    let mut edges: Vec<[usize; 2]> = lines.iter().copied().collect();
    let is_free = |pair, edges: &[[usize; 2]]| !edges.iter().any(|edge| *edge == pair || plan.cross(pair, *edge));
    // Lines that hardly miss a point make narrow triangles, so they only get the place that is left. Without them there
    // would be gaps.
    let mut late = Vec::new();
    for pair in plan.pairs(corners, join) {
        if !is_free(pair, &edges) {
            continue;
        }
        if plan.on(pair, APART).next().is_none() {
            edges.push(pair);
        } else if plan.on(pair, ON_IT).next().is_none() {
            late.push(pair);
        }
    }
    for pair in late {
        if is_free(pair, &edges) {
            edges.push(pair);
        }
    }
    Some(Divided { triangles: plan.triangles(&edges), points: plan.points, lines })
}

/// The points of an area, by their numbers.
struct Plan {
    /// The directions in which the area reaches.
    across: [Vector; 2],
    points: Vec<Exact>,
    /// The points as a drawing of the front.
    seen: Vec<Vector>,
}

impl Plan {
    /// The number of a point; it is added if there is none at its place.
    fn number(&mut self, point: Exact) -> usize {
        let [x, y] = self.across.map(|axis| axis.dot(point.real()));
        let here = Vector([x, y, 0.0]);
        self.seen.iter().position(|other| (*other - here).length() < APART).unwrap_or_else(|| {
            self.points.push(point);
            self.seen.push(here);
            self.points.len() - 1
        })
    }

    fn turn(&self, corners: [usize; 3]) -> f64 {
        turn(corners.map(|at| self.seen[at]))
    }

    fn length(&self, [a, b]: [usize; 2]) -> f64 {
        (self.seen[b] - self.seen[a]).length()
    }

    /// The points that the line between two others is this `near` to, and how far each is on the way.
    fn on(&self, [a, b]: [usize; 2], near: f64) -> impl Iterator<Item = (f64, usize)> {
        let (from, way, length) = (self.seen[a], self.seen[b] - self.seen[a], self.length([a, b]));
        let others = (0..self.seen.len()).filter(move |point| *point != a && *point != b);
        let parts = others.map(move |point| ((self.seen[point] - from).dot(way) / (length * length), point));
        parts.filter(move |(part, point)| (0.0..=1.0).contains(part) && self.turn([a, b, *point]).abs() < near * length)
    }

    /// Whether two lines cross between their ends.
    fn cross(&self, [a, b]: [usize; 2], [c, d]: [usize; 2]) -> bool {
        let are_apart = |line: [usize; 2], [a, b]: [usize; 2]| {
            let [first, second] = [a, b].map(|end| self.turn([line[0], line[1], end]) > 0.0);
            first != second
        };
        a != c && a != d && b != c && b != d && are_apart([a, b], [c, d]) && are_apart([c, d], [a, b])
    }

    /// Divides lines where they cross each other or go through points.
    fn split(&mut self, given: impl IntoIterator<Item = [Exact; 2]>) -> BTreeSet<[usize; 2]> {
        let mut lines: Vec<[usize; 2]> = Vec::new();
        for [a, b] in given {
            let line = pair(self.number(a), self.number(b));
            if line[0] != line[1] && !lines.contains(&line) {
                lines.push(line);
            }
        }
        for (at, line) in lines.iter().enumerate() {
            for other in lines[at + 1..].iter().filter(|other| self.cross(*line, **other)).collect::<Vec<_>>() {
                let [line, other] = [line, other].map(|ends| ends.map(|end| self.points[end]));
                crossing(line, other).map(|point| self.number(point));
            }
        }
        let mut pieces = BTreeSet::new();
        for [a, b] in lines {
            let mut stops: Vec<(f64, usize)> = [(0.0, a), (1.0, b)].into_iter().chain(self.on([a, b], APART)).collect();
            stops.sort_by(|a, b| a.0.total_cmp(&b.0));
            pieces.extend(stops.windows(2).map(|ends| pair(ends[0].1, ends[1].1)));
        }
        pieces
    }

    /// All pairs of points, the ones to join first in front.
    fn pairs(&self, corners: usize, join: Join) -> Vec<[usize; 2]> {
        let mut order: Vec<usize> = (0..self.points.len()).collect();
        // Points in a row count as in a row although they were calculated.
        let place = |point: &usize| self.points[*point].real().map(|value| (value / APART * 100.0).round() as i64).0;
        order[corners..].sort_by_cached_key(place);
        let pairs = order.iter().enumerate().flat_map(|(at, a)| order[at + 1..].iter().map(|b| pair(*a, *b)));
        let mut pairs: Vec<_> = pairs.collect();
        if join == Join::Nearest {
            pairs.sort_by(|a, b| self.length(*a).total_cmp(&self.length(*b)));
        }
        pairs
    }

    /// The triangles that edges enclose without any point in them.
    fn triangles(&self, edges: &[[usize; 2]]) -> Vec<[usize; 3]> {
        // For every point the ones with a lower number that it is joined with.
        let mut below = vec![BTreeSet::new(); self.points.len()];
        edges.iter().for_each(|[a, b]| _ = below[*b].insert(*a));
        let corners = below.iter().enumerate().flat_map(|(c, joined)| {
            let below = &below;
            joined.iter().flat_map(move |b| below[*b].intersection(joined).map(move |a| [*a, *b, c]))
        });
        let forward = |[a, b, c]: [usize; 3]| if self.turn([a, b, c]) > 0.0 { [a, b, c] } else { [a, c, b] };
        let is_empty = |corners: &[usize; 3]| {
            let holds = |point: usize| sides(corners).all(|[a, b]| self.turn([a, b, point]) > 0.0);
            !(0..self.points.len()).any(holds)
        };
        corners.map(forward).filter(is_empty).collect()
    }
}
