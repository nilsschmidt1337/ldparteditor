//! Finding what is under the pointer or in a rectangle, and selecting it.

use std::collections::{BTreeSet, HashMap, HashSet};

use ldraw::{Drawn, LineId, Meaning, Point, Shape, ShapeKind};
use mesh::Vector;
use tools::{Kinds, Selecting, Selection};
use viewport::{Covering, FaceMode, Hit, HitKind, Layer, Scene, View};

use crate::contents::kind_name;
use crate::history::Step;
use crate::{Aim, Editor, Part, Problem, Shown, Viewing};

/// A place in a view, in pixels from its corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Zone {
    /// One spot, for a press.
    At(f64, f64),
    /// A rectangle with these two corners.
    Within([[f64; 2]; 2]),
}

impl Zone {
    /// A rectangle that is as small as a spot is one.
    fn settled(self) -> Self {
        match self {
            Self::Within([[x, y], [right, down]]) if (right - x).hypot(down - y) < SAME => Self::At(x, y),
            _ => self,
        }
    }
}

/// What becomes of the selection when something is picked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Combine {
    /// Only what was picked is selected then.
    Replace,
    /// It is added, but subparts that were selected already are let go.
    Add,
    /// It is added or let go, depending on whether it was selected.
    Toggle,
}

/// How near the pointer has to be to a point or an edge, in pixels.
const REACH: f64 = 8.0;
/// How near it has to be to mean everything that meets in a point.
const ON: f64 = 3.0;
/// Things this near to each other are at the same place, in pixels. A smaller rectangle is a spot.
const SAME: f64 = 1.0;

impl Shown<'_> {
    /// What a place of the view holds, as the pointer looks for it. Nothing if none of its kinds can be selected, so
    /// that the selection stays as it is.
    pub fn pick(&self, editor: &Editor, viewing: &Viewing, zone: Zone) -> Option<Selection> {
        let (kinds, search) = (viewing.kinds, self.search(editor, viewing, viewing.kinds)?);
        let zone = zone.settled();
        match viewing.aim {
            Aim::Points => kinds.points.then(|| search.points(zone, viewing.eyes[self.eye].display.control_points)),
            Aim::Edges => (kinds.lines || kinds.conditionals).then(|| search.shapes(zone, false)),
            Aim::Faces => (kinds.triangles || kinds.quads).then(|| search.shapes(zone, true)),
            Aim::Subparts => Some(search.subparts(zone)),
        }
    }

    /// Where a solid body is under the pointer, if it is in front of everything else. No line has its surfaces.
    pub(crate) fn body_at(&self, part: &Part, [x, y]: [f64; 2]) -> Option<Vector> {
        let hit = self.stage.scene().face_at(&self.view, x, y, Covering::Every)?;
        let (line, place) = line_of(&hit);
        (place.is_none() && !matches!(meaning(part, &line)?, Meaning::Shape(_))).then_some(hit.at)
    }

    /// The surface that is seen under the pointer, with exact corners. Solid bodies have none.
    pub(crate) fn surface_at(&self, editor: &Editor, viewing: &Viewing, [x, y]: [f64; 2]) -> Option<Shape> {
        if viewing.eyes[self.eye].display.faces == FaceMode::Hidden {
            return None;
        }
        let covering = if viewing.sees_through { Covering::Opaque } else { Covering::Every };
        let search = Search { covering, ..self.search(editor, viewing, Kinds::ALL)? };
        let hit = search.scene.face_at(search.view, x, y, covering)?;
        search.shape(&hit, &search.inner(std::slice::from_ref(&hit))).cloned()
    }

    /// The points in a place of the view, whatever the pointer looks for.
    pub fn points(&self, editor: &Editor, viewing: &Viewing, zone: Zone) -> Vec<Point> {
        let Some(search) = self.search(editor, viewing, Kinds::ALL) else { return Vec::new() };
        let found = search.points(zone.settled(), viewing.eyes[self.eye].display.control_points);
        found.points.into_values().collect()
    }

    fn search<'a>(&'a self, editor: &'a Editor, viewing: &Viewing, kinds: Kinds) -> Option<Search<'a>> {
        let part = editor.get(self.stage.part?)?;
        let covering = match (viewing.eyes[self.eye].display.covered_points, viewing.sees_through) {
            (true, _) => Covering::Nothing,
            (false, true) => Covering::Opaque,
            (false, false) => Covering::Every,
        };
        Some(Search { scene: self.stage.scene(), part, editor, view: &self.view, covering, kinds })
    }
}

/// Looks for something in a view.
struct Search<'a> {
    scene: &'a Scene,
    part: &'a Part,
    editor: &'a Editor,
    view: &'a View,
    /// Which surfaces hide what is behind them.
    covering: Covering,
    kinds: Kinds,
}

const POINT: HitKind = HitKind::Stroke(Layer::Point);
const EDGE: HitKind = HitKind::Stroke(Layer::Edge);
const CONDITIONAL: HitKind = HitKind::Stroke(Layer::Conditional);
const DISTANCE: HitKind = HitKind::Stroke(Layer::Distance);
const ANGLE: HitKind = HitKind::Stroke(Layer::Angle);

impl Search<'_> {
    /// Where the zone is a rectangle, everything that is all inside; else what is nearest, with all that is right there.
    fn hits(&self, zone: Zone, reach: f64, kinds: &[HitKind]) -> Vec<Hit> {
        let kinds = self.drawn(kinds);
        match zone {
            Zone::Within(corners) => self.scene.within(self.view, corners, &kinds, self.covering),
            Zone::At(x, y) => self.nearest(self.scene.strokes_at(self.view, [x, y], reach, &kinds, self.covering)),
        }
    }

    /// Those of some kinds that the view shows. Points can also be found where they aren't drawn.
    fn drawn(&self, kinds: &[HitKind]) -> Vec<HitKind> {
        let is_drawn = |kind: &HitKind| match kind {
            HitKind::Stroke(layer @ (Layer::Edge | Layer::Conditional | Layer::Distance | Layer::Angle)) => {
                self.view.look.style_of(*layer).is_some()
            }
            _ => true,
        };
        kinds.iter().copied().filter(is_drawn).collect()
    }

    /// The first of some hits, with all that are at the same place on the screen.
    fn nearest(&self, mut hits: Vec<Hit>) -> Vec<Hit> {
        if let Some(first) = hits.first().map(|hit| self.place(hit)) {
            hits.retain(|hit| (self.place(hit) - first).length() <= SAME);
        }
        hits
    }

    /// Where something is on the screen.
    fn place(&self, hit: &Hit) -> Vector {
        Vector::flat(self.view.frame.place(hit.at))
    }

    fn points(&self, zone: Zone, with_controls: bool) -> Selection {
        let kinds = [POINT, HitKind::Control];
        let hits = self.hits(zone, REACH, if with_controls { &kinds } else { &kinds[..1] });
        let inner = self.inner(&hits);
        let points = hits.iter().filter_map(|hit| {
            // The picture only knows rounded coordinates.
            let distance = |point: &&Point| (point.real() - hit.at).length();
            let point = self.shape(hit, &inner)?.points().iter().min_by(|a, b| distance(a).total_cmp(&distance(b)))?;
            // A tool that shows what it would do shows points where the part has none yet.
            let is_changed = self.part.answer().is_some_and(|answer| answer.changed.contains(&line_of(hit).0));
            (!is_changed || hit.is_at(point.real())).then_some(point)
        });
        Selection::of_points(points.copied())
    }

    /// Edges or surfaces.
    fn shapes(&self, zone: Zone, are_faces: bool) -> Selection {
        let kinds: &[HitKind] = if are_faces { &[HitKind::Face, ANGLE] } else { &[EDGE, CONDITIONAL, DISTANCE] };
        let hits = match zone {
            Zone::At(x, y) => self.meeting(zone, are_faces).unwrap_or_else(|| {
                if !are_faces {
                    return self.hits(zone, REACH, kinds);
                }
                let face = self.scene.face_at(self.view, x, y, self.covering);
                face.map_or_else(|| self.hits(zone, REACH, &[ANGLE]), |face| vec![face])
            }),
            Zone::Within([a, b]) => {
                let is_inside = |point: &Point| {
                    let place = self.view.frame.place(point.real());
                    [0, 1].iter().all(|&axis| (a[axis].min(b[axis])..=a[axis].max(b[axis])).contains(&place[axis]))
                };
                let mut hits = self.hits(zone, REACH, kinds);
                // An angle is drawn as several strokes, but is only inside with all three points.
                hits.retain(|hit| match meaning(self.part, &line_of(hit).0) {
                    Some(Meaning::Shape(shape)) if hit.kind == ANGLE => shape.points().iter().all(is_inside),
                    _ => true,
                });
                if hits.is_empty() { self.meeting(zone, are_faces).unwrap_or_default() } else { hits }
            }
        };
        let inner = self.inner(&hits);
        let takes = |hit: &&Hit| {
            let Some(kind) = self.shape(hit, &inner).map(|shape| shape.kind()) else { return false };
            (kind.is_face() || kind == ShapeKind::Protractor) == are_faces && self.kinds.has(kind)
        };
        let found: Vec<_> = hits.iter().filter(takes).map(line_of).collect();
        Selection {
            lines: found.iter().filter(|(_, place)| place.is_none()).map(|(line, _)| *line).collect(),
            inside: found.iter().filter_map(|(line, place)| Some((*line, (*place)?))).collect(),
            ..Selection::default()
        }
    }

    /// Everything that meets in the only point that is there, if anything does.
    fn meeting(&self, zone: Zone, are_faces: bool) -> Option<Vec<Hit>> {
        let points = self.hits(zone, ON, &[POINT]);
        let first = points.first()?.at;
        let mut kinds = self.drawn(if are_faces { &[HitKind::Face, ANGLE] } else { &[EDGE, CONDITIONAL, DISTANCE] });
        if kinds.contains(&CONDITIONAL) {
            kinds.push(HitKind::Control);
        }
        let is_one = points.iter().all(|point| point.is_at(first));
        is_one.then(|| self.scene.at_point(self.view, first, &kinds)).filter(|hits| !hits.is_empty())
    }

    /// A rectangle takes files of which it holds a whole shape, or their points if they have nothing else.
    fn subparts(&self, zone: Zone) -> Selection {
        let kinds = [HitKind::Face, EDGE, CONDITIONAL, POINT];
        let files = |hits: Vec<Hit>| -> BTreeSet<LineId> {
            hits.iter().map(|hit| line_of(hit).0).filter(|line| is_whole(self.part, line)).collect()
        };
        let lines = match zone {
            Zone::At(x, y) => {
                let near = |reach| {
                    let kinds = self.drawn(&kinds[1..]);
                    let mut hits = self.scene.strokes_at(self.view, [x, y], reach, &kinds, self.covering);
                    hits.retain(|hit| is_whole(self.part, &line_of(hit).0));
                    self.nearest(hits)
                };
                let face = self.scene.face_at(self.view, x, y, self.covering);
                let lines = files(near(ON).into_iter().chain(face).collect());
                if lines.is_empty() { files(near(REACH)) } else { lines }
            }
            Zone::Within(_) => {
                let mut lines = files(self.hits(zone, REACH, &kinds[..3]));
                let mut others = files(self.hits(zone, REACH, &kinds[3..]));
                others.retain(|line| !lines.contains(line));
                let shapes = self.editor.flattened(self.part, &others);
                for placed in shapes.iter().filter(|placed| placed.shape.kind() != ShapeKind::Vertex) {
                    others.remove(&placed.line);
                }
                lines.append(&mut others);
                lines
            }
        };
        Selection::of_lines(lines)
    }

    /// The shapes behind lines of the part that were hit.
    fn inner(&self, hits: &[Hit]) -> HashMap<(LineId, u32), Shape> {
        let hits = hits.iter().map(line_of);
        let hits: HashSet<_> = hits.filter_map(|(line, place)| Some((line, place?))).collect();
        let shapes = self.editor.flattened(self.part, &hits.iter().map(|(line, _)| *line).collect());
        let shapes = shapes.into_iter().filter_map(|placed| Some(((placed.line, placed.inside?), placed.shape)));
        shapes.filter(|(key, _)| hits.contains(key)).collect()
    }

    /// The shape that was hit, with exact coordinates. Nothing if it is only shown by a tool.
    fn shape<'b>(&'b self, hit: &Hit, inner: &'b HashMap<(LineId, u32), Shape>) -> Option<&'b Shape> {
        match line_of(hit) {
            (line, Some(place)) => inner.get(&(line, place)),
            (line, None) => match meaning(self.part, &line)? {
                Meaning::Shape(shape) => Some(shape),
                _ => None,
            },
        }
    }
}

/// The line that something belongs to, and which of the shapes behind that line it is.
fn line_of(hit: &Hit) -> (LineId, Option<u32>) {
    (LineId::from_number(hit.tag.0), hit.inside.and_then(|tag| u32::try_from(tag.0).ok()))
}

fn meaning<'a>(part: &'a Part, line: &LineId) -> Option<&'a Meaning> {
    part.document().line(*line).map(|line| line.meaning())
}

/// Whether a line puts something somewhere as a whole: a file or a solid body.
pub(crate) fn is_whole(part: &Part, line: &LineId) -> bool {
    let drawn = meaning(part, line).and_then(Drawn::of);
    drawn.is_some_and(|drawn| drawn.placement().is_some())
}

impl Editor {
    /// Selects what was picked in a view. That is a step for undo, unless something was undone that would be lost.
    pub fn select_by_hand(&mut self, viewing: &Viewing, picked: Selection, combine: Combine) -> Result<(), Problem> {
        let part = self.shown()?;
        let mut before = if combine == Combine::Replace { Selection::default() } else { part.selection().clone() };
        // A picture behind the part is only worked on until something else is done.
        before.lines.retain(|line| !matches!(meaning(part, line), Some(Meaning::Backdrop(_))));
        if combine != Combine::Add {
            self.divide(&mut before, &picked);
        }
        let mut gone = before.common(&picked);
        if combine == Combine::Add {
            gone.lines.retain(|line| is_whole(part, line));
            gone = Selection::of_lines(gone.lines);
        }
        // No shape has only one point.
        let has_new_points = !picked.points.is_empty() && picked.points.len() + before.points.len() > 1;
        before.add(picked);
        before.remove(&gone);
        if viewing.handling.takes_neighbours && has_new_points {
            let selecting = Selecting::new(part.document(), part.file(), self.library(), &before, part.hidden());
            before = selecting.completed();
        }
        self.select_as_step(before)
    }

    /// Lets subparts that are selected as a whole be selected shape by shape, if one of their shapes was picked.
    fn divide(&self, selection: &mut Selection, picked: &Selection) {
        let Some(part) = self.part() else { return };
        let lines: BTreeSet<_> = picked.inside.iter().map(|(line, _)| *line).collect();
        let lines: BTreeSet<_> = lines.intersection(&selection.lines).copied().collect();
        let shapes = self.flattened(part, &lines);
        let shapes = shapes.iter().filter(|placed| placed.shape.kind() != ShapeKind::Vertex);
        selection.lines.retain(|line| !lines.contains(line));
        selection.inside.extend(shapes.filter_map(|placed| Some((placed.line, placed.inside?))));
    }

    /// Selects all lines of a kind, see [`Contents::kinds`](crate::Contents::kinds).
    pub fn select_kind(&mut self, name: &str) -> Result<(), Problem> {
        self.select_where(|meaning| kind_name(meaning) == name)
    }

    /// Selects all lines that use a file, see [`Contents::files`](crate::Contents::files).
    pub fn select_uses(&mut self, name: &str) -> Result<(), Problem> {
        self.select_where(|meaning| match Drawn::of(meaning) {
            Some(Drawn::Reference(reference)) => reference.name.to_lowercase() == name,
            _ => false,
        })
    }

    fn select_where(&mut self, is_wanted: impl Fn(&Meaning) -> bool) -> Result<(), Problem> {
        let lines = self.shown()?.document().lines();
        let lines = lines.filter(|line| is_wanted(line.meaning())).map(|line| line.id());
        self.select(Selection::of_lines(lines))
    }

    /// Selects something else as a step for undo, unless something was undone that would be lost.
    pub(crate) fn select_as_step(&mut self, selection: Selection) -> Result<(), Problem> {
        let part = self.part_mut()?;
        if part.history.can_redo() {
            return self.select(selection);
        }
        if *part.selection() != selection {
            part.change(part.document().clone(), selection, Step::New);
            part.follow_selection();
        }
        Ok(())
    }
}
