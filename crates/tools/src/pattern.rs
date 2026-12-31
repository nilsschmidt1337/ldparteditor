use std::collections::BTreeMap;

use ldraw::{Colour, Point, Shape, ShapeKind};
use mesh::crossing::{length_over, sides};
use mesh::{Join, Vector, divide};

use crate::settings::settings;
use crate::sound::finished;
use crate::tool::{Input, Operation, Output, Refusal};

/// How far a point of the outline may be from the plane of the others.
const FLAT: f64 = 1e-3;
/// How much of a coloured line has to be in an area to colour it.
const TOUCHES: f64 = 1e-2;

settings! {
    /// Fills a flat outline with triangles: the selected edges are the outline, and also divide it. Selected lines of
    /// any other colour give their colour to the area they are in.
    pub struct Pattern {}
}

impl Operation for Pattern {
    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let mut outline: Vec<[Point; 2]> = Vec::new();
        let mut colours: Vec<(Colour, [Vector; 2])> = Vec::new();
        for (_, shape) in input.selected_shapes() {
            match (shape.kind(), shape.points()) {
                (ShapeKind::Line, [a, b]) if shape.colour != Colour::EDGE => {
                    colours.push((shape.colour, [a.real(), b.real()]));
                }
                (ShapeKind::Line | ShapeKind::Triangle | ShapeKind::Quad, points) => outline.extend(sides(points)),
                _ => {}
            }
        }
        Refusal::unless_selected(!outline.is_empty(), "the edges of an outline")?;
        let divided = divide(plane(&outline)?, &[], outline, Join::Nearest).ok_or(NO_AREA)?;
        Refusal::unless(!divided.has_open_end(), "The outline has an open end")?;
        let triangles = divided.areas().into_iter().flat_map(|area| {
            let colour = colour(&area, &colours);
            area.into_iter().filter_map(move |corners| finished(Shape::triangle(colour, corners)))
        });
        let triangles: Vec<Shape> = triangles.collect();
        if triangles.is_empty() {
            return Err(NO_AREA);
        }
        Ok(Output::adding(input.place, &triangles).count(triangles.len(), "triangle", "triangles"))
    }
}

const NO_AREA: Refusal = Refusal::Impossible(std::borrow::Cow::Borrowed("The outline has no area"));

/// The direction of the front of a flat outline.
fn plane(outline: &[[Point; 2]]) -> Result<Vector, Refusal> {
    let mut points: Vec<Vector> = outline.iter().flatten().map(|point| point.real()).collect();
    points.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let first = points[0];
    let mut ways: Vec<Vector> = points.iter().map(|point| *point - first).collect();
    ways.retain(|way| way.length() > FLAT);
    let longer = |a: &&Vector, b: &&Vector| a.length().total_cmp(&b.length());
    let fronts = |way: &Vector| -> Vec<Vector> {
        let fronts = way.unit().into_iter().flat_map(|way| ways.iter().map(move |other| other.cross(way)));
        fronts.filter(|front| front.length() > FLAT).collect()
    };
    // The points farthest away say in which plane it is, the first three which side is the front.
    let across = fronts(ways.iter().max_by(longer).ok_or(NO_AREA)?);
    let across = across.iter().max_by(longer).ok_or(NO_AREA)?;
    let side = fronts(&ways[0]).first().map_or(0.0, |front| front.dot(*across));
    let front = (*across * side).unit().ok_or(NO_AREA)?;
    let is_flat = points.iter().all(|point| (*point - first).dot(front).abs() <= FLAT);
    Refusal::unless(is_flat, "The outline isn't flat").map(|()| front)
}

/// The colour of the lines that run through an area; the one with the longest lines if there are several.
fn colour(area: &[[Point; 3]], lines: &[(Colour, [Vector; 2])]) -> Colour {
    let mut lengths: BTreeMap<String, (f64, Colour)> = BTreeMap::new();
    for (colour, ends) in lines {
        let length: f64 = area.iter().map(|corners| length_over(*ends, corners.map(Vector::real))).sum();
        lengths.entry(colour.to_string()).or_insert((0.0, *colour)).0 += length;
    }
    let most = lengths.into_values().filter(|(length, _)| *length > TOUCHES).max_by(|a, b| a.0.total_cmp(&b.0));
    most.map_or(Colour::MAIN, |(_, colour)| colour)
}
