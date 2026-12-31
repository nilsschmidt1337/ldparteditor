use std::collections::{BTreeMap, BTreeSet};

use decimal::Decimal;
use ldraw::{Colour, Placed, Point, STRAIGHT, Shape, ShapeKind};
use mesh::VertexKey;

use crate::Scope;
use crate::settings::{Kind, Unit, choice, settings};
use crate::sound::{PLACES, sound};
use crate::tool::{Input, Operation, Output, Refusal};
use crate::transform::Axis;

/// A wall bent by more than this, in degrees, is divided into two triangles.
const BENT: f64 = 0.5;

choice! {
    /// Where the far edge of a wall is.
    pub enum Toward {
        Along = "along", "By a distance";
        Mirrored = "mirrored", "Mirrored at a plane";
        Plane = "plane", "Up to a plane";
        Outward = "outward", "Away from the axis";
    }
}

settings! {
    /// Draws walls out of the selected lines.
    pub struct Extrude {
        toward: Toward = Toward::Along, "Extrude", Toward::KIND, "";
        axis: Axis = Axis::Y, "Axis", Axis::KIND, "";
        distance: Decimal = Decimal::ZERO, "Distance or position",
            Kind::Number { least: Decimal::new(-1_000_000, 0), most: Decimal::new(1_000_000, 0), unit: Unit::Length },
            "How far the walls go, or where the plane is on the axis.";
        round: Decimal = Decimal::new(30, 0), "Round up to",
            Kind::Number { least: Decimal::ZERO, most: Decimal::new(180, 0), unit: Unit::Angle },
            "Walls that meet at a smaller angle get a conditional line in between, others an edge.";
    }
}

/// A point without traces of calculation. Its digits stay as they are otherwise, or walls would not meet their lines.
fn rounded(point: Point) -> Point {
    point.map(|value| value.round_places(PLACES))
}

/// A point of a line and the place where the wall there ends.
#[derive(Clone, Copy)]
struct Rib {
    near: Point,
    far: Point,
}

impl Rib {
    fn way(self) -> Point {
        self.far - self.near
    }

    /// Where a wall whose ends go in opposite directions has no height. Left whole, it would lie on itself.
    fn crossing(self, next: Self) -> Option<Self> {
        let [one, other] = [self.way(), next.way()];
        let part = one.length().checked_div(one.length() + other.length());
        let part = part.filter(|_| one.angle(other) > *STRAIGHT.end())?;
        let point = self.near.toward(next.near, part);
        Some(Self { near: point, far: point })
    }
}

/// Two walls that follow each other through a place without height end at opposite sides of it, so one of them has to be
/// turned over for a common front.
fn turned_over(ribs: &[Rib]) -> Vec<bool> {
    let (mut is_turned, mut last) = (false, None::<Point>);
    ribs.windows(2)
        .map(|ends| {
            if let Some(way) = ends.iter().map(|rib| rib.way()).find(|way| *way != Point::ZERO) {
                let is_through = ends[0].way() == Point::ZERO;
                is_turned ^= is_through && last.is_some_and(|last| last.dot(way).is_negative());
                last = Some(way);
            }
            is_turned
        })
        .collect()
}

/// Lines that follow each other: at least two points. A closed one ends where it begins.
type Chain = Vec<Point>;

/// Joins lines to chains. Where one or more than two lines meet, chains end.
fn chains(lines: &[[Point; 2]]) -> Vec<Chain> {
    let mut at: BTreeMap<VertexKey, Vec<usize>> = BTreeMap::new();
    for (number, line) in lines.iter().enumerate() {
        line.iter().for_each(|point| at.entry(VertexKey::new(*point)).or_default().push(number));
    }
    let mut used = BTreeSet::new();
    let mut chains = Vec::new();
    for (number, [start, end]) in lines.iter().enumerate() {
        if !used.insert(number) {
            continue;
        }
        let mut chain = vec![*start, *end];
        // On from the end, then back from the start, so that a chain has the direction of its first line.
        for _ in 0..2 {
            while let Some([a, b]) = chain.last().map(|end| &at[&VertexKey::new(*end)][..])
                && let Some(next) = [a, b].into_iter().find(|next| !used.contains(*next))
            {
                used.insert(*next);
                let [a, b] = lines[*next];
                let is_forward = chain.last().is_some_and(|end| VertexKey::new(*end) == VertexKey::new(a));
                chain.push(if is_forward { b } else { a });
            }
            chain.reverse();
        }
        chains.push(chain);
    }
    chains
}

impl Extrude {
    /// Where the far edge of a wall is, for a point of the near one.
    fn far(&self, point: Point) -> Point {
        let axis = self.axis as usize;
        let mut far = point;
        match self.toward {
            Toward::Along => far[axis] = point[axis] + self.distance,
            Toward::Mirrored => far[axis] = self.distance * Decimal::TWO - point[axis],
            Toward::Plane => far[axis] = self.distance,
            Toward::Outward => {
                let mut away = point;
                away[axis] = Decimal::ZERO;
                if let Some(direction) = away.unit() {
                    far = point + direction * self.distance;
                }
            }
        }
        far
    }

    /// An edge or a conditional line between two walls that end at `before` and `after`.
    fn seam(&self, ends: [Point; 2], [before, after]: [Point; 2]) -> Shape {
        let [near, far] = ends;
        let normals = [(far - near).cross(after - near), (before - near).cross(far - near)];
        // A wall without area is no neighbour.
        let is_wall = normals.iter().all(|normal| normal.dot(*normal) > Decimal::new(1, 12));
        if is_wall && normals[0].angle(normals[1]) < self.round.to_f64() {
            Shape::conditional(Colour::EDGE, ends, [after, before])
        } else {
            Shape::line(Colour::EDGE, ends)
        }
    }

    fn wall(&self, [Rib { near: a, far: d }, Rib { near: b, far: c }]: [Rib; 2]) -> Vec<Shape> {
        let bend = (b - a).cross(c - a).angle((c - a).cross(d - a));
        match [(a, d), (b, c)].map(|(near, far)| VertexKey::new(near) == VertexKey::new(far)) {
            [true, true] => Vec::new(),
            [false, false] if bend > BENT => vec![
                Shape::triangle(Colour::MAIN, [a, b, c]),
                Shape::triangle(Colour::MAIN, [a, c, d]),
                self.seam([a, c], [d, b]),
            ],
            // Two corners at the same place leave a triangle.
            _ => vec![Shape::quad(Colour::MAIN, [a, b, c, d])],
        }
    }

    /// The walls of a chain, with the edges and conditional lines between them and at its ends.
    fn walls(&self, chain: &Chain) -> Vec<Shape> {
        let mut ribs: Vec<Rib> = Vec::new();
        for rib in chain.iter().map(|near| Rib { near: *near, far: self.far(*near) }) {
            ribs.extend(ribs.last().and_then(|last| last.crossing(rib)));
            ribs.push(rib);
        }
        let walls = ribs.array_windows().zip(turned_over(&ribs)).flat_map(|(ends, is_turned)| {
            let shapes = self.wall(*ends).into_iter();
            shapes.map(move |shape| if is_turned && shape.kind().is_face() { shape.flipped() } else { shape })
        });
        let mut shapes: Vec<Shape> = walls.collect();
        let seam = |[before, here, after]: [Rib; 3]| self.seam([here.near, here.far], [before.near, after.near]);
        shapes.extend(ribs.array_windows().copied().map(seam));
        if let [first, second, .., before, last] = ribs[..]
            && VertexKey::new(first.near) == VertexKey::new(last.near)
        {
            shapes.push(seam([before, first, second]));
        } else if let [first, .., last] = ribs[..] {
            shapes.extend([first, last].map(|end| Shape::line(Colour::EDGE, [end.near, end.far])));
        }
        shapes
    }
}

impl Operation for Extrude {
    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let shapes = input.flattened().shapes;
        let is_line =
            |placed: &&Placed| placed.shape.kind() == ShapeKind::Line && input.is_in(Scope::Selection, placed);
        // What is there twice, such as a line that two files share or the edge where chains meet, is made once.
        let mut known = BTreeSet::new();
        let mut is_new = |points: &[Point]| {
            let mut keys: Vec<_> = points.iter().copied().map(VertexKey::new).collect();
            keys.sort_unstable();
            known.insert(keys)
        };
        let lines = shapes.iter().filter(is_line).map(|placed| placed.shape.points());
        let lines: Vec<[Point; 2]> = lines.filter(|ends| is_new(ends)).map(|ends| [ends[0], ends[1]]).collect();
        Refusal::unless_selected(!lines.is_empty(), "lines")?;
        let made = chains(&lines).iter().flat_map(|chain| self.walls(chain)).collect::<Vec<_>>();
        let sound = made.into_iter().filter_map(|shape| sound(shape.map(rounded)));
        let shapes: Vec<Shape> = sound.filter(|shape| is_new(shape.points())).collect();
        let faces = shapes.iter().filter(|shape| shape.kind().is_face()).count();
        let output = Output::adding(input.place, &shapes).count(faces, "surface", "surfaces");
        Ok(output.count(shapes.len() - faces, "edge", "edges"))
    }
}
