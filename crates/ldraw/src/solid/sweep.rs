use std::collections::HashSet;

use decimal::Decimal;
use mesh::{Profile, Segment, Sweep, Swept, Vector, VertexKey};

use crate::{Colour, Point, Shape, ShapeKind};

/// Leads the shape that is drawn with some lines along the paths that are drawn with others. What a line stands for is
/// told by its colour: 1 and 2 are the paths, 5 is the shape, 4 its direction, 13 and 12 are a second shape that it
/// changes into, and 7 touches the points that leave edges.
///
/// If that can't be done, a sentence without its full stop says why.
pub fn swept<'a>(shapes: impl IntoIterator<Item = &'a Shape>, sweep: &Sweep<Decimal>) -> Result<Swept, &'static str> {
    let lines: Vec<_> = shapes.into_iter().filter(|shape| shape.kind() == ShapeKind::Line).collect();
    let of = |code: u32| -> Vec<[Point; 2]> {
        let own = lines.iter().filter(|line| line.colour == Colour::Code(code));
        own.filter_map(|line| line.points().try_into().ok()).collect()
    };
    let [direction] = of(4)[..] else {
        return Err("Exactly one line in colour 4 must go from the first path to the second beside the shape");
    };
    let mut first = of(5);
    let (mut second, other_direction) = match of(12)[..] {
        [] => (first.clone(), direction),
        [other] => (of(13), other),
        _ => return Err("Only one line can have colour 12, which gives the direction of the second shape"),
    };
    let paths = [of(1), of(2)];
    if first.is_empty() || paths.iter().any(Vec::is_empty) {
        return Err("Paths need lines in colours 1 and 2, the shape needs lines in colour 5");
    }
    if first.len() != second.len() {
        return Err("Both shapes (colours 5 and 13) need equally many lines");
    }
    if paths[0].len() != paths[1].len() {
        return Err("Both paths (colours 1 and 2) need equally many lines");
    }
    let marked: HashSet<_> = of(7).into_iter().flatten().map(VertexKey::new).collect();
    let mut known = HashSet::new();
    let ends: Vec<_> = first.iter().flatten().copied().zip(second.iter().flatten().copied()).collect();
    for (a, b) in ends {
        // A line without length leaves an edge.
        if marked.contains(&VertexKey::new(a)) && known.insert([a, b].map(VertexKey::new)) {
            first.push([a; 2]);
            second.push([b; 2]);
        }
    }
    let real = |lines: &[[Point; 2]]| -> Vec<Segment> { lines.iter().map(|line| line.map(Vector::real)).collect() };
    let ([first, second], paths) = ([first, second].map(|shape| real(&shape)), paths.map(|path| real(&path)));
    let shapes = [
        Profile { segments: &first, direction: direction.map(Vector::real) },
        Profile { segments: &second, direction: other_direction.map(Vector::real) },
    ];
    let swept = sweep.to().along([&paths[0], &paths[1]], shapes);
    swept.ok_or("This would make too many surfaces; allow longer pieces")
}
