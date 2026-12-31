mod rays;
mod tree;

use std::collections::HashMap;
use std::ops::Range;
use std::sync::OnceLock;

use mesh::{Bounds, Placement, Vector};

use crate::scene::{Face, FaceMode, Instance, Layer, Look, Model, Occasion, Scene, Side, StrokeRule, Tag};
use crate::{Frame, View};
use rays::{Ray, Rays};
use tree::Tree;

/// What can be found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitKind {
    /// A surface.
    Face,
    /// A stroke of this layer.
    Stroke(Layer),
    /// One of the points that decide whether a stroke of [`Layer::Conditional`] is seen.
    Control,
}

/// Something in the picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// What it belongs to.
    pub tag: Tag,
    /// What it is in there, if it came with an [`Instance`] that has a tag of its own.
    pub inside: Option<Tag>,
    /// What it is.
    pub kind: HitKind,
    /// Where exactly, in the part.
    pub at: Vector<f64>,
    /// How far away that is.
    pub depth: f64,
    /// How many pixels beside it the point is.
    pub distance: f64,
}

impl Hit {
    /// Whether it was found at the same point of the part.
    pub fn is_at(&self, point: Vector) -> bool {
        (self.at - point).length() < SAME
    }
}

/// Which surfaces hide what is behind them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Covering {
    /// All of them.
    #[default]
    Every,
    /// Only those that nobody can see through. The others aren't found either.
    Opaque,
    /// None.
    Nothing,
}

/// How much farther away something may be than the surface in front of it and still count as on it, in pixels.
const COVER: f64 = 1.5;
/// How far apart points may be that are the same, as every shape brings its own ones.
const SAME: f64 = 0.001;

const KINDS: usize = Layer::COUNT + 2;

impl HitKind {
    const fn index(self) -> usize {
        match self {
            Self::Face => 0,
            Self::Control => 1,
            Self::Stroke(layer) => 2 + layer as usize,
        }
    }
}

/// What makes it quick to find things in a [`Model`]. It is made when it is first needed and goes with the model.
#[derive(Debug, Default)]
pub struct Trees {
    things: [OnceLock<Tree>; KINDS],
    corners: [OnceLock<Corners>; KINDS],
}

/// It only repeats what the model says, so models don't differ by it, and a copy that may be changed starts without.
impl PartialEq for Trees {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Clone for Trees {
    fn clone(&self) -> Self {
        Self::default()
    }
}

/// The different points that things of one kind have.
#[derive(Debug, Default)]
struct Corners {
    points: Vec<Vector<f32>>,
    /// Which of them each thing has, one thing after the other.
    numbers: Vec<u32>,
}

impl Model {
    fn count(&self, kind: HitKind) -> usize {
        match kind {
            HitKind::Face => self.faces.len(),
            HitKind::Stroke(layer) => self.layer(layer).len(),
            HitKind::Control => 2 * self.layer(Layer::Conditional).len(),
        }
    }

    fn ends(&self, kind: HitKind, at: usize) -> &[Vector<f32>] {
        match kind {
            HitKind::Face => &self.faces[at].corners,
            HitKind::Stroke(layer) => &self.layer(layer)[at].ends,
            HitKind::Control => match &self.layer(Layer::Conditional)[at / 2].controls {
                Some(controls) => &controls[at % 2..=at % 2],
                None => &self.layer(Layer::Conditional)[at / 2].ends[at % 2..=at % 2],
            },
        }
    }

    fn tag(&self, kind: HitKind, at: usize) -> Tag {
        match kind {
            HitKind::Face => self.faces[at].tag,
            HitKind::Stroke(layer) => self.layer(layer)[at].tag,
            HitKind::Control => self.layer(Layer::Conditional)[at / 2].tag,
        }
    }

    fn tree(&self, kind: HitKind) -> &Tree {
        let all = || Tree::new((0..self.count(kind)).map(|at| self.ends(kind, at)));
        self.trees.things[kind.index()].get_or_init(all)
    }

    fn corners(&self, kind: HitKind) -> &Corners {
        self.trees.corners[kind.index()].get_or_init(|| {
            let mut corners = Corners::default();
            let mut known = HashMap::new();
            for point in (0..self.count(kind)).flat_map(|at| self.ends(kind, at)) {
                let number = *known.entry(point.map(f32::to_bits).0).or_insert_with(|| {
                    corners.points.push(*point);
                    corners.points.len() as u32 - 1
                });
                corners.numbers.push(number);
            }
            corners
        })
    }
}

/// Everything within some pixels of the rectangle with these corners, however far away.
fn column([a, b]: [[f64; 2]; 2], margin: f64) -> Bounds {
    let of = |pick: fn(f64, f64) -> f64, margin, depth| {
        Vector([pick(a[0], b[0]) + margin, pick(a[1], b[1]) + margin, depth])
    };
    Bounds { low: of(f64::min, -margin, f64::NEG_INFINITY), high: of(f64::max, margin, f64::INFINITY) }
}

impl Scene {
    /// What can be found in a view, with its place in the scene. Pictures behind everything are never in the way.
    fn shown(&self, view: &View) -> impl Iterator<Item = (usize, &Instance)> {
        let is_found =
            |instance: &Instance| view.shows(instance) && !matches!(instance.occasion, Occasion::Backdrop(_));
        self.instances.iter().enumerate().filter(move |(_, instance)| is_found(instance))
    }

    /// The nearest surface at a point of the picture.
    pub fn face_at(&self, view: &View, x: f64, y: f64, covering: Covering) -> Option<Hit> {
        let rays = self.cast(view, &[Vector([x, y, f64::INFINITY])], covering, false);
        let Ray { depth, face: Some((instance, at)), .. } = rays.into_iter().next()? else { return None };
        let at_point = view.frame.unproject(x, y) + view.frame.away() * depth;
        Some(self.instances[instance as usize].hit(HitKind::Face, at as usize, at_point, depth, 0.0))
    }

    /// What of these kinds is within some pixels of a point, the nearest one first.
    pub fn strokes_at(
        &self,
        view: &View,
        [x, y]: [f64; 2],
        reach: f64,
        kinds: &[HitKind],
        covering: Covering,
    ) -> Vec<Hit> {
        let mut hits = Vec::new();
        for instance in self.shown(view).map(|(_, instance)| instance) {
            let to_screen = to_screen(&view.frame, instance);
            for kind in kinds {
                for at in instance.model.tree(*kind).near(&to_screen, column([[x, y]; 2], reach)) {
                    let ends = instance.model.ends(*kind, at);
                    let (Some(first), Some(last)) = (ends.first(), ends.last()) else { continue };
                    let [a, b] = [first, last].map(|end| to_screen * end.real());
                    let (part, distance) = nearest_on_segment(a, b, x, y);
                    if distance <= reach && is_shown(&view.look, instance, *kind, at, &to_screen) {
                        let [first, last] = [first, last].map(|end| instance.placement.to() * end.real());
                        let depth = a.toward(b, part)[2];
                        hits.push(instance.hit(*kind, at, first.toward(last, part), depth, distance));
                    }
                }
            }
        }
        // A steep surface hides a stroke on it only if it is in front of the stroke itself, not of the pointer.
        let covered = self.hides(view, hits.iter().map(|hit| view.frame.project(hit.at)).collect(), covering);
        let mut covered = covered.into_iter();
        hits.retain(|_| covered.next() == Some(false));
        hits.sort_by(|a, b| a.distance.total_cmp(&b.distance).then(a.depth.total_cmp(&b.depth)));
        hits
    }

    /// What of these kinds has all of its ends or corners in a rectangle with these corners, uncovered.
    pub fn within(&self, view: &View, corners: [[f64; 2]; 2], kinds: &[HitKind], covering: Covering) -> Vec<Hit> {
        let rectangle = column(corners, 0.0);
        let mut places: Vec<Vector> = Vec::new();
        // The places of all ends, one thing after the other.
        let mut ends: Vec<usize> = Vec::new();
        let mut found = Vec::new();
        for instance in self.shown(view).map(|(_, instance)| instance) {
            let to_screen = to_screen(&view.frame, instance);
            for kind in kinds {
                let near = instance.model.tree(*kind).near(&to_screen, rectangle);
                let Some(size) = near.first().map(|at| instance.model.ends(*kind, *at).len()) else { continue };
                let Corners { points, numbers } = instance.model.corners(*kind);
                // Most points belong to several things, but are looked at only once.
                let mut known: Vec<Option<Option<usize>>> = vec![None; points.len()];
                for at in near {
                    let start = ends.len();
                    ends.extend(numbers[at * size..(at + 1) * size].iter().map_while(|number| {
                        *known[*number as usize].get_or_insert_with(|| {
                            let place = to_screen * points[*number as usize].real();
                            rectangle.touches(Bounds { low: place, high: place }).then(|| {
                                places.push(place);
                                places.len() - 1
                            })
                        })
                    }));
                    if ends.len() - start == size && is_shown(&view.look, instance, *kind, at, &to_screen) {
                        found.push((instance, *kind, at, start..ends.len()));
                    } else {
                        ends.truncate(start);
                    }
                }
            }
        }
        let depths: Vec<f64> = places.iter().map(|place| place[2]).collect();
        let hidden = self.hides(view, places, covering);
        let seen = found.into_iter().filter(|(.., range)| ends[range.clone()].iter().all(|end| !hidden[*end]));
        let hit = |(instance, kind, at, range): (&Instance, HitKind, usize, Range<usize>)| {
            let point = instance.placement.to() * instance.model.ends(kind, at)[0].real();
            instance.hit(kind, at, point, depths[ends[range.start]], 0.0)
        };
        seen.map(hit).collect()
    }

    /// What of these kinds has an end or corner at a point of the part.
    pub fn at_point(&self, view: &View, point: Vector, kinds: &[HitKind]) -> Vec<Hit> {
        let depth = view.frame.project(point)[2];
        let around = Vector([SAME; 3]);
        let around = Bounds { low: point - around, high: point + around };
        let mut hits = Vec::new();
        for instance in self.shown(view).map(|(_, instance)| instance) {
            let placement: Placement = instance.placement.to();
            for kind in kinds {
                let is_there = |end: &Vector<f32>| (placement * end.real() - point).length() < SAME;
                let near = instance.model.tree(*kind).near(&placement, around).into_iter();
                let there = near.filter(|at| instance.model.ends(*kind, *at).iter().any(is_there));
                hits.extend(there.map(|at| instance.hit(*kind, at, point, depth, 0.0)));
            }
        }
        hits
    }

    /// Which of these places, given as [`Frame::project`] does, are hidden behind a surface.
    fn hides(&self, view: &View, mut places: Vec<Vector>, covering: Covering) -> Vec<bool> {
        if covering == Covering::Nothing || view.look.faces == FaceMode::Hidden {
            return vec![false; places.len()];
        }
        places.iter_mut().for_each(|place| place[2] -= COVER / view.frame.camera.scale);
        let mut hidden = vec![false; places.len()];
        let rays = self.cast(view, &places, covering, true);
        rays.iter().for_each(|ray| hidden[ray.number as usize] = ray.face.is_some());
        hidden
    }

    /// Finds a surface before each of many places of the picture: the nearest one, or any.
    fn cast(&self, view: &View, places: &[Vector], covering: Covering, is_any_enough: bool) -> Vec<Ray> {
        let Some(mut rays) = Rays::new(places) else { return Vec::new() };
        let extent = rays.extent();
        for (number, instance) in self.shown(view) {
            let to_screen = to_screen(&view.frame, instance);
            for at in instance.model.tree(HitKind::Face).near(&to_screen, extent) {
                let face = &instance.model.faces[at];
                let corners = face.corners.map(|corner| to_screen * corner.real());
                let mut counts = None;
                rays.each_near(&corners, |ray| {
                    let Some(depth) = depth_at(&corners, ray.x, ray.y).filter(|depth| *depth < ray.depth) else {
                        return;
                    };
                    if *counts.get_or_insert_with(|| {
                        (covering != Covering::Opaque || is_opaque(instance, face))
                            && is_seen(&view.look, instance, face, &corners)
                    }) {
                        ray.face = Some((number as u32, at as u32));
                        ray.depth = if is_any_enough { f64::NEG_INFINITY } else { depth };
                    }
                });
            }
        }
        rays.all()
    }

    /// The layers whose strokes have a size of their own, and don't only help.
    pub const SHAPES: [Layer; 2] = [Layer::Edge, Layer::Conditional];

    /// All corners of surfaces and ends of strokes in some layers, to find the size of what is seen. What only stands
    /// behind it doesn't count.
    pub fn points(&self, layers: &[Layer]) -> impl Iterator<Item = Vector<f64>> {
        let instances = self.instances.iter().filter(|instance| !matches!(instance.occasion, Occasion::Backdrop(_)));
        instances.flat_map(move |instance| {
            let faces = instance.model.faces.iter().flat_map(|face| face.corners);
            let strokes = layers.iter().flat_map(|layer| instance.model.layer(*layer));
            let ends = strokes.flat_map(|stroke| stroke.ends);
            faces.chain(ends).map(|point| (instance.placement * point).real())
        })
    }
}

impl Instance {
    fn hit(&self, kind: HitKind, at: usize, point: Vector, depth: f64, distance: f64) -> Hit {
        let own = self.model.tag(kind, at);
        let (tag, inside) = match self.tag {
            Some(tag) => (tag, Some(Tag(own.0 + self.first))),
            None => (own, None),
        };
        Hit { tag, inside, kind, at: point, depth, distance }
    }
}

/// From the coordinates of a model to where [`Frame::project`] puts them.
fn to_screen(frame: &Frame, instance: &Instance) -> Placement {
    let offset = frame.project(Vector::ZERO);
    let columns = Vector::AXES.map(|axis| frame.project(axis) - offset);
    Placement { matrix: mesh::Matrix::from_columns(columns), offset } * instance.placement.to()
}

/// Whether nothing can be seen through a surface.
fn is_opaque(instance: &Instance, face: &Face) -> bool {
    instance.colour(face.ink)[3] == u8::MAX
}

/// Whether the look shows this from here, if it is a conditional line.
fn is_shown(look: &Look, instance: &Instance, kind: HitKind, at: usize, to_screen: &Placement) -> bool {
    let HitKind::Stroke(layer) = kind else { return true };
    let stroke = &instance.model.layer(layer)[at];
    let style = look.style_of(layer);
    let (Some(StrokeRule::Controls), Some(controls)) = (style.map(|style| style.rule), stroke.controls) else {
        return true;
    };
    // The same as `is_shown` in strokes.wgsl.
    let [a, b] = stroke.ends.map(|end| *to_screen * end.real());
    let way = (b - a).length().max(f64::MIN_POSITIVE);
    let beside = controls.map(|control| (b - a).cross(*to_screen * control.real() - a)[2] / way);
    if beside.iter().any(|far| far.abs() >= 1e-3) {
        return beside[0] * beside[1] >= -1e-6;
    }
    let placed = |point: Vector<f32>| instance.placement.to() * point.real();
    let [start, end] = stroke.ends.map(placed);
    let [c, d] = controls.map(|control| (end - start).cross(placed(control) - start));
    c.dot(d) >= 0.0
}

/// Whether the look shows this surface from here at all.
fn is_seen(look: &Look, instance: &Instance, face: &Face, [a, b, c, d]: &[Vector<f64>; 4]) -> bool {
    let clipped = instance.clipped && face.side == Side::Known { clipped: true };
    // A transparent surface is seen from both sides.
    if look.faces != FaceMode::FrontOnly || !clipped || !is_opaque(instance, face) {
        return true;
    }
    // On the screen y points down, so corners that go counter-clockwise around the front have a negative area here.
    let area = (*c - *a).cross(*d - *b)[2] + (*b - *a).cross(*c - *a)[2];
    (area < 0.0) != instance.inverted
}

/// How far away a surface with corners on the screen is at a point, if it is there at all.
fn depth_at(corners: &[Vector<f64>; 4], x: f64, y: f64) -> Option<f64> {
    let [a, b, c, d] = corners;
    let one = |a: &Vector, b: &Vector, c: &Vector| {
        let cross = |p: &Vector, q: &Vector| (q[0] - p[0]) * (y - p[1]) - (q[1] - p[1]) * (x - p[0]);
        let (u, v, w) = (cross(b, c), cross(c, a), cross(a, b));
        let sum = u + v + w;
        let inside = (u >= 0.0 && v >= 0.0 && w >= 0.0) || (u <= 0.0 && v <= 0.0 && w <= 0.0);
        (inside && sum != 0.0).then(|| (u * a[2] + v * b[2] + w * c[2]) / sum)
    };
    one(a, b, c).or_else(|| one(a, c, d))
}

/// The nearest place on a line on the screen, as a part of its length, and the distance to it.
fn nearest_on_segment(a: Vector, b: Vector, x: f64, y: f64) -> (f64, f64) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let length = dx * dx + dy * dy;
    let part = if length > 0.0 { (((x - a[0]) * dx + (y - a[1]) * dy) / length).clamp(0.0, 1.0) } else { 0.0 };
    (part, (a[0] + dx * part - x).hypot(a[1] + dy * part - y))
}
