//! Areas are divided without gaps, also where points lie almost on each other.
#![allow(clippy::unwrap_used, reason = "a test may stop")]

use decimal::Decimal;
use mesh::{Join, Vector, divide};

fn point([x, y]: [&str; 2]) -> Vector<Decimal> {
    Vector::new(x.parse().unwrap(), "-.5".parse().unwrap(), y.parse().unwrap())
}

#[test]
fn close_points_leave_no_gap() {
    let corners =
        [["82.447", "-50.777"], ["105.754", "-44.532"], ["107.5", "-42.839"], ["75.17", "-48.128"]].map(point);
    let near = [["105.75230102690438", "-44.532455231775096"], ["107.49893911231153", "-42.83917355505674"]].map(point);
    let area = |[a, b, c]: [Vector<Decimal>; 3]| (b - a).cross(c - a).real().length() / 2.0;
    let whole = area([corners[0], corners[1], corners[2]]) + area([corners[2], corners[3], corners[0]]);
    for join in [Join::InOrder, Join::Nearest] {
        let front = (corners[1] - corners[0]).cross(corners[2] - corners[0]).real();
        let divided = divide(front, &corners, near.map(|end| [corners[1], end]), join).unwrap();
        let sum: f64 = divided.triangles().map(area).sum();
        assert!((whole - sum).abs() < 0.1, "{whole} {sum} {divided:?}");
    }
}
