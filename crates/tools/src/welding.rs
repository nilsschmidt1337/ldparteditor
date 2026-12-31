use std::collections::HashMap;

use ldraw::{Placed, Point};
use mesh::{Cells, VertexKey};

/// Gives numbers to the points of shapes, so that points close to each other have the same number.
pub struct Welding {
    numbers: HashMap<VertexKey, usize>,
    /// The point that stands for each number.
    points: Vec<Point>,
}

impl Welding {
    /// Joins points less than `distance` apart. The first one, by x, y and z, stands for all of them.
    pub fn new<'a>(shapes: impl IntoIterator<Item = &'a Placed>, distance: f64) -> Self {
        let corners = shapes.into_iter().flat_map(|placed| placed.shape.points());
        let mut all: Vec<(VertexKey, Point)> = corners.map(|point| (VertexKey::new(*point), *point)).collect();
        all.sort_by_key(|(key, _)| *key);
        all.dedup_by_key(|(key, _)| *key);

        let mut cells = Cells::new(distance);
        let mut result = Self { numbers: HashMap::with_capacity(all.len()), points: Vec::new() };
        for (key, point) in all {
            let is_close = |number: &usize| {
                let way = result.points[*number].real() - point.real();
                way.dot(way) < distance * distance
            };
            let number = cells.near(point.real()).filter(is_close).min().unwrap_or_else(|| {
                cells.add(point.real(), result.points.len());
                result.points.push(point);
                result.points.len() - 1
            });
            result.numbers.insert(key, number);
        }
        result
    }

    /// The numbers of the corners of a shape, in its order.
    pub fn corners(&self, placed: &Placed) -> Vec<usize> {
        placed.shape.points().iter().map(|point| self.numbers[&VertexKey::new(*point)]).collect()
    }

    /// How many numbers there are.
    pub fn len(&self) -> usize {
        self.points.len()
    }

    /// The point that stands for a number.
    pub fn point(&self, number: usize) -> Point {
        self.points[number]
    }
}
