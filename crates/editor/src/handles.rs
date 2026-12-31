use decimal::Decimal;
use mesh::{Placement, Vector};
use serde::{Deserialize, Serialize};
use tools::measure::exact;
use tools::{Axes, Motion, Snap, whole};
use viewport::Frame;

use crate::{Act, Editor, Role, Sketch, Viewing};

/// How things are moved by hand.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Handling {
    /// Whether the axes of the part count, and not those of the pivot.
    #[serde(skip)]
    pub is_global: bool,
    /// Whether shapes follow when a point they share is moved.
    pub takes_neighbours: bool,
    /// The axes that were chosen for the arrow keys. Without any, those of the handle that was touched last count.
    #[serde(skip)]
    pub axes: Axes,
    /// The handle that the pointer touched last, together with those before it if Control was held. It stays after the
    /// pointer left.
    #[serde(skip)]
    pub touched: Option<Handle>,
    /// How thick the handles are.
    pub look: HandleLook,
}

impl Handling {
    /// The axes on which the arrow keys work.
    pub fn working_axes(&self) -> Axes {
        if self.axes == Axes::NONE { self.touched.map_or(Axes::NONE, Handle::axes) } else { self.axes }
    }

    /// A pivot with the axes that count.
    pub fn pivot(&self, pivot: Placement<Decimal>) -> Placement<Decimal> {
        if self.is_global { Placement::at(pivot.offset) } else { pivot }
    }
}

/// How many times as thick as usual the parts of the handles are.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HandleLook {
    /// Lines.
    pub line: f64,
    /// The heads of arrows.
    pub head: f64,
    /// The boxes for scaling.
    pub box_size: f64,
    /// The dot in the middle.
    pub middle: f64,
    /// The outer ring.
    pub outer: f64,
    /// The rings around the axes.
    pub ring: f64,
    /// All of them, as large as the symbols of the page.
    pub all: f64,
}

impl HandleLook {
    /// The same with numbers that make sense. For what comes from outside.
    pub(crate) fn repaired(self) -> Self {
        let Self { line, head, box_size, middle, outer, ring, all } = self;
        let [line, head, box_size, middle, outer, ring, all] =
            [line, head, box_size, middle, outer, ring, all].map(|size| size.clamp(0.1, 10.0));
        Self { line, head, box_size, middle, outer, ring, all }
    }
}

impl Default for HandleLook {
    fn default() -> Self {
        Self { line: 1.0, head: 1.0, box_size: 1.0, middle: 1.0, outer: 1.0, ring: 1.0, all: 1.0 }
    }
}

impl Act {
    /// What one step forward or back along the axes does, as with the arrow keys. `toward` points to the viewer.
    /// Nothing if there is nothing to do without an axis or while selecting.
    pub fn step(self, axes: Axes, forward: bool, snap: &Snap, toward: Vector) -> Option<Motion> {
        let turn = if forward { snap.steps().turn } else { -snap.steps().turn };
        match self {
            _ if axes == Axes::NONE => None,
            Self::Select => None,
            Self::Move | Self::All => Some(Motion::Move(snap.along(axes, forward))),
            Self::Rotate if axes == Axes::ALL => Some(Motion::Roll(exact(toward.to()), turn)),
            Self::Rotate => Some(Motion::Turn(axes, turn)),
            Self::Scale => Some(Motion::Scale(axes, snap.factor(if forward { 1 } else { -1 }))),
        }
    }
}

/// Something that can be dragged.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Handle {
    /// Moves along one, two or three axes.
    Move(Axes),
    /// Turns around an axis, or with all of them around the direction to the viewer.
    Turn(Axes),
    /// Scales along one, two or three axes.
    Scale(Axes),
    /// Moves across the picture, straight or diagonally. It has no picture: it can be dragged anywhere.
    Pan,
}

impl Handle {
    /// The same together with one that was touched before, which keeps its axes. Rings don't work together.
    pub fn joined(self, before: Self) -> Self {
        match (self, before) {
            (Self::Move(axes), Self::Move(kept)) => Self::Move(axes.with(kept)),
            (Self::Scale(axes), Self::Scale(kept)) => Self::Scale(axes.with(kept)),
            _ => self,
        }
    }

    /// The same kind of movement on other axes. Around several axes at once means around the direction to the viewer.
    pub fn on(self, axes: Axes) -> Self {
        match self {
            Self::Turn(_) => Self::Turn(if axes.each().count() == 1 { axes } else { Axes::ALL }),
            Self::Scale(_) => Self::Scale(axes),
            Self::Move(_) | Self::Pan => Self::Move(axes),
        }
    }

    /// Whether it does all that another one does.
    fn covers(self, other: Self) -> bool {
        self == other || self == other.joined(self)
    }

    /// The axes it works on.
    pub fn axes(self) -> Axes {
        match self {
            Self::Move(axes) | Self::Scale(axes) | Self::Turn(axes) => axes,
            Self::Pan => Axes::NONE,
        }
    }
}

/// How long an arrow is in a large view and in a small one, in pixels.
const ARROW: [f64; 2] = [68.0, 48.0];
/// Views with less than this in one direction are small.
const SMALL: f64 = 480.0;
/// The other sizes, as parts of the length of an arrow.
const RING: f64 = 0.8;
const OUTER_RING: f64 = 0.96;
const INNER_SCALE: f64 = 0.43;
const SQUARE: [f64; 2] = [0.25, 0.46];
/// Shorter arrows than this part of their length point at the viewer: they are not drawn, and dragging along them
/// can't follow the pointer.
const SHORTEST: f64 = 0.18;
/// How long arrows are at least while they are drawn.
const DRAWN: f64 = 0.6;
/// How near the pointer has to be, in pixels.
const REACH: f64 = 14.0;
/// Corners of a ring.
const CORNERS: usize = 48;

/// The handles in a view: how they look, which one is where, and what dragging them does. Everything only depends on
/// what is given here, so a drag can keep the handles of its start.
#[derive(Clone, Debug)]
pub struct Handles {
    pivot: Placement<Decimal>,
    /// The directions of the axes.
    axes: [Vector; 3],
    /// The middle, in pixels.
    middle: [f64; 2],
    /// The length of an arrow, in pixels.
    arrow: f64,
    act: Act,
    frame: Frame,
    look: HandleLook,
}

impl Viewing {
    /// The handles in a view, if it shows them: where there is something to move, or where they were put.
    pub fn handles(&self, editor: &Editor, eye: usize, frame: Frame) -> Option<Handles> {
        let part = editor.part().filter(|part| self.eyes[eye].part == Some(part.id()))?;
        let has_any = !part.selection().is_empty() || part.pivot.is_some();
        let shows = self.act != Act::Select && self.adding.is_none() && part.trial().is_none() && has_any;
        shows.then(|| Handles::new(editor.pivot(), self.act, frame, &self.handling))
    }
}

impl Handles {
    /// The handles for `act` on a pivot, as seen in a view.
    pub fn new(pivot: Placement<Decimal>, act: Act, frame: Frame, handling: &Handling) -> Self {
        let pivot = handling.pivot(pivot);
        let is_small = frame.area.width.min(frame.area.height) < SMALL;
        Self {
            pivot,
            axes: pivot.matrix.columns().map(|axis| axis.real().unit().unwrap_or_default()),
            middle: frame.place(pivot.offset.real()),
            arrow: ARROW[usize::from(is_small)],
            act,
            frame,
            look: handling.look,
        }
    }

    /// Where the handles are and which way they point, with the axes that count.
    pub const fn pivot(&self) -> &Placement<Decimal> {
        &self.pivot
    }

    /// A direction of the part on the screen, for something as long as one unit that fills a pixel.
    fn shown(&self, direction: Vector) -> Vector {
        let [right, up, _] = (self.frame.camera.orientation * direction).0;
        Vector::flat([right, -up])
    }

    /// The place on the screen this many pixels away from the middle.
    fn place(&self, direction: Vector) -> [f64; 2] {
        let [x, y, _] = self.shown(direction).0;
        [self.middle[0] + x, self.middle[1] + y]
    }

    /// Where the head of an arrow is, unless it points at the viewer. `part` is its length compared to a whole one.
    fn head(&self, axis: usize, part: f64) -> Option<[f64; 2]> {
        let length = self.shown(self.axes[axis]).length();
        (length >= SHORTEST).then(|| self.place(self.axes[axis] * (self.arrow * part / length.max(DRAWN))))
    }

    /// Corners of the small square for the two axes beside this one, unless it is seen from its edge.
    fn square(&self, axis: usize) -> Option<Vec<[f64; 2]>> {
        let [u, v] = [1, 2].map(|step| self.axes[(axis + step) % 3]);
        let is_flat = u.cross(v).dot(self.frame.away()).abs() < SHORTEST;
        let [near, far] = SQUARE.map(|part| part * self.arrow);
        let corners = [[near, near], [far, near], [far, far], [near, far]];
        (!is_flat).then(|| corners.map(|[a, b]| self.place(u * a + v * b)).to_vec())
    }

    /// Corners of a ring around a direction.
    fn ring(&self, around: Vector, part: f64) -> Vec<[f64; 2]> {
        let least = (0..3).min_by(|a, b| around[*a].abs().total_cmp(&around[*b].abs())).unwrap_or(0);
        let across = around.cross(Vector::AXES[least]).unit().unwrap_or_default();
        let radius = self.arrow * part;
        let corner = |at: usize| {
            let (sin, cos) = (std::f64::consts::TAU * at as f64 / CORNERS as f64).sin_cos();
            self.place((across * cos + around.cross(across) * sin) * radius)
        };
        (0..=CORNERS).map(corner).collect()
    }

    /// All handles that can be seen, those that win where several are at the same place first, and what is touched to
    /// hold them.
    fn all(&self) -> Vec<(Handle, Vec<[f64; 2]>)> {
        let does = |act| self.act == act || self.act == Act::All;
        let (moves, turns, scales) = (does(Act::Move), does(Act::Rotate), does(Act::Scale));
        let mut all = Vec::new();
        if moves != scales {
            let handle = if moves { Handle::Move } else { Handle::Scale };
            all.extend((0..3).filter_map(|axis| Some((handle(Axes::without(axis)), self.square(axis)?))));
        }
        for axis in 0..3 {
            let line = |part| Some(vec![self.middle, self.head(axis, part)?]);
            if scales && moves {
                // Only the box, as its line is the one of the arrow.
                all.extend(self.head(axis, INNER_SCALE).map(|at| (Handle::Scale(Axes::only(axis)), vec![at])));
            } else if scales {
                all.extend(line(1.0).map(|line| (Handle::Scale(Axes::only(axis)), line)));
            }
            if moves {
                all.extend(line(1.0).map(|line| (Handle::Move(Axes::only(axis)), line)));
            }
        }
        if turns {
            all.extend((0..3).map(|axis| (Handle::Turn(Axes::only(axis)), self.ring(self.axes[axis], RING))));
            all.push((Handle::Turn(Axes::ALL), self.ring(self.frame.away(), OUTER_RING)));
        }
        all
    }

    /// The handle at a place of the view.
    pub fn at(&self, x: f64, y: f64) -> Option<Handle> {
        let far = |(handle, points): &(Handle, Vec<[f64; 2]>)| {
            let is_square = matches!(handle, Handle::Move(axes) | Handle::Scale(axes) if axes.each().count() == 2);
            if is_square && contains(points, [x, y]) { 0.0 } else { distance(points, [x, y]) }
        };
        let all = self.all();
        // The first one wins if several are equally near.
        let nearest = all.iter().map(|one| (one.0, far(one))).min_by(|a, b| a.1.total_cmp(&b.1));
        nearest.filter(|(_, far)| *far < REACH).map(|(handle, _)| handle)
    }

    /// Whether the arrow keys do what a handle does, if some axes are chosen for them.
    fn has_keys(&self, handle: Handle, keys: Axes) -> bool {
        match handle {
            Handle::Pan => false,
            // With all handles they only move.
            Handle::Turn(_) | Handle::Scale(_) if self.act == Act::All => false,
            Handle::Turn(_) if keys == Axes::ALL => handle.axes() == keys,
            _ => keys.with(handle.axes()) == keys,
        }
    }

    /// How the handles look while one is [`touched`](Handling::touched) or held, and with the axes that were chosen for
    /// the arrow keys.
    pub fn sketches(&self, touched: Option<Handle>, keys: Axes) -> Vec<Sketch> {
        const WIDTH: f64 = 2.5;
        const HELD_WIDTH: f64 = 4.0;
        const HEAD: f64 = 10.0;
        const BOX: f64 = 9.0;
        const MIDDLE: f64 = 4.0;
        const OUTLINE: f64 = 1.5;
        let look = self.look;
        let thick = |width: f64, factor: f64| width * factor * look.all;
        let mut sketches = Vec::new();
        // Squares are below the arrows, and what wins under the pointer is on top.
        for (handle, points) in self.all().into_iter().rev() {
            let is_touched = touched.is_some_and(|touched| touched.covers(handle));
            let (role, is_held) = match handle {
                _ if self.has_keys(handle, keys) => (Role::Grip, true),
                _ if is_touched => (if keys == Axes::NONE { Role::Grip } else { Role::Quiet }, true),
                Handle::Turn(Axes::ALL) | Handle::Pan => (Role::Quiet, false),
                _ => (Role::Handle(self.colour(handle)), false),
            };
            let line =
                |points, factor| Sketch::line(points, thick(if is_held { HELD_WIDTH } else { WIDTH }, factor), role);
            match (handle, &points[..]) {
                (Handle::Turn(Axes::ALL) | Handle::Pan, _) => sketches.push(line(points, look.outer)),
                (Handle::Turn(_), _) => sketches.push(line(points, look.ring)),
                (Handle::Move(_) | Handle::Scale(_), [_, _, _, ..]) => sketches.push(Sketch::area(points, role)),
                (Handle::Move(axes) | Handle::Scale(axes), [.., head]) => {
                    let head = *head;
                    if points.len() > 1 {
                        sketches.push(line(points, look.line));
                    }
                    let end = if matches!(handle, Handle::Move(_)) {
                        Sketch::dot(head, thick(HEAD, look.head), role)
                    } else {
                        let half = thick(BOX, look.box_size);
                        let corners = [[-half, -half], [half, -half], [half, half], [-half, half]];
                        Sketch::area(corners.map(|[x, y]| [head[0] + x, head[1] + y]), role)
                    };
                    let words: String = axes.each().map(|axis| ["X", "Y", "Z"][axis]).collect();
                    sketches.extend([end, Sketch::words(head, words, Role::OnColour)]);
                }
                _ => {}
            }
        }
        if self.act != Act::Select {
            let radius = thick(MIDDLE, look.middle);
            let outline = Sketch::dot(self.middle, radius + OUTLINE, Role::Ink);
            sketches.extend([outline, Sketch::dot(self.middle, radius, Role::OnColour)]);
        }
        sketches
    }

    /// The axis whose colour a handle has: its own, or for two axes the one at right angles to both.
    fn colour(&self, handle: Handle) -> usize {
        let axes = handle.axes();
        let is_square = axes.each().count() == 2;
        (0..3).find(|axis| axes.0[*axis] != is_square).unwrap_or(0)
    }

    /// What dragging a handle from one place of the view to another does, in whole steps. It counts the whole way, so
    /// it makes no difference how often this is asked on the way.
    pub fn motion(&self, handle: Handle, from: [f64; 2], to: [f64; 2], snap: &Snap) -> Motion {
        match handle {
            Handle::Move(axes) => {
                let ways = self.ways(axes, from, to);
                let shifts = snap.shifts();
                Motion::Move(Vector([0, 1, 2].map(|axis| whole(ways[axis], shifts[axis]))))
            }
            Handle::Pan => {
                let [right, up, _] = self.frame.camera.orientation.0;
                let scale = self.frame.camera.scale;
                let [x, y, _] = way(from, to).0;
                let way = [x / scale, -y / scale];
                // Nearly diagonal ways count in both directions, all others only in the larger one.
                const DIAGONAL: f64 = 0.2;
                let difference = way[0].abs() - way[1].abs();
                let is_diagonal = difference.abs() < DIAGONAL * way[0].hypot(way[1]);
                // Along the axis that a direction is nearest to.
                let step = |along: Vector| {
                    let axis = (0..3).max_by(|a, b| along[*a].abs().total_cmp(&along[*b].abs()));
                    snap.shifts()[axis.unwrap_or(0)]
                };
                let across = if is_diagonal || difference > 0.0 { whole(way[0], step(right)) } else { Decimal::ZERO };
                let along = if is_diagonal || difference < 0.0 { whole(way[1], step(up)) } else { Decimal::ZERO };
                Motion::Pan(exact(right.to()) * across + exact(up.to()) * along)
            }
            Handle::Turn(axes) => {
                let step = snap.steps().turn;
                // To the nearest step, as nobody could reach the half turn otherwise.
                let turn =
                    |around| Decimal::new((self.degrees(around, from, to) / step.to_f64()).round() as i128, 0) * step;
                match axes.each().next().filter(|_| axes != Axes::ALL) {
                    Some(axis) => Motion::Turn(axes, turn(self.axes[axis])),
                    None => Motion::Roll(exact((-self.frame.away()).to()), turn(-self.frame.away())),
                }
            }
            Handle::Scale(axes) => {
                let grown = if axes == Axes::ALL {
                    way(self.middle, to).length() - way(self.middle, from).length()
                } else {
                    let ways = self.ways(axes, from, to);
                    ways.0.iter().sum::<f64>() / axes.each().count().max(1) as f64 * self.frame.camera.scale
                };
                Motion::Scale(axes, snap.factor(snap.steps_to(1.0 + grown / self.arrow)))
            }
        }
    }

    /// How far the pointer moved along some axes, in units. What it moved beside them doesn't count.
    fn ways(&self, axes: Axes, from: [f64; 2], to: [f64; 2]) -> Vector {
        let scale = self.frame.camera.scale;
        let way = way(from, to).map(|pixels| pixels / scale);
        let shown: Vec<_> = axes.each().map(|axis| self.shown(self.axes[axis])).collect();
        // The shortest combination of the axes that looks like the way: its parts are found along the two directions
        // in which the axes reach farthest and least far on the screen.
        let sum = |term: &dyn Fn(&Vector) -> f64| shown.iter().map(term).sum::<f64>();
        let (xx, xy, yy) = (sum(&|way| way[0] * way[0]), sum(&|way| way[0] * way[1]), sum(&|way| way[1] * way[1]));
        let angle = 0.5 * (2.0 * xy).atan2(xx - yy);
        let mut result = Vector::ZERO;
        let mut follows = false;
        for direction in [[angle.cos(), angle.sin()], [-angle.sin(), angle.cos()]].map(Vector::flat) {
            let reach = sum(&|axis| axis.dot(direction).powi(2));
            if reach > SHORTEST * SHORTEST {
                follows = true;
                for (axis, shown) in axes.each().zip(&shown) {
                    result[axis] += shown.dot(direction) * way.dot(direction) / reach;
                }
            }
        }
        if !follows {
            // An axis that points at the viewer: up is away.
            for axis in axes.each() {
                let away = self.axes[axis].dot(self.frame.away());
                result[axis] = -way[1] * away.signum();
            }
        }
        result
    }

    /// How far the pointer turned around a direction through the middle, in degrees.
    fn degrees(&self, around: Vector, from: [f64; 2], to: [f64; 2]) -> f64 {
        let [right, up, away] = self.frame.camera.orientation.0;
        let facing = around.dot(away);
        if facing.abs() < SHORTEST {
            // The ring is seen from its edge, so its front follows the pointer.
            let front = self.shown(around.cross(-away));
            let radius = self.arrow * RING;
            return (way(from, to).dot(front) / radius).to_degrees();
        }
        let arm = |at| {
            let [x, y, _] = way(self.middle, at).0;
            let flat = right * x - up * y;
            flat - away * (flat.dot(around) / facing)
        };
        let (from, to) = (arm(from), arm(to));
        around.dot(from.cross(to)).atan2(from.dot(to)).to_degrees()
    }
}

fn way(from: [f64; 2], to: [f64; 2]) -> Vector {
    Vector::flat(to) - Vector::flat(from)
}

/// How far a place is from a line through some points.
fn distance(points: &[[f64; 2]], to: [f64; 2]) -> f64 {
    let to = Vector::flat(to);
    let from = |a, b| (mesh::nearest_on_segment(to, [a, b].map(Vector::flat)) - to).length();
    match points {
        [only] => from(*only, *only),
        _ => points.windows(2).map(|pair| from(pair[0], pair[1])).fold(f64::INFINITY, f64::min),
    }
}

/// Whether a place is inside of a surface without dents.
fn contains(corners: &[[f64; 2]], [x, y]: [f64; 2]) -> bool {
    let sides = corners.iter().zip(corners.iter().cycle().skip(1));
    let mut signs = sides.map(|(a, b)| (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0]) > 0.0);
    let first = signs.next();
    signs.all(|sign| Some(sign) == first)
}
