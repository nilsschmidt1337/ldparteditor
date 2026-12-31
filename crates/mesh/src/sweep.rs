use crate::{Matrix, Placement, Scalar, Vector, cells::Cells};

/// Ends of a path that are at most this far apart, along all axes together, belong together.
const JOINED: f64 = 0.1;
/// Lengths below this are none.
const TINY: f64 = 1e-6;
/// Corners of a surface closer than this are the same.
const SAME_CORNER: f64 = 1e-3;
/// Up to this angle in degrees between its halves a surface with four corners stays whole.
const BENT: f64 = 0.95;
/// Nothing is made if it would have more surfaces than this.
const MOST_FACES: f64 = 200_000.0;
/// Of more ends of lines in one place only the first ones are looked at.
const MOST_ENDS: usize = 1000;

/// A line from one point to another.
pub type Segment = [Vector; 2];

/// A shape made of lines, in the coordinates of the line that gives its place, size and direction: that one goes from
/// the first path straight to the second.
#[derive(Clone, Copy, Debug)]
pub struct Profile<'a> {
    /// The lines of the shape. One without length, in both shapes, leaves an edge along the path.
    pub segments: &'a [Segment],
    /// The line that gives its place.
    pub direction: Segment,
}

/// How a shape is led along two paths. Its place and size follow the first path, its turning the second one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sweep<S = f64> {
    /// Longer pieces of a path are divided.
    pub longest: S,
    /// How often the first shape changes into the second or back on the way.
    pub changes: u32,
    /// How abrupt a change is: 1 is even, 10 like an S, 100 all at once.
    pub curve: S,
    /// Where the middle of a change is, from 0 to 1.
    pub centre: S,
    /// By how many degrees the shape is turned from the start to the end.
    pub turn: S,
    /// Whether the shape is widened in bends, so that what is between them keeps its width.
    pub widened: bool,
    /// Whether fronts and backs are swapped.
    pub inverted: bool,
}

/// What a shape leaves behind on its way.
#[derive(Clone, Debug, Default)]
pub struct Swept {
    /// Surfaces with three or four corners.
    pub faces: Vec<Vec<Vector>>,
    /// Edges along the path.
    pub edges: Vec<Segment>,
    /// The shape at every point of the path, and by how many degrees the path bends there.
    pub places: Vec<(f64, Vec<Segment>)>,
}

impl<S: Scalar> Default for Sweep<S> {
    /// Changes once, like an S.
    fn default() -> Self {
        let [longest, curve, centre, turn] = [100_000.0, 10.0, 0.5, 0.0].map(S::near);
        Self { longest, changes: 1, curve, centre, turn, widened: false, inverted: false }
    }
}

impl<S: Scalar> Sweep<S> {
    /// The same in another kind of number.
    pub fn to<T: Scalar>(self) -> Sweep<T> {
        let [longest, curve, centre, turn] =
            [self.longest, self.curve, self.centre, self.turn].map(|value| T::near(value.real()));
        let Self { changes, widened, inverted, .. } = self;
        Sweep { longest, changes, curve, centre, turn, widened, inverted }
    }
}

impl Sweep {
    /// Leads a shape along two paths while it changes into another one. The lines of a path may be in any order and
    /// direction.
    ///
    /// Nothing if the paths or the shapes don't have equally many lines, a direction has no length, there would be too
    /// many surfaces, or numbers are too large to calculate with.
    pub fn along(&self, paths: [&[Segment]; 2], shapes: [Profile<'_>; 2]) -> Option<Swept> {
        let [from, to] = [self.normal(&shapes[0])?, self.normal(&shapes[1])?];
        if paths[0].len() != paths[1].len() || from.len() != to.len() {
            return None;
        }
        let ([first, second], is_circle) = (paths.map(|path| chained(path).0), chained(paths[1]).1);
        let pairs = self.divided(first.into_iter().zip(second).map(|(a, b)| [a, b]).collect(), from.len())?;
        let count = pairs.len();
        let place = |step: usize| {
            // The way back from the end tells how the shape stands there.
            let last = pairs[count - 1];
            let back = last.map(|[a, b]| [b, a]);
            let (before, after, side) = match step {
                0 => (if is_circle { last } else { pairs[0] }, pairs[0], 1.0),
                _ if step < count => (pairs[step - 1], pairs[step], 1.0),
                _ if is_circle => (last, pairs[0], 1.0),
                _ => (back, back, -1.0),
            };
            let (stand, bend) = self.stand(before, after, side);
            let turn = Matrix::rotation(Vector::AXES[2], self.turn * step as f64 / count as f64);
            let origin = if step < count { after[0][0] } else { last[0][1] };
            let (own, part) = (Placement { matrix: stand * turn, offset: origin }, self.change(step, count));
            let shape = from.iter().zip(&to).map(|(a, b)| [0, 1].map(|end| own * a[end].toward(b[end], part)));
            (bend, shape.collect::<Vec<_>>())
        };
        let places: Vec<_> = (0..=count).map(place).collect();
        let is_edge: Vec<_> = from.iter().zip(&to).map(|(a, b)| a[0] == a[1] && b[0] == b[1]).collect();
        // Every line of the shape on its way from one place to the next.
        let ways = || places.windows(2).flat_map(|pair| pair[0].1.iter().zip(&pair[1].1));
        let edges = ways().zip(is_edge.iter().cycle()).filter(|(_, is_edge)| **is_edge);
        let edges = edges.map(|((a, b), _)| [a[0], b[0]]).collect();
        let faces = ways().flat_map(|(a, b)| surface(*a, *b)).collect();
        let is_usable = places.iter().flat_map(|(_, shape)| shape).flatten().all(|point| point.is_finite());
        is_usable.then_some(Swept { faces, edges, places })
    }

    /// The lines of a shape, seen from its direction: that goes from the origin to -1 on the y axis.
    fn normal(&self, shape: &Profile<'_>) -> Option<Vec<Segment>> {
        let [origin, end] = shape.direction;
        let way = end - origin;
        let size = 1.0 / Some(way.length()).filter(|length| *length > 0.0)?;
        let turn = Matrix::rotation(Vector::AXES[2], (-way[0]).atan2(-way[1]).to_degrees());
        let matrix = Matrix::scale(Vector([if self.inverted { -size } else { size }, size, size])) * turn;
        Some(shape.segments.iter().map(|ends| ends.map(|point| matrix * (point - origin))).collect())
    }

    /// Cuts lines that are too long on either path, on both alike.
    fn divided(&self, pairs: Vec<[Segment; 2]>, sides: usize) -> Option<Vec<[Segment; 2]>> {
        let pieces = |[a, b]: Segment| {
            if self.longest > 0.0 { ((b - a).length() / self.longest).floor() + 1.0 } else { 1.0 }
        };
        let counts: Vec<f64> = pairs.iter().map(|[a, b]| pieces(*a).max(pieces(*b))).collect();
        if counts.iter().sum::<f64>() * sides.max(1) as f64 > MOST_FACES {
            return None;
        }
        let cut = |(pair, count): ([Segment; 2], f64)| {
            (0..count as usize).map(move |at| {
                pair.map(|[from, to]| {
                    let step = (to - from) * (1.0 / count);
                    let start = from + step * at as f64;
                    [start, start + step]
                })
            })
        };
        Some(pairs.into_iter().zip(counts).flat_map(cut).collect()).filter(|pairs: &Vec<_>| !pairs.is_empty())
    }

    /// How much of the second shape there is after some of so many steps, from 0 to 1.
    fn change(&self, step: usize, count: usize) -> f64 {
        let way = (step as f64 * f64::from(self.changes)) % (2 * count) as f64 / count as f64;
        let way = if way > 1.0 { 2.0 - way } else { way };
        if self.curve == 1.0 || self.curve.abs() < TINY {
            return way;
        }
        let at = |way: f64| 1.0 / (1.0 + (-self.curve * (way - self.centre)).exp());
        // Far away from the middle of the change nothing changes that could be calculated.
        let whole = at(1.0) - at(0.0);
        if whole == 0.0 { way } else { (at(way) - at(0.0)) / whole }
    }

    /// How the shape stands between two pieces of the paths, and by how many degrees they bend there. `side` is -1 if
    /// they were followed backwards.
    fn stand(&self, before: [Segment; 2], after: [Segment; 2], side: f64) -> (Matrix, f64) {
        let (old, new) = (upright(before), upright(after));
        let normal = unit_or_zero(new + old);
        let cosine = normal.dot(old).min(1.0);
        let across = after[0][0] - after[1][0];
        let widening = if self.widened && cosine > TINY { across.length() / cosine } else { across.length() };
        let columns = [normal * (side * widening), across, normal.cross(across) * side];
        (Matrix::from_columns(columns), 2.0 * cosine.acos().to_degrees())
    }
}

fn unit_or_zero(vector: Vector) -> Vector {
    vector.unit().filter(|_| vector.length() > TINY).unwrap_or_default()
}

/// The direction at right angles to what is between two pieces of the paths.
fn upright([[a, b], [c, d]]: [Segment; 2]) -> Vector {
    unit_or_zero(unit_or_zero((d - a).cross(b - a)) + unit_or_zero((d - c).cross(a - c)))
}

/// The lines of a path one behind the other, each from where the one before it ended, and whether they come back to
/// where they started. A circle starts with its first line.
fn chained(lines: &[Segment]) -> (Vec<Segment>, bool) {
    // Ends have numbers: two for each line, so that the last bit tells which of them it is.
    let ends: Vec<Vector> = lines.iter().flatten().copied().collect();
    let mut cells = Cells::new(JOINED);
    ends.iter().enumerate().for_each(|(end, point)| cells.add(*point, end));
    // The end of another line that belongs to an end.
    let nearest = |end: usize| {
        let others = cells.near(ends[end]).take(MOST_ENDS).filter(|other| other / 2 != end / 2);
        let distance = |other: usize| (ends[end] - ends[other]).0.iter().map(|value| value.abs()).sum::<f64>();
        let nearest = others.map(|other| (distance(other), other)).filter(|(distance, _)| *distance <= JOINED);
        nearest.min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1))).map(|(_, other)| other)
    };
    let mut next: Vec<Option<usize>> = (0..ends.len()).map(nearest).collect();
    let is_circle = next.iter().all(Option::is_some);
    if let Some(before) = next.first().copied().flatten().filter(|_| is_circle) {
        (next[before], next[0]) = (None, None);
    }
    let mut is_used = vec![false; lines.len()];
    let mut path = Vec::with_capacity(lines.len());
    let free = (0..ends.len()).filter(|end| next[*end].is_none());
    // Last what is left of further circles.
    for start in free.chain((0..ends.len()).step_by(2)) {
        let mut at = Some(start);
        while let Some(end) = at.filter(|end| !std::mem::replace(&mut is_used[end / 2], true)) {
            path.push([ends[end], ends[end ^ 1]]);
            at = next[end ^ 1];
        }
    }
    (path, is_circle)
}

/// What a line covers on its way from one place to the next.
fn surface([a, b]: Segment, [c, d]: Segment) -> Vec<Vec<Vector>> {
    let is_same = |(a, b, _): &(Vector, Vector, usize)| (*a - *b).length() < SAME_CORNER;
    // For every side which corner goes if it has no length.
    let short: Vec<_> = [(a, b, 1), (b, d, 2), (d, c, 2), (c, a, 3)].into_iter().filter(is_same).collect();
    let mut corners = vec![a, b, d, c];
    match short[..] {
        [] => {
            let [one, other] = [(c - a).cross(d - a), (d - a).cross(b - a)];
            let is_flat = one.cross(other).length() < BENT.to_radians().sin() * one.length() * other.length();
            if is_flat { vec![corners] } else { vec![vec![a, d, c], vec![a, b, d]] }
        }
        [(.., gone)] => {
            corners.remove(gone);
            vec![corners]
        }
        _ => vec![],
    }
}
