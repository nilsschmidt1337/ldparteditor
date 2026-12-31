//! Calculating with solid bodies and leading shapes along paths.
#![allow(clippy::unwrap_used, reason = "a test may stop")]

use std::collections::HashMap;

use mesh::{Matrix, Operation, Placement, Profile, Reduction, Solid, Sweep, Triangle, Vector};

const TOLERANCE: f64 = 1e-3;
const REDUCTION: Reduction = Reduction { join: 0.1, gap: 0.1, straightness: 0.9999 };

fn volume(triangles: impl IntoIterator<Item = (Triangle, char)>) -> f64 {
    triangles.into_iter().map(|([a, b, c], _)| a.dot(b.cross(c)) / 6.0).sum()
}

/// How many sides of triangles have no other triangle that goes along them the other way.
fn open_sides(triangles: &[(Triangle, char)]) -> usize {
    let mut sides: HashMap<[[u64; 3]; 2], i32> = HashMap::new();
    let key = |point: Vector| point.0.map(|value| (value + 0.0).to_bits());
    for (corners, _) in triangles {
        for at in 0..3 {
            let [a, b] = [corners[at], corners[(at + 1) % 3]].map(key);
            let (side, step) = if a < b { ([a, b], 1) } else { ([b, a], -1) };
            *sides.entry(side).or_default() += step;
        }
    }
    sides.values().filter(|count| **count != 0).count()
}

fn cube(middle: [f64; 3], reach: f64, mark: char) -> Solid<char> {
    Solid::cuboid(Vector([reach; 3]), mark).placed(&Placement::at(Vector(middle))).unwrap()
}

fn reduced(solid: &Solid<char>) -> Vec<(Triangle, char)> {
    REDUCTION.triangles(solid)
}

/// proves: GEB-087
///
/// The cases in which the original's result isn't what is in one of the bodies or in both.
#[test]
fn joined_bodies_have_neither_holes_nor_inner_walls() {
    let large = cube([0.0; 3], 1000.0, 'a');
    for (other, size, triangles) in [
        (cube([0.0; 3], 1000.0, 'b'), 8.0, 12),
        (cube([2000.0, 0.0, 0.0], 1000.0, 'b'), 16.0, 20),
        (cube([500.0, 0.0, 500.0], 1000.0, 'b'), 11.5, 32),
        (cube([0.0; 3], 500.0, 'b'), 8.0, 12),
        (cube([0.0; 3], 1500.0, 'b'), 27.0, 12),
        // They only share an edge.
        (cube([2000.0, 2000.0, 0.0], 1000.0, 'b'), 16.0, 24),
    ] {
        let joined = reduced(&large.combined(Operation::Union, &other, TOLERANCE).unwrap());
        assert!((volume(joined.clone()) - size * 1e9).abs() < 1.0);
        assert_eq!((joined.len(), open_sides(&joined)), (triangles, 0));
    }
}

/// Pairs of bodies in all kinds of positions, always the same ones.
fn pairs() -> impl Iterator<Item = [Solid<char>; 2]> {
    let mut state = 7_u64;
    let mut number = move |least: f64, most: f64| {
        state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        least + (most - least) * (state >> 40) as f64 / (1_u64 << 24) as f64
    };
    (0..60).map(move |at| {
        ['a', 'b'].map(|mark| {
            let form = match (at + usize::from(mark == 'b') * at / 5) % 5 {
                0 => Solid::cuboid(Vector([1.0; 3]), mark),
                1 => Solid::ball(12, mark),
                2 => Solid::ringed_ball(9, mark),
                3 => Solid::turned(11, Vector::AXES[2], &[[1.0, 0.0], [1.0, 1.0]], mark),
                _ => Solid::turned(7, Vector::AXES[2], &[[0.0, 0.0], [1.0, 1.0]], mark),
            };
            let around = Vector([number(-1.0, 1.0), number(-1.0, 1.0), number(-1.0, 1.0)]);
            let turned = Matrix::rotation(around, number(0.0, 360.0));
            let stretched = Matrix::scale(Vector([number(300.0, 2e3), number(300.0, 2e3), -number(300.0, 2e3)]));
            let offset = Vector([number(-900.0, 900.0), number(-900.0, 900.0), number(-900.0, 900.0)]);
            form.placed(&Placement { matrix: turned * stretched, offset }).unwrap()
        })
    })
}

const OPERATIONS: [Operation; 3] = [Operation::Union, Operation::Difference, Operation::Intersection];

/// proves: GEB-087 GEB-088 GEB-089
#[test]
fn volumes_add_up_and_nothing_is_open() {
    let mut open_before = 0;
    for [a, b] in pairs() {
        let [joined, cut, shared] = OPERATIONS.map(|operation| a.combined(operation, &b, TOLERANCE).unwrap());
        let [of_a, of_b, joined_size, cut_size, shared_size] =
            [&a, &b, &joined, &cut, &shared].map(|solid| volume(solid.triangles()));
        assert!(of_a > 0.0 && of_b > 0.0);
        assert!((joined_size + shared_size - of_a - of_b).abs() < 1e-6 * (of_a + of_b));
        assert!((cut_size + shared_size - of_a).abs() < 1e-6 * (of_a + of_b));
        for solid in [joined, cut, shared] {
            open_before += open_sides(&solid.triangles().collect::<Vec<_>>());
            let fewer = reduced(&solid);
            assert!(fewer.len() <= solid.triangles().count() + 4);
            assert!((volume(fewer.clone()) - volume(solid.triangles())).abs() < 1e-5 * (of_a + of_b));
            assert_eq!(open_sides(&fewer), 0);
        }
    }
    assert!(open_before > 0, "there was nothing to close");
}

#[test]
fn reducing_keeps_marks_apart() {
    let row = [(2000.0, 'a'), (4000.0, 'b')].into_iter().fold(cube([0.0; 3], 1000.0, 'a'), |row, (x, mark)| {
        row.combined(Operation::Union, &cube([x, 0.0, 0.0], 1000.0, mark), TOLERANCE).unwrap()
    });
    let triangles = reduced(&row);
    assert_eq!(triangles.len(), 20);
    let area = |of: char| -> f64 {
        let own = triangles.iter().filter(|(_, mark)| *mark == of);
        own.map(|([a, b, c], _)| (*b - *a).cross(*c - *a).length() / 2.0).sum()
    };
    assert_eq!((area('a').round(), area('b').round()), (36e6, 20e6));
}

#[test]
fn any_tolerance_comes_to_an_end() {
    let [a, b] = pairs().nth(7).unwrap();
    for tolerance in [1e-300, 1e-12, 1.0, 500.0, 1e9] {
        assert!(OPERATIONS.iter().all(|operation| a.combined(*operation, &b, tolerance).is_some()));
    }
}

/// proves: GEA-147
///
/// The original stops with an error on straight pieces, as their angle isn't a number for it.
#[test]
fn straight_paths_can_be_widened() {
    let paths = [[[0.0, 0.0, 0.0], [0.3, 0.1, 9.7]], [[0.0, -1.0, 0.0], [0.3, -0.9, 9.7]]];
    let [first, second] = paths.map(|path| [path.map(Vector)]);
    let shape = [[Vector([-1.0, 0.0, 0.0]), Vector([1.0, 0.0, 0.0])]];
    let shape = Profile { segments: &shape, direction: [Vector::ZERO, Vector([0.0, -1.0, 0.0])] };
    for longest in [0.7, 1.1, 3.0] {
        let sweep = Sweep { longest, widened: true, ..Sweep::default() };
        let swept = sweep.along([&first, &second], [shape; 2]).unwrap();
        let count = (first[0][1].length() / longest) as usize + 1;
        assert_eq!((swept.faces.len(), swept.places.len()), (count, count + 1));
        assert!(swept.places.iter().flat_map(|(_, shape)| shape).all(|[a, b]| ((*b - *a).length() - 2.0).abs() < 1e-9));
    }
}

#[test]
fn what_cannot_be_swept_is_nothing() {
    let path = [[Vector::ZERO, Vector([0.0, 0.0, 1e5])]];
    let other = [[Vector([0.0, 1.0, 0.0]), Vector([0.0, 1.0, 1e5])]];
    let shape = Profile { segments: &path, direction: other[0] };
    assert!(Sweep::default().along([&path, &other], [shape; 2]).is_some());
    assert!(Sweep { longest: 1e-4, ..Sweep::default() }.along([&path, &other], [shape; 2]).is_none());
    assert!(Sweep::default().along([&path, &[]], [shape; 2]).is_none());
    let nowhere = Profile { direction: [Vector::ZERO; 2], ..shape };
    assert!(Sweep::default().along([&path, &other], [shape, nowhere]).is_none());
}

#[test]
fn any_tolerance_gives_an_answer() {
    let (cube, nothing) = (Solid::cuboid(Vector([1.0; 3]), 'a'), Solid::new([]));
    for tolerance in [0.0, -1.0, f64::INFINITY, f64::NAN] {
        for operation in [Operation::Union, Operation::Difference, Operation::Intersection] {
            assert!(cube.combined(operation, &nothing, tolerance).is_some());
            assert!(cube.combined(operation, &cube, tolerance).is_some());
        }
    }
}

/// Parts have triangles without a height where a corner of one surface lies on the side of another.
#[test]
fn triangles_without_height_change_nothing() {
    let [a, b, c, d] = [[0.0; 3], [17.6, 4.6, 4.6], [0.7, 19.8, 2.7], [1.1, 0.4, 7.2]].map(|at| Vector(at) * 1000.0);
    let middle = Vector([12.53, 9.16, 4.03]) * 1000.0;
    let other = cube([9000.0, 7000.0, 8000.0], 8000.0, 'b');
    let results = |triangles: &[Triangle]| {
        let body = Solid::new(triangles.iter().map(|corners| (corners.to_vec(), 'a')));
        [Operation::Union, Operation::Difference, Operation::Intersection]
            .map(|operation| volume(body.combined(operation, &other, TOLERANCE).unwrap().triangles()))
    };
    let shared = [[a, b, d], [a, d, c], [b, c, d]];
    let whole = results(&[&[[a, c, b]][..], &shared].concat());
    let divided = results(&[&[[b, middle, c], [a, c, middle], [a, middle, b]][..], &shared].concat());
    for (whole, divided) in whole.into_iter().zip(divided) {
        assert!((whole - divided).abs() < 1e-6 * whole.abs(), "{whole} {divided}");
    }
}

/// Many small steps in a row, as a file with bodies on a grid has them.
#[test]
fn bodies_on_a_grid_leave_no_gaps() {
    let turned = |degrees, reach: [f64; 3], at| {
        let matrix = Matrix::rotation(Vector::AXES[1], degrees);
        Solid::cuboid(Vector(reach), 'a').placed(&Placement { matrix, offset: Vector(at) }).unwrap()
    };
    let one = turned(90.0, [1500.0, 1000.0, 500.0], [-500.0, 1000.0, -500.0]);
    let two = turned(270.0, [500.0, 500.0, 1500.0], [-500.0, 500.0, 500.0]);
    let place = Placement { matrix: Matrix::rotation(Vector::AXES[1], 90.0), offset: Vector([1000.0, 500.0, 1000.0]) };
    let three = Solid::turned(4, Vector::AXES[2], &[[1000.0, 0.0], [1000.0, 1000.0]], 'a').placed(&place).unwrap();
    let joined = one.combined(Operation::Union, &two, TOLERANCE).unwrap();
    let joined = joined.combined(Operation::Union, &three, TOLERANCE).unwrap();
    assert_eq!(open_sides(&reduced(&joined)), 0);
}

#[test]
fn bodies_with_many_surfaces_can_be_cut() {
    let ball =
        Solid::ball(128, 'a').placed(&Placement { matrix: Matrix::scale(Vector([1e3; 3])), offset: Vector::ZERO });
    let ball = ball.unwrap();
    let other = ball.placed(&Placement::at(Vector([700.0, 300.0, 100.0]))).unwrap();
    assert!(ball.combined(Operation::Difference, &other, TOLERANCE).is_some());
}
