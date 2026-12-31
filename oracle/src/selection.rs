//! Parts with a selection, and what the original program had selected at the end.
#![allow(clippy::unwrap_used, reason = "only tests use it, and they may stop")]

use std::collections::BTreeSet;

use decimal::Decimal;
use ldraw::{Document, Drawn, Library, LineId, Placed, ShapeKind, flatten};
use mesh::{Vector, VertexKey};
use tools::{Growth, Kinds, Reach, Selection};

use crate::{Job, Shows};

/// Something that is selected: a line of the part itself, a shape of a file in it, or a point.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Thing {
    Line(usize),
    Inside(usize, u32),
    Point(VertexKey),
}

/// A part and what a job about selecting says.
pub struct Case {
    /// The part.
    pub document: Document,
    shapes: Vec<Placed>,
    /// Numbers of lines that use a file with something in it.
    full: BTreeSet<usize>,
    /// What is selected before.
    pub selection: Selection,
    /// What is hidden before.
    pub hidden: Selection,
    /// What can be selected.
    pub kinds: Kinds,
    /// The options.
    pub growth: Growth,
    /// How far the selection spreads.
    pub reach: Reach,
}

impl Case {
    /// Reads a job. The library has everything that the part needs.
    pub fn new(job: &Job, library: &Library) -> Self {
        let document = job.part();
        let shapes = flatten(&document, None, library).shapes;
        let from_files = shapes.iter().filter(|placed| placed.inside.is_some());
        let mut case = Self {
            full: from_files.filter_map(|placed| document.position(placed.line)).map(|position| position + 1).collect(),
            shapes,
            document,
            selection: Selection::default(),
            hidden: Selection::default(),
            kinds: Kinds::ALL,
            growth: Growth::default(),
            reach: Reach::Alike,
        };
        let line = |number: usize| case.document.line_at(number - 1).unwrap().id();
        let marked = |(lines, inside): (BTreeSet<usize>, BTreeSet<(usize, u32)>)| Selection {
            lines: lines.into_iter().map(line).collect(),
            inside: inside.into_iter().map(|(number, place)| (line(number), place)).collect(),
            ..Selection::default()
        };
        case.selection = marked((job.lines.clone().unwrap_or_default(), job.inside.clone()));
        case.selection.points = tools::keyed(job.points.iter().copied());
        if let Some(hidden) = job.settings.get("hide") {
            case.hidden = marked(crate::marked(hidden));
        }
        let (mut angle, growth) = (Decimal::ZERO, &mut case.growth);
        for (name, value) in &job.settings {
            let is_on = value == "true";
            match name.as_str() {
                "hide" => {}
                "vertices" => case.kinds.points = is_on,
                "lines" => case.kinds.lines = is_on,
                "triangles" => case.kinds.triangles = is_on,
                "quads" => case.kinds.quads = is_on,
                "condlines" => case.kinds.conditionals = is_on,
                "scope" => {
                    case.reach = [Reach::Alike, Reach::Connected, Reach::Touching][value.parse::<usize>().unwrap()]
                }
                "colour" => growth.same_colour = is_on,
                "type" => growth.same_kind = is_on,
                "orientation" => growth.same_direction = is_on,
                "angle" => angle = value.parse().unwrap(),
                "distance" => growth.joins = is_on,
                "equalDistance" => growth.distance = value.parse().unwrap(),
                "hidden" => growth.hidden = is_on,
                "noSubfiles" => growth.without_subparts = is_on,
                "wholeSubfiles" => growth.whole_subparts = is_on,
                "edgeAdjacency" => growth.by_edges = is_on,
                "edgeStop" => growth.stops_at_edges = is_on,
                // Where the pointer is, and what else counts for it.
                "turn" | "from" | "to" | "aim" | "ctrl" | "alt" | "through" | "controls" | "adjacent" => {}
                _ => panic!("{name}"),
            }
        }
        growth.angle = angle;
        case
    }

    fn number(&self, line: LineId) -> usize {
        self.document.position(line).unwrap() + 1
    }

    fn name(&self, thing: &Thing) -> String {
        match thing {
            Thing::Line(number) => format!("line {number}"),
            Thing::Inside(number, place) => format!("inside {number} {place}"),
            Thing::Point(key) => {
                let mut points = self.shapes.iter().flat_map(|placed| placed.shape.points());
                match points.find(|point| VertexKey::new(**point) == *key) {
                    Some(Vector([x, y, z])) => format!("point {x} {y} {z}"),
                    None => "a point no shape has".to_owned(),
                }
            }
        }
    }

    /// Puts both programs' answers in the same form: files are given by all of their shapes, and points that come with
    /// a file selected as a whole, or are hidden, are left out. So is where an empty file begins, which is a point for
    /// the original.
    fn normal(&self, things: BTreeSet<Thing>) -> BTreeSet<Thing> {
        let drawn = |placed: &&Placed| placed.shape.kind() != ShapeKind::Vertex;
        let is_there =
            |placed: &Placed, number| placed.inside.is_some_and(|place| things.contains(&Thing::Inside(number, place)));
        let lines = self.document.lines().map(|line| Drawn::of(line.meaning()));
        let files = lines.enumerate().filter_map(|(at, drawn)| match drawn {
            Some(Drawn::Reference(file)) if !self.full.contains(&(at + 1)) => {
                Some(VertexKey::new(file.placement.offset))
            }
            _ => None,
        });
        let mut dropped: BTreeSet<_> = files.collect();
        for shapes in self.shapes.chunk_by(|a, b| a.line == b.line) {
            let number = self.number(shapes[0].line);
            let is_whole = shapes.iter().filter(drawn).all(|placed| is_there(placed, number));
            let gone = shapes.iter().filter(|placed| is_whole || self.hidden.holds(placed));
            dropped.extend(gone.flat_map(|placed| placed.shape.points()).map(|point| VertexKey::new(*point)));
        }
        let mut things = things;
        things.retain(|thing| match thing {
            Thing::Point(key) => !dropped.contains(key),
            Thing::Line(number) => !self.full.contains(number),
            Thing::Inside(..) => true,
        });
        things
    }

    fn ours(&self, selection: &Selection) -> BTreeSet<Thing> {
        let own = self.shapes.iter().filter(|placed| placed.inside.is_none());
        let vertices = own.filter(|placed| placed.shape.kind() == ShapeKind::Vertex).map(|placed| placed.line);
        let vertices: BTreeSet<LineId> = vertices.collect();
        let lines = selection.lines.difference(&vertices).map(|line| Thing::Line(self.number(*line)));
        let of_files = self.shapes.iter().filter(|placed| placed.shape.kind() != ShapeKind::Vertex);
        let of_files = of_files.filter(|placed| selection.holds(placed));
        let inside = of_files.filter_map(|placed| Some(Thing::Inside(self.number(placed.line), placed.inside?)));
        self.normal(lines.chain(inside).chain(selection.points.keys().map(|key| Thing::Point(*key))).collect())
    }

    /// How a selection differs from what the original had selected at the end, apart from what `fixes.tsv` lists.
    pub fn differences(&self, job: &Job, selection: &Selection) -> Vec<String> {
        let is_body = |line: &LineId| {
            let drawn = self.document.line(*line).and_then(|line| Drawn::of(line.meaning()));
            matches!(drawn, Some(Drawn::Solid { .. }))
        };
        let mut selection = selection.clone();
        if job.shows == Shows::Bodies {
            selection = Selection { lines: selection.lines, ..Selection::default() };
        }
        selection.lines.retain(|line| is_body(line) == (job.shows == Shows::Bodies));
        let (ours, theirs) = (self.ours(&selection), self.theirs(&job.result()));
        let only = |who: &str, a: &BTreeSet<Thing>, b| {
            a.difference(b).map(|thing| format!("only {who}: {}", self.name(thing))).collect::<Vec<_>>()
        };
        job.unexpected([only("ours", &ours, &theirs), only("theirs", &theirs, &ours)].concat())
    }

    fn theirs(&self, text: &str) -> BTreeSet<Thing> {
        let thing = |line: &str| {
            let (kind, rest) = line.split_once(' ')?;
            Some(match kind {
                "line" => Thing::Line(rest.parse().unwrap()),
                "inside" => {
                    let (line, place) = rest.split_once(' ').unwrap();
                    Thing::Inside(line.parse().unwrap(), place.parse().unwrap())
                }
                _ => {
                    let point: Vec<Decimal> = rest.split_whitespace().map(|word| word.parse().unwrap()).collect();
                    Thing::Point(VertexKey::new(Vector(point.try_into().unwrap())))
                }
            })
        };
        self.normal(text.lines().filter_map(thing).collect())
    }
}

/// Fails if `select` answers something else than the original in one of the jobs of a tool.
pub fn compare(tool: &str, select: impl Fn(&Job, &Case, &Library) -> Selection) {
    let mut library = crate::library();
    let mut failed = Vec::new();
    for job in crate::jobs(tool) {
        crate::add_neighbours(&mut library, &job);
        crate::load(&mut library, &job.part());
        let case = Case::new(&job, &library);
        let found = case.differences(&job, &select(&job, &case, &library));
        if !found.is_empty() {
            let first = found.iter().take(8).map(String::as_str).collect::<Vec<_>>().join("\n  ");
            failed.push(format!("{}: {} differences\n  {first}", job.name, found.len()));
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}
