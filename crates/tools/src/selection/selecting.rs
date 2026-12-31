use std::collections::{BTreeSet, HashMap, HashSet};
use std::ops::Range;

use ldraw::{
    Audience, Colour, Document, Drawn, FileKey, Library, LineId, Outline, Placed, Point, ShapeKind, Solid, flatten,
};
use mesh::{Vector, VertexKey, pair};

use super::{Growth, Kinds, Selection, keyed};
use crate::welding::Welding;

/// Finds what belongs together in a part, starting from what is selected.
///
/// Every answer is a new selection. What spreads over points, edges or planes takes single shapes of a subpart, and
/// only keeps it as a whole if it was selected so. Otherwise a subpart is in the answer as a whole if all of its shapes
/// are.
pub struct Selecting<'a> {
    selection: &'a Selection,
    shapes: Vec<Item>,
    files: Vec<File>,
}

/// A shape and what is known about it.
struct Item {
    placed: Placed,
    is_held: bool,
    is_hidden: bool,
}

/// A line that puts something somewhere as a whole: a file, with the shapes that come with it, or a solid body.
struct File {
    line: LineId,
    colour: Colour,
    shapes: Range<usize>,
    /// Whether it is a moved copy of a body. It goes along with that one, so that it would move twice if both did.
    follows: bool,
    is_held: bool,
    is_hidden: bool,
}

/// How far a selection spreads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// To everything that is like it, wherever it is.
    Alike,
    /// To what touches it.
    Touching,
    /// To what touches it, what touches that, and so on.
    Connected,
}

/// What an answer holds, before it is known which files are in it as a whole.
struct Taken {
    /// Which shapes.
    shapes: Vec<bool>,
    /// Which files may be taken as a whole.
    files: Vec<bool>,
    points: Vec<Point>,
}

/// The directions of surfaces that lie in one plane have at least this cosine.
const PARALLEL: f64 = 0.999;
/// How far corners may be from a plane they lie in.
const FLAT: f64 = 0.01;

impl<'a> Selecting<'a> {
    /// Looks at a part. `file` is where the part itself is in the library.
    pub fn new(
        document: &Document,
        file: Option<&FileKey>,
        library: &Library,
        selection: &'a Selection,
        hidden: &Selection,
    ) -> Self {
        let item = |placed: Placed| {
            let is_point = placed.shape.kind() == ShapeKind::Vertex;
            let is_held = selection.holds(&placed)
                || is_point && selection.points.contains_key(&VertexKey::new(placed.shape.points()[0]));
            Item { is_held, is_hidden: hidden.holds(&placed), placed }
        };
        let shapes: Vec<Item> = flatten(document, file, library).shapes.into_iter().map(item).collect();
        let mut files = Vec::new();
        let mut at = 0;
        for drawn in Outline::new(document).items.iter().filter(|item| item.audience != Audience::WithTextures) {
            let start = at;
            at += shapes[at..].iter().take_while(|item| item.placed.line == drawn.line).count();
            let line = document.line_at(drawn.position);
            if let Some(own @ (Drawn::Reference(_) | Drawn::Solid { .. })) =
                line.and_then(|line| Drawn::of(line.meaning()))
            {
                files.push(File {
                    line: drawn.line,
                    colour: own.colour(),
                    shapes: start..at,
                    follows: matches!(own, Drawn::Solid { solid: Solid::Copy { .. }, .. }),
                    is_held: selection.lines.contains(&drawn.line),
                    is_hidden: hidden.lines.contains(&drawn.line),
                });
            }
        }
        Self { selection, shapes, files }
    }

    /// Everything of these kinds that is `wanted`, by whether it is hidden and selected. Subparts are only taken as a
    /// whole if all kinds are.
    fn every(&self, kinds: Kinds, wanted: impl Fn(bool, bool) -> bool) -> Taken {
        let has = |item: &Item| kinds.has(item.placed.shape.kind());
        let whole = |file: &File| kinds == Kinds::ALL && !file.follows;
        Taken {
            shapes: self.which(|item| has(item) && wanted(item.is_hidden, item.is_held)),
            files: self.which_files(|file| whole(file) && wanted(file.is_hidden, file.is_held)),
            points: if kinds.points { self.points(|item| wanted(item.is_hidden, false)) } else { Vec::new() },
        }
    }

    /// Everything of these kinds. Subparts are only taken as a whole if all kinds are.
    pub fn all(&self, kinds: Kinds, with_hidden: bool) -> Selection {
        self.selected(self.every(kinds, |is_hidden, _| with_hidden || !is_hidden))
    }

    /// Everything of these kinds that is shown and not selected.
    pub fn inverse(&self, kinds: Kinds) -> Selection {
        let mut taken = self.every(kinds, |is_hidden, is_held| !is_hidden && !is_held);
        let held = self.held_points();
        taken.points.retain(|point| !held.contains(&VertexKey::new(*point)));
        self.selected(taken)
    }

    /// Everything of these kinds in a colour that is selected.
    pub fn same_colours(&self, kinds: Kinds, with_hidden: bool) -> Selection {
        let colours = self.held_colours();
        let sees = |is_hidden: bool| with_hidden || !is_hidden;
        let files = self.which_files(|file| {
            kinds == Kinds::ALL && !file.follows && colours.contains(&file.colour) && sees(file.is_hidden)
        });
        let mut shapes = self.which(|item| {
            let is_point = item.placed.shape.kind() == ShapeKind::Vertex;
            !is_point && kinds.has(item.placed.shape.kind()) && colours.contains(&item.placed.shape.colour)
        });
        self.fill(&mut shapes, &files);
        shapes.iter_mut().zip(&self.shapes).for_each(|(taken, item)| *taken &= sees(item.is_hidden));
        self.selected(Taken { shapes, files, points: Vec::new() })
    }

    /// What is like the selection or around it, as `growth` says.
    pub fn grown(&self, reach: Reach, kinds: Kinds, growth: &Growth) -> Selection {
        let filter = Filter::new(self, kinds, growth);
        let mut taken = match reach {
            Reach::Alike => self.alike(&filter),
            _ => self.spread(&filter, reach == Reach::Connected),
        };
        let has = |item: &Item| filter.kinds.has(item.placed.shape.kind());
        taken.shapes.iter_mut().zip(&self.shapes).for_each(|(taken, item)| *taken &= has(item));
        if growth.whole_subparts && !growth.without_subparts {
            for (file, whole) in self.files.iter().zip(&mut taken.files) {
                if taken.shapes[file.shapes.clone()].contains(&true) {
                    *whole = true;
                    taken.shapes[file.shapes.clone()].fill(true);
                }
            }
        }
        self.selected(taken)
    }

    fn alike(&self, filter: &Filter<'_>) -> Taken {
        if !filter.growth.same_direction {
            let shapes = self.which(|item| filter.fits(item));
            return Taken { shapes, files: self.which_files(|file| filter.fits_file(file)), points: Vec::new() };
        }
        let normals = self.normals();
        let starts = self.shapes.iter().zip(&normals).filter(|(item, _)| filter.is_start(item));
        let starts: HashMap<_, _> =
            starts.filter_map(|(_, normal)| Some((normal.as_ref()?.map(f64::to_bits).0, (*normal)?))).collect();
        let starts: Vec<Vector> = starts.into_values().collect();
        let limit = filter.angle();
        // Most directions can be told apart without their angle.
        let least = limit.to_radians().cos() - 1e-9;
        let is_parallel = |normal: Vector| {
            starts.iter().any(|start| normal.dot(*start).abs() > least && folded(normal.angle(*start)) <= limit)
        };
        let fits = |(item, normal): (&Item, &Option<Vector>)| filter.fits(item) && normal.is_some_and(is_parallel);
        let shapes = self.shapes.iter().zip(&normals).map(fits).collect();
        Taken { shapes, files: vec![false; self.files.len()], points: Vec::new() }
    }

    /// Goes from shape to shape over shared points or edges.
    fn spread(&self, filter: &Filter<'_>, is_endless: bool) -> Taken {
        let growth = filter.growth;
        let over_points = !growth.by_edges && !growth.stops_at_edges;
        let over_edges = !over_points || growth.same_direction;
        let net = Net::new(&self.shapes, if growth.joins { growth.distance.to_f64() } else { 0.0 }, over_edges);
        let normals = if growth.same_direction { self.normals() } else { Vec::new() };
        let is_face = |at: usize| self.shapes[at].placed.shape.kind().is_face();
        let starts = |at: &usize| {
            let item = &self.shapes[*at];
            item.is_held && filter.fits(item) && (!growth.stops_at_edges || is_face(*at))
        };
        let mut last: Vec<usize> = (0..self.shapes.len()).filter(starts).collect();
        let mut taken = vec![false; self.shapes.len()];
        // Every point and edge leads on only once, however many shapes use it.
        let mut reached = vec![false; net.users.len()];
        let mut crossed = HashSet::new();
        let mut is_first = true;
        loop {
            let mut next: Vec<usize> = Vec::new();
            for &at in &last {
                taken[at] = true;
                for &number in net.ends(at) {
                    if !std::mem::replace(&mut reached[number], true) && over_points {
                        next.extend(&net.users[number]);
                    }
                }
                if over_edges {
                    let edges = if growth.stops_at_edges { net.open_edges(at) } else { edges(net.ends(at)) };
                    edges
                        .into_iter()
                        .filter(|edge| crossed.insert(*edge))
                        .for_each(|edge| next.extend(net.beside(edge)));
                }
            }
            if last.is_empty() || (!is_first && !is_endless) {
                break;
            }
            is_first = false;
            let fits = |to: usize| filter.fits(&self.shapes[to]) && (!growth.stops_at_edges || is_face(to));
            next.retain(|&to| !taken[to] && fits(to));
            next.sort_unstable();
            next.dedup();
            if growth.same_direction {
                next.retain(|&to| !is_face(to) || self.continues(to, &net, &taken, &normals, filter));
            }
            last = next;
        }
        if growth.stops_at_edges {
            for at in (0..taken.len()).filter(|at| !is_face(*at)) {
                let item = &self.shapes[at];
                let ends = net.ends(at);
                taken[at] = item.placed.shape.kind() != ShapeKind::Vertex
                    && filter.fits(item)
                    && ends.iter().all(|number| reached[*number])
                    && (!growth.by_edges || net.neighbours(at).any(|other| taken[other] && is_face(other)));
            }
        }
        let points = if filter.kinds.points {
            let corners = self.shapes.iter().enumerate().flat_map(|(at, item)| {
                item.placed.shape.points().iter().zip(&net.corners[at]).map(|(point, number)| (*point, *number))
            });
            corners.filter(|(_, number)| reached[*number]).map(|(point, _)| point).collect()
        } else {
            Vec::new()
        };
        let files = self.which_files(|file| file.is_held && !growth.stops_at_edges && filter.fits_file(file));
        Taken { shapes: taken, files, points }
    }

    /// Whether a surface goes on in the direction of all surfaces it shares an edge with, and there is one.
    fn continues(&self, at: usize, net: &Net, taken: &[bool], normals: &[Option<Vector>], filter: &Filter<'_>) -> bool {
        let limit = filter.growth.angle.abs().to_f64();
        let clockwise = |at: usize| self.shapes[at].placed.clockwise;
        let is_beside = |other: &usize| taken[*other] && self.shapes[*other].placed.shape.kind().is_face();
        let mut beside = net.neighbours(at).filter(is_beside).peekable();
        beside.peek().is_some()
            && beside.all(|other| {
                let (Some(a), Some(b)) = (normals[at], normals[other]) else { return false };
                let knows_front = clockwise(at).and(clockwise(other)).is_some() && !filter.growth.angle.is_negative();
                let angle = a.angle(b);
                (if knows_front { angle } else { folded(angle) }) <= limit
            })
    }

    /// What is selected and all shown surfaces of these kinds in the planes of selected ones.
    pub fn same_plane(&self, kinds: Kinds) -> Selection {
        let normals = self.normals();
        // A large flat area has many surfaces, but only one plane.
        let mut planes: HashMap<[i64; 4], (Vector, f64)> = HashMap::new();
        for (item, normal) in self.shapes.iter().zip(&normals).filter(|(item, _)| item.is_held) {
            if let Some(normal) = normal {
                let way = normal.dot(item.placed.shape.points()[0].real());
                let [x, y, z] = normal.map(|part| (part * 1e5).round() as i64).0;
                planes.insert([x, y, z, (way / FLAT * 10.0).round() as i64], (*normal, way));
            }
        }
        let planes: Vec<(Vector, f64)> = planes.into_values().collect();
        let lies_in_one = |item: &Item, normal: Vector| {
            let corners: Vec<Vector> = item.placed.shape.points().iter().map(|point| point.real()).collect();
            planes.iter().any(|(plane, way)| {
                normal.dot(*plane).abs() > PARALLEL && corners.iter().all(|at| (plane.dot(*at) - way).abs() < FLAT)
            })
        };
        let is_taken = |(item, normal): (&Item, &Option<Vector>)| {
            let can_be = !item.is_hidden && kinds.has(item.placed.shape.kind());
            item.is_held || can_be && normal.is_some_and(|normal| lies_in_one(item, normal))
        };
        let shapes = self.shapes.iter().zip(&normals).map(is_taken).collect();
        self.with_own_points(shapes)
    }

    /// Points that no shape uses.
    pub fn isolated(&self) -> Selection {
        let is_point = |item: &Item| item.placed.shape.kind() == ShapeKind::Vertex;
        let used: HashSet<VertexKey> = keys(self.shapes.iter().filter(|item| !is_point(item))).collect();
        let shapes = self.which(|item| is_point(item) && keys([item]).all(|key| !used.contains(&key)));
        let alone = self.shapes.iter().zip(&shapes).filter(|(_, is_taken)| **is_taken);
        let points = alone.map(|(item, _)| item.placed.shape.points()[0]).collect();
        self.selected(Taken { shapes, files: vec![false; self.files.len()], points })
    }

    /// What is selected, and every shown shape that has all its points selected.
    pub fn completed(&self) -> Selection {
        let held: HashSet<_> = self.selection.points.keys().copied().collect();
        let has_all = |item: &Item| keys([item]).all(|key| held.contains(&key));
        let shapes = self.which(|item| item.is_held || !item.is_hidden && has_all(item));
        self.with_own_points(shapes)
    }

    /// What is selected without all shapes of these kinds. Subparts that are selected as a whole stay so if
    /// `keeps_files`, else only their other shapes stay.
    pub fn without(&self, kinds: Kinds, keeps_files: bool) -> Selection {
        let is_kept = |item: &Item| item.is_held && !kinds.has(item.placed.shape.kind());
        let mut shapes = self.which(is_kept);
        let files = self.which_files(|file| file.is_held && keeps_files);
        self.fill(&mut shapes, &files);
        let points = if kinds.points { Vec::new() } else { self.own_points() };
        self.selected(Taken { shapes, files, points })
    }

    fn which(&self, wanted: impl Fn(&Item) -> bool) -> Vec<bool> {
        self.shapes.iter().map(wanted).collect()
    }

    fn which_files(&self, wanted: impl Fn(&File) -> bool) -> Vec<bool> {
        self.files.iter().map(wanted).collect()
    }

    /// Takes all shapes of some files.
    fn fill(&self, shapes: &mut [bool], files: &[bool]) {
        for (file, _) in self.files.iter().zip(files).filter(|(_, is_taken)| **is_taken) {
            shapes[file.shapes.clone()].fill(true);
        }
    }

    /// Some shapes, with the points and the whole files that are selected.
    fn with_own_points(&self, shapes: Vec<bool>) -> Selection {
        let files = self.which_files(|file| file.is_held);
        self.selected(Taken { shapes, files, points: self.own_points() })
    }

    fn own_points(&self) -> Vec<Point> {
        self.selection.points.values().copied().collect()
    }

    /// Where the front of every surface points to.
    fn normals(&self) -> Vec<Option<Vector>> {
        self.shapes.iter().map(|item| normal(&item.placed)).collect()
    }

    fn points(&self, wanted: impl Fn(&Item) -> bool) -> Vec<Point> {
        let items = self.shapes.iter().filter(|item| wanted(item));
        items.flat_map(|item| item.placed.shape.points().iter().copied()).collect()
    }

    /// Selected points, with those of files that are selected as a whole.
    fn held_points(&self) -> HashSet<VertexKey> {
        let whole = self.files.iter().filter(|file| file.is_held).flat_map(|file| &self.shapes[file.shapes.clone()]);
        self.selection.points.keys().copied().chain(keys(whole)).collect()
    }

    fn held_colours(&self) -> HashSet<Colour> {
        let shapes = self.shapes.iter().filter(|item| item.is_held && item.placed.shape.kind() != ShapeKind::Vertex);
        let files = self.files.iter().filter(|file| file.is_held).map(|file| file.colour);
        shapes.map(|item| item.placed.shape.colour).chain(files).collect()
    }

    fn selected(&self, taken: Taken) -> Selection {
        // Points inside a file are in the answer as points.
        let is_shape = |at: &usize| self.shapes[*at].placed.shape.kind() != ShapeKind::Vertex;
        let mut lines = BTreeSet::new();
        for (file, _) in self.files.iter().zip(&taken.files).filter(|(_, may_be_whole)| **may_be_whole) {
            if file.shapes.clone().filter(is_shape).all(|at| taken.shapes[at]) {
                lines.insert(file.line);
            }
        }
        let mut inside = BTreeSet::new();
        for at in (0..self.shapes.len()).filter(|at| taken.shapes[*at]) {
            let placed = &self.shapes[at].placed;
            match placed.inside {
                None => {
                    lines.insert(placed.line);
                }
                Some(place) if is_shape(&at) && !lines.contains(&placed.line) => {
                    inside.insert((placed.line, place));
                }
                Some(_) => {}
            }
        }
        Selection { lines, inside, points: keyed(taken.points) }
    }
}

/// Which shapes a growing selection takes.
struct Filter<'a> {
    growth: &'a Growth,
    kinds: Kinds,
    colours: HashSet<Colour>,
}

impl<'a> Filter<'a> {
    fn new(part: &'a Selecting<'_>, kinds: Kinds, growth: &'a Growth) -> Self {
        let kinds = if growth.same_kind {
            let held: Vec<_> = part.shapes.iter().filter(|item| item.is_held).collect();
            let has = |kinds: Kinds| held.iter().any(|item| kinds.has(item.placed.shape.kind()));
            Kinds {
                points: !part.held_points().is_empty(),
                lines: has(Kinds { lines: true, ..Kinds::NONE }),
                triangles: has(Kinds { triangles: true, ..Kinds::NONE }),
                quads: has(Kinds { quads: true, ..Kinds::NONE }),
                conditionals: has(Kinds { conditionals: true, ..Kinds::NONE }),
            }
        } else {
            kinds
        };
        Self { growth, kinds, colours: part.held_colours() }
    }

    /// Whether a shape can be taken or lead to others. Kinds that aren't wanted lead to others as well, unless the
    /// selection is to stay among its like.
    fn fits(&self, item: &Item) -> bool {
        let shape = &item.placed.shape;
        let growth = self.growth;
        shape.kind() != ShapeKind::Vertex
            && item.is_hidden == growth.hidden
            && !(growth.without_subparts && item.placed.inside.is_some())
            && (!growth.same_colour || self.colours.contains(&shape.colour))
            && (!(growth.same_colour || growth.same_kind) || self.kinds.has(shape.kind()))
    }

    fn fits_file(&self, file: &File) -> bool {
        file.is_hidden == self.growth.hidden
            && !self.growth.without_subparts
            && (!self.growth.same_colour || self.colours.contains(&file.colour))
            && (!self.growth.same_kind || file.is_held || !file.shapes.is_empty())
    }

    /// Whether others are compared with a shape.
    fn is_start(&self, item: &Item) -> bool {
        item.is_held && !(self.growth.without_subparts && item.placed.inside.is_some())
    }

    /// The largest angle, where front and back make no difference.
    fn angle(&self) -> f64 {
        folded(self.growth.angle.abs().to_f64())
    }
}

/// Which shapes share points.
struct Net {
    /// The numbers of the points of each shape.
    corners: Vec<Vec<usize>>,
    /// How many of them join it to others: a conditional line has two that don't.
    ends: Vec<usize>,
    /// The shapes at each point.
    users: Vec<Vec<usize>>,
    /// Points joined by an edge or a distance.
    lines: HashSet<[usize; 2]>,
    /// The shapes that have two points in common, if anybody needs to know.
    pairs: HashMap<[usize; 2], Vec<usize>>,
}

impl Net {
    fn new(shapes: &[Item], distance: f64, has_pairs: bool) -> Self {
        let welding = Welding::new(shapes.iter().map(|item| &item.placed), distance);
        let mut net = Self {
            corners: Vec::with_capacity(shapes.len()),
            ends: Vec::with_capacity(shapes.len()),
            users: vec![Vec::new(); welding.len()],
            lines: HashSet::new(),
            pairs: HashMap::new(),
        };
        for (at, item) in shapes.iter().enumerate() {
            let corners = welding.corners(&item.placed);
            corners.iter().for_each(|number| net.users[*number].push(at));
            let kind = item.placed.shape.kind();
            let ends = if kind == ShapeKind::Conditional { 2 } else { corners.len() };
            if (Kinds { lines: true, ..Kinds::NONE }).has(kind) {
                net.lines.extend(edges(&corners));
            }
            if has_pairs {
                edges(&corners[..ends]).into_iter().for_each(|edge| net.pairs.entry(edge).or_default().push(at));
            }
            net.ends.push(ends);
            net.corners.push(corners);
        }
        net
    }

    fn ends(&self, at: usize) -> &[usize] {
        &self.corners[at][..self.ends[at]]
    }

    /// The shapes that have two points.
    fn beside(&self, edge: [usize; 2]) -> &[usize] {
        self.pairs.get(&edge).map_or(&[], Vec::as_slice)
    }

    /// The edges around a surface where no line is.
    fn open_edges(&self, at: usize) -> Vec<[usize; 2]> {
        let corners = self.ends(at);
        let around = corners.iter().zip(corners.iter().cycle().skip(1)).filter(|(a, b)| a != b);
        around.map(|(a, b)| pair(*a, *b)).filter(|edge| !self.lines.contains(edge)).collect()
    }

    /// The shapes that share an edge with one.
    fn neighbours(&self, at: usize) -> impl Iterator<Item = usize> {
        let near = edges(self.ends(at)).into_iter().flat_map(|edge| self.beside(edge)).copied();
        near.filter(|other| *other != at).collect::<BTreeSet<usize>>().into_iter()
    }
}

/// All pairs of different points, each with the smaller number first.
fn edges(points: &[usize]) -> Vec<[usize; 2]> {
    let from = |at: usize| points[at + 1..].iter().map(move |other| (points[at], *other));
    let pairs = (0..points.len()).flat_map(from).filter(|(a, b)| a != b);
    pairs.map(|(a, b)| pair(a, b)).collect()
}

fn keys<'b>(items: impl IntoIterator<Item = &'b Item>) -> impl Iterator<Item = VertexKey> {
    items.into_iter().flat_map(|item| item.placed.shape.points()).map(|point| VertexKey::new(*point))
}

/// The direction of the front of a surface, with length 1.
fn normal(placed: &Placed) -> Option<Vector> {
    if !placed.shape.kind().is_face() {
        return None;
    }
    let points = placed.shape.points();
    let [a, b, c, d] = [0, 1, 2, points.len() - 1].map(|at| points[at].real());
    // The diagonals span the mean plane of a bent surface, and exactly the plane of a triangle.
    let normal = (c - a).cross(d - b) + (b - a).cross(c - a);
    if placed.clockwise == Some(true) { (-normal).unit() } else { normal.unit() }
}

/// An angle between directions of which nobody knows which way they point.
fn folded(angle: f64) -> f64 {
    angle.min(180.0 - angle)
}
