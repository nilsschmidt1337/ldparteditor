//! Points, matrices and the identity of vertices.

#![allow(clippy::unwrap_used, clippy::panic, reason = "a test may stop")]

use decimal::Decimal;
use mesh::crossing::line_on_triangle;
use mesh::{Matrix, Near, Placement, Vector, VertexKey};

fn point(x: &str, y: &str, z: &str) -> Vector<Decimal> {
    Vector([x, y, z].map(|text| text.parse().unwrap()))
}

#[test]
fn keys_round_like_the_original() {
    for line in include_str!("../../decimal/tests/numbers.tsv").lines().filter(|line| line.starts_with("key\t")) {
        let words: Vec<&str> = line.split('\t').collect();
        let expected = f32::from_bits(u32::from_str_radix(words[2], 16).unwrap());
        assert_eq!(
            VertexKey::new(point(words[1], "0", "0")),
            VertexKey::from_floats(Vector::new(expected / 1000.0, 0.0, 0.0)),
            "{line}"
        );
    }
}

#[test]
fn keys_join_close_points_only() {
    assert_eq!(VertexKey::new(point("1", "-0", "0")), VertexKey::new(point("1.000001", "0", "-.0000001")));
    assert_ne!(VertexKey::new(point("1", "0", "0")), VertexKey::new(point("1.0001", "0", "0")));
    assert!(VertexKey::new(point("-2", "5", "0")) < VertexKey::new(point("1", "0", "0")));
}

#[test]
fn placements_combine_and_invert() {
    let turn = Placement { matrix: Matrix::rotation(Vector::AXES[1], 90.0), offset: Vector::new(1.0, 2.0, 3.0) };
    let scale = Placement { matrix: Matrix::scale(Vector::new(2.0, 3.0, -4.0)), offset: Vector::ZERO };
    let start = Vector::new(5.0, -6.0, 7.0);
    let both = turn * scale;
    let near = |a: Vector, b: Vector| (a - b).length() < 1e-9;
    assert!(near(both * start, turn * (scale * start)));
    assert!(near(both.inverse().unwrap() * (both * start), start));
    assert!(near(turn.around(start) * start, start + turn.offset));
    assert!((both.matrix.determinant() + 24.0).abs() < 1e-9);
    assert!(Matrix::scale(Vector::new(1.0, 0.0, 1.0)).inverse().is_none());
}

#[test]
fn angles_are_in_degrees() {
    let [x, y, _] = Vector::<f64>::AXES;
    assert_eq!(x.angle(y), 90.0);
    assert_eq!(x.angle(-x), 180.0);
    assert_eq!(Vector::ZERO.angle(x), 0.0);
    assert_eq!(Vector::ZERO.angle(-x), 0.0);
}

#[test]
fn rays_meet_triangles() {
    let [x, y, z] = Vector::<f64>::AXES;
    let triangle = [Vector::ZERO, x, y];
    let from = |at: Vector| line_on_triangle(at, z, triangle);
    assert_eq!(from(Vector::new(0.25, 0.25, -3.0)), Some(3.0));
    assert_eq!(from(Vector::new(0.5, 0.5, -1.0)), Some(1.0), "its sides count");
    assert_eq!(from(Vector::new(0.6, 0.6, -1.0)), None, "beside it");
    assert_eq!(from(Vector::new(0.25, 0.25, 1.0)), Some(-1.0), "behind it");
    assert_eq!(line_on_triangle(-x, x, triangle), None, "along it");
}

#[test]
fn near_things_are_all_found() {
    let place = |at: usize| Vector::new((at * 7 % 31) as f64, (at * 5 % 17) as f64, (at * 3 % 11) as f64);
    let mut near = Near::default();
    near.extend((0..100).map(|at| ([place(at)], at)));
    (100..300).for_each(|at| near.extend([([place(at)], at)]));
    let to = Vector::new(12.0, 8.0, 5.0);
    let mut found = Vec::new();
    near.search(to, 6.0, |at| {
        found.push(*at);
        6.0
    });
    found.sort_unstable();
    assert_eq!(found, (0..300).filter(|at| (place(*at) - to).length() <= 6.0).collect::<Vec<_>>());
    let beside = near.beside(&[to, to + Vector::new(2.0, 0.0, 0.0)], 3.0);
    let is_beside = |at: &usize| {
        let [x, y, z] = (place(*at) - to).0;
        (-3.0..=5.0).contains(&x) && y.abs() <= 3.0 && z.abs() <= 3.0
    };
    assert_eq!(beside, (0..300).filter(is_beside).collect::<Vec<_>>(), "in their order");
    let far = |at: &usize| (place(*at) - to).length();
    let nearest = |reach: f64| near.nearest(to, reach, |at| (*at > 9).then(|| (far(at), *at)));
    assert_eq!(nearest(f64::INFINITY), (10..300).min_by(|a, b| far(a).total_cmp(&far(b))), "the first of the nearest");
    assert_eq!(nearest(0.0), None);
}

/// All links at once would need more than a gigabyte.
#[test]
fn many_things_that_are_all_linked_are_one_group() {
    let count = 12_000;
    let groups = mesh::groups(count, |_| 0..count);
    assert_eq!(groups, [(0..count).collect::<Vec<_>>()]);
}

/// Far away from its middle the change of a shape is too small to calculate with.
#[test]
fn a_shape_that_changes_far_outside_of_its_way_stays_finite() {
    let line = |from: [f64; 3], to: [f64; 3]| [Vector(from), Vector(to)];
    let paths = [[line([0.0; 3], [0.0, 0.0, 10.0])], [line([10.0, 0.0, 0.0], [10.0, 0.0, 10.0])]];
    let shape = [line([0.0; 3], [5.0, 5.0, 0.0])];
    let profile = mesh::Profile { segments: &shape, direction: line([0.0; 3], [10.0, 0.0, 0.0]) };
    let sweep = mesh::Sweep { curve: 100.0, centre: 10.0, ..mesh::Sweep::default() };
    assert_eq!(sweep.along([&paths[0], &paths[1]], [profile; 2]).map(|swept| swept.faces.len()), Some(1));
}
