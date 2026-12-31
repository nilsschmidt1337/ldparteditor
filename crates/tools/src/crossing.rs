use std::collections::BTreeSet;
use std::sync::Arc;

use ldraw::{Audience, Colour, DEEPEST, Definition, Drawn, Found, Library, Placed, Point, Shape, ShapeKind};
use mesh::crossing::{crossing, meeting_lines, piercing, triangles};
use mesh::{Near, VertexKey, united};

use crate::settings::{choice, settings};
use crate::sound::{PLACES, finished};
use crate::tool::{Input, Operation, Output, Refusal};
use crate::{Scope, keyed};

/// Shorter lines are left out.
const SHORT: f64 = 0.01;
/// Shapes that are this close to each other may touch.
const TOUCHING: f64 = 0.001;

settings! {
    /// Adds edges where surfaces go through each other.
    pub struct CrossingEdges {
        scope: Scope = Scope::Selection, "Work on", Scope::KIND, "";
    }
}

impl Operation for CrossingEdges {
    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let shapes = input.flattened().shapes;
        let mut files = Vec::new();
        let mut path = input.file.iter().map(|file| file.path.clone()).collect();
        files_of(&input.document.clone().into(), input.library, None, &mut path, &mut files);
        let faces = shapes.iter().filter(|placed| placed.shape.kind().is_face()).zip(files);
        let faces = faces.filter(|(placed, _)| input.is_in(self.scope, placed));
        let (faces, files): (Vec<&[Point]>, Vec<_>) = faces.map(|(placed, file)| (placed.shape.points(), file)).unzip();
        Refusal::unless_selected(!faces.is_empty() || self.scope != Scope::Selection, "surfaces")?;
        // What a used file does within itself is right as it is.
        let pairs = neighbours(&faces, input.progress).filter(|(a, b)| files[*a].is_none() || files[*a] != files[*b]);
        let lines: Vec<[Point; 2]> = pairs.flat_map(|(a, b)| meeting_lines(faces[a], faces[b], SHORT)).collect();
        let lines = united(&lines).into_iter().filter_map(|ends| finished(Shape::line(Colour::EDGE, ends)));
        let lines: Vec<Shape> = lines.collect();
        Ok(Output::replacing([], input.place, &lines).count(lines.len(), "edge", "edges"))
    }
}

/// Which use of a file a surface comes with: how many surfaces there were before it, and how deep it is. Nothing for
/// surfaces of the part itself.
type Use = Option<(usize, usize)>;

/// Tells for every surface, in the order of [`flatten`](ldraw::flatten), which use of a file it comes with.
fn files_of(file: &Definition, library: &Library, own: Use, path: &mut Vec<Arc<str>>, files: &mut Vec<Use>) {
    for item in file.outline().items.iter().filter(|item| item.audience != Audience::WithTextures) {
        match file.document().line_at(item.position).and_then(|line| Drawn::of(line.meaning())) {
            Some(Drawn::Shape(shape)) if shape.kind().is_face() => files.push(own),
            Some(Drawn::Reference(reference)) if path.len() < DEEPEST => {
                if let Found::Here(key, file) = library.find(&reference.name)
                    && !path.contains(&key.path)
                {
                    let own = Some((files.len(), path.len()));
                    path.push(key.path);
                    files_of(&file, library, own, path, files);
                    path.pop();
                }
            }
            _ => {}
        }
    }
}

/// Every two surfaces that may meet and don't share an edge.
pub(crate) fn neighbours(faces: &[&[Point]], progress: &dyn Fn(f32)) -> impl Iterator<Item = (usize, usize)> {
    let keys = |face: &&[Point]| face.iter().map(|point| VertexKey::new(*point)).collect::<BTreeSet<_>>();
    let keys: Vec<_> = faces.iter().map(keys).collect();
    let tree = Near::of(faces);
    let pairs = faces.iter().enumerate().flat_map(move |(at, face)| {
        progress(at as f32 / faces.len() as f32);
        tree.beside(face, 2.0 * TOUCHING).into_iter().filter(move |other| *other > at).map(move |other| (at, other))
    });
    pairs.filter(move |(a, b)| keys[*a].intersection(&keys[*b]).count() != 2)
}

choice! {
    /// What lines meet.
    pub enum Meeting {
        Lines = "lines", "Other lines";
        Surfaces = "surfaces", "Surfaces";
    }
}

choice! {
    /// One of two lines.
    pub enum Reference {
        First = "first", "The first line";
        Last = "last", "The last line";
    }
}

settings! {
    /// Adds points where lines cross each other or go through surfaces.
    pub struct CrossingPoints {
        with: Meeting = Meeting::Lines, "Lines cross", Meeting::KIND,
            "Selected ones, or all of them if none are selected.";
        on: Reference = Reference::Last, "Points are on", Reference::KIND,
            "Two lines may pass each other without touching.", when "with" = ["lines"];
    }
}

impl Operation for CrossingPoints {
    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let shapes = input.flattened().shapes;
        let lines = selected_or_all(input, &shapes, |kind| kind == ShapeKind::Line);
        let has_length = |[a, b]: &[Point; 2]| VertexKey::new(*a) != VertexKey::new(*b);
        let mut lines: Vec<[Point; 2]> = lines.filter_map(|ends| ends.try_into().ok()).filter(has_length).collect();
        if self.on == Reference::First {
            lines.reverse();
        }
        let keys: Vec<_> = lines.iter().map(|ends| ends.map(VertexKey::new)).collect();
        // What shares a point meets there, and nowhere else.
        let is_apart = |at: usize, points: &[VertexKey]| !points.iter().any(|key| keys[at].contains(key));
        let faces = selected_or_all(input, &shapes, ShapeKind::is_face).flat_map(triangles);
        let faces: Vec<[Point; 3]> = if self.with == Meeting::Surfaces { faces.collect() } else { vec![] };
        let tree = Near::of(&faces);
        let mut found = Vec::new();
        for (at, line) in lines.iter().enumerate() {
            (input.progress)(at as f32 / lines.len() as f32);
            if self.with == Meeting::Surfaces {
                let near = tree.beside(line, TOUCHING).into_iter().map(|face| faces[face]);
                let near = near.filter(|face| is_apart(at, &face.map(VertexKey::new)));
                found.extend(near.filter_map(|face| piercing(*line, face)));
            } else {
                let others = (at + 1..lines.len()).filter(|other| is_apart(at, &keys[*other]));
                found.extend(others.filter_map(|other| crossing(*line, lines[other])));
            }
        }
        let points = keyed(found.into_iter().map(|point| point.map(|value| value.round_places(PLACES))));
        let new = points.values().filter_map(|point| Shape::new(ShapeKind::Vertex, Colour::MAIN, &[*point]));
        Ok(Output::replacing([], input.place, new).count(points.len(), "point", "points"))
    }
}

/// The points of all selected shapes of some kinds; of all such shapes if none is selected.
fn selected_or_all<'a>(
    input: &Input<'_>,
    shapes: &'a [Placed],
    is_wanted: impl Fn(ShapeKind) -> bool,
) -> impl Iterator<Item = &'a [Point]> {
    let all = shapes.iter().filter(|placed| is_wanted(placed.shape.kind()));
    let (selected, others): (Vec<_>, Vec<_>) = all.partition(|placed| input.is_in(Scope::Selection, placed));
    let chosen = if selected.is_empty() { others } else { selected };
    chosen.into_iter().map(|placed| placed.shape.points())
}
