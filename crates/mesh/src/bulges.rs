use std::collections::{BTreeMap, BTreeSet, HashMap};

use decimal::Decimal;

use crate::{Vector, VertexKey};

/// A surface between three or four corners.
#[derive(Clone, Copy, Debug)]
pub struct Facet<'a> {
    /// Its corners in their order.
    pub corners: &'a [Vector<Decimal>],
    /// Whether they go clockwise around the front.
    pub is_clockwise: bool,
}

/// How much the surface bulges at the corners of each facet, in their order: 0 if all neighbours of a corner lie
/// behind it, a quarter where it is flat, 1 if they lie before it. It is 0 where surfaces don't close around a point.
/// A triangle has its last corner twice.
pub fn bulges(facets: &[Facet<'_>]) -> Vec<[f32; 4]> {
    let mut around: BTreeMap<VertexKey, (Vector<Decimal>, Vec<&Facet<'_>>)> = BTreeMap::new();
    for facet in facets {
        for corner in facet.corners {
            around.entry(VertexKey::new(*corner)).or_insert((*corner, Vec::new())).1.push(facet);
        }
    }
    let values = around.iter().map(|(key, (point, facets))| (*key, bulge(*key, *point, facets)));
    let values: HashMap<_, _> = values.collect();
    let at = |corner: Option<&Vector<Decimal>>| corner.map_or(0.0, |corner| values[&VertexKey::new(*corner)]);
    let of = |Facet { corners, .. }: &Facet<'_>| [0, 1, 2, 3].map(|place| at(corners.get(place).or(corners.last())));
    facets.iter().map(of).collect()
}

/// The same for one point, from the facets that meet there.
fn bulge(key: VertexKey, point: Vector<Decimal>, facets: &[&Facet<'_>]) -> f32 {
    let (mut once, mut twice, mut normal) = (BTreeSet::new(), BTreeMap::new(), Vector::ZERO);
    for facet in facets {
        for corner in facet.corners {
            let key = VertexKey::new(*corner);
            if !once.insert(key) {
                twice.insert(key, *corner);
            }
        }
        normal = normal + facet.front();
    }
    twice.remove(&key);
    if twice.len() != facets.len() {
        return 0.0;
    }
    let normal = normal.unit().unwrap_or(Vector::AXES[2]);
    let rises = twice.values().filter_map(|other| Some((*other - point).real().unit()?.dot(normal)));
    ((rises.sum::<f64>() / twice.len() as f64 + 1.0) / 2.0).powi(2) as f32
}

impl Facet<'_> {
    /// The direction to the front, with length 1.
    fn front(&self) -> Vector {
        let [a, b, c] = [0, 1, 2].map(|at| self.corners[at].real());
        let normal = (b - a).cross(c - a).unit().unwrap_or_default();
        if self.is_clockwise { -normal } else { normal }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// proves: RND-010
    #[test]
    fn corners_are_told_by_how_far_their_neighbours_lie_behind_them() {
        // `VM25Smooth.calculateConvexity` of the original: ((mean of the rises + 1) / 2)², seen along the normal.
        let around = |height: i32| {
            let foot = [[1, 0], [0, 1], [-1, 0], [0, -1]].map(|[x, y]| Vector([x, y, height].map(Decimal::from)));
            let sides = [0, 1, 2, 3].map(|at| [Vector::ZERO, foot[at], foot[(at + 1) % 4]]);
            bulges(&sides.each_ref().map(|corners| Facet { corners, is_clockwise: false }))
        };
        let rise = std::f32::consts::FRAC_1_SQRT_2;
        for (height, expected) in [(0, 0.25), (1, ((rise + 1.0) / 2.0).powi(2)), (-1, ((1.0 - rise) / 2.0).powi(2))] {
            for corners in around(height) {
                assert!((corners[0] - expected).abs() < 1e-6, "{corners:?} instead of {expected}");
                assert_eq!(corners[1..], [0.0; 3], "the border is open");
            }
        }
    }
}
