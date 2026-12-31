use std::collections::HashMap;
use std::sync::Arc;

use decimal::Decimal;
use mesh::crossing::triangles;
use mesh::{Matrix, Placement, Reduction, Sweep, Triangle, Vector};

use super::{Form, Setting, Solid, swept};
use crate::{Colour, Document, Line, LineId, Meaning, Shape, ShapeKind};

/// Bodies are calculated in thousandths of a unit, which is what the tolerances in files refer to.
const FINE: f64 = 1000.0;
/// The most segments of a full circle in a [`Detail::Draft`].
const DRAFT_SEGMENTS: u8 = 12;
/// All bodies that a file has at the same time may have this many surfaces.
const MOST_FACES: usize = 1_000_000;

/// Where a surface of a body comes from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Origin {
    /// Its colour.
    pub colour: Colour,
    /// The line that made the body it belonged to first.
    pub line: LineId,
}

/// How exactly bodies are calculated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detail {
    /// Fast, for following a movement: round bodies have few segments.
    Draft,
    /// As the file says.
    Full,
}

/// A body that a file shows with `0 !LPE CSG_COMPILE`.
#[derive(Clone, Debug)]
pub struct Compiled {
    /// The line that shows it.
    pub line: LineId,
    body: mesh::Solid<Origin>,
    /// Nothing if the file wants the triangles as they come from the calculation.
    reduction: Option<Reduction>,
    /// Whether the part counts corners clockwise there.
    clockwise: bool,
}

impl Compiled {
    /// Its triangles as they come from the calculation; for each is known where it comes from.
    pub fn triangles(&self) -> impl Iterator<Item = (Triangle, Origin)> {
        self.body.triangles().map(|(corners, origin)| (corners.map(rough), origin))
    }

    /// Its triangles for the part file, in the place of its line: as few as possible, unless the file doesn't want that.
    pub fn reduced(&self) -> Vec<(Triangle, Colour)> {
        let body = self.body.marked(|origin| origin.colour);
        let triangles = self.reduction.map_or_else(|| body.triangles().collect(), |limits| limits.triangles(&body));
        let written = |[a, b, c]: Triangle| if self.clockwise { [c, b, a] } else { [a, b, c] };
        triangles.into_iter().map(|(corners, colour)| (written(corners.map(rough)), colour)).collect()
    }
}

/// What the settings of a file say.
struct Accuracy {
    segments: u8,
    tolerance: f64,
    sweep: Sweep<Decimal>,
    /// How triangles are reduced is settled for the whole file, also for the lines before.
    reduction: Reduction,
    is_raw: bool,
}

impl Default for Accuracy {
    fn default() -> Self {
        let reduction = Reduction { join: 0.1, gap: 0.1, straightness: 0.9999 };
        Self { segments: 16, tolerance: 1e-3, sweep: Sweep::default(), reduction, is_raw: false }
    }
}

impl Accuracy {
    fn set(&mut self, setting: Setting) {
        match setting {
            Setting::Quality(value) => self.segments = value,
            Setting::PlaneDistance(value) => self.tolerance = value,
            Setting::Extrusion(value) => self.sweep = value,
            Setting::JoinDistance(value) => self.reduction.join = value,
            Setting::GapDistance(value) => self.reduction.gap = value,
            Setting::Straightness(value) => self.reduction.straightness = value,
            Setting::Raw => self.is_raw = true,
        }
    }
}

impl Setting {
    /// Every setting, with what counts as long as no line says something else.
    pub(super) fn usual() -> [Self; 7] {
        let Accuracy { segments, tolerance, sweep, reduction, .. } = Accuracy::default();
        [
            Self::Quality(segments),
            Self::PlaneDistance(tolerance),
            Self::GapDistance(reduction.gap),
            Self::Straightness(reduction.straightness),
            Self::JoinDistance(reduction.join),
            Self::Raw,
            Self::Extrusion(sweep),
        ]
    }
}

fn rough(point: Vector) -> Vector {
    point * (1.0 / FINE)
}

/// Calculates the solid bodies of a file from its first line to its last. Names belong to this file only; a name that
/// is used again stands for the newer body from there on. Lines with unknown names make nothing, and neither do those
/// whose bodies would be too large or too complicated.
pub fn compile(document: &Document, detail: Detail) -> Vec<Compiled> {
    let lines: Vec<_> = document.lines().collect();
    let mut bodies: HashMap<&str, mesh::Solid<Origin>> = HashMap::new();
    let mut shown = Vec::new();
    let (mut size, mut clockwise) = (0, None);
    // Where the lines begin that a body may be made of. Commands for other bodies may come before them.
    let mut behind = 0;
    let mut accuracy = Accuracy::default();
    for (at, line) in lines.iter().enumerate() {
        let solid = match line.meaning() {
            Meaning::Solid(solid) => solid,
            Meaning::Facing(facing) => {
                clockwise = facing.clockwise_after(clockwise);
                continue;
            }
            _ => continue,
        };
        let (name, body) = match &**solid {
            Solid::Setting(setting) => {
                accuracy.set(*setting);
                continue;
            }
            Solid::Body { form, name, colour, placement } => {
                let own = Origin { colour: colour.unwrap_or(Colour::MAIN), line: line.id() };
                let segments =
                    if detail == Detail::Draft { accuracy.segments.min(DRAFT_SEGMENTS) } else { accuracy.segments };
                let body = match form {
                    Form::Cuboid => mesh::Solid::cuboid(Vector([1.0; 3]), own),
                    Form::Quad => mesh::Solid::cuboid(Vector([1.0, 0.5 / FINE, 1.0]), own),
                    Form::Ellipsoid => mesh::Solid::ball(segments, own),
                    Form::RingedEllipsoid => mesh::Solid::ringed_ball(segments, own),
                    Form::Cylinder => mesh::Solid::turned(segments, Vector::AXES[2], &[[1.0, 0.0], [1.0, 1.0]], own),
                    Form::Circle => {
                        mesh::Solid::turned(segments, Vector::AXES[2], &[[1.0, 0.0], [1.0, 1.0 / FINE]], own)
                    }
                    Form::Cone => mesh::Solid::turned(segments, Vector::AXES[2], &[[0.0, 0.0], [1.0, 1.0]], own),
                    Form::Mesh | Form::Extrusion => {
                        if behind <= at {
                            let is_command = |line: &&&Arc<Line>| matches!(line.meaning(), Meaning::Solid(_));
                            behind = at + lines[at..].iter().take_while(is_command).count();
                        }
                        let shapes: Vec<_> = following(lines[behind..].iter().map(|line| line.meaning()), *form)
                            .take(MOST_FACES - size + 1)
                            .collect();
                        let surfaces = shapes.iter().filter(|shape| shape.kind().is_face()).map(|shape| {
                            let colour = if shape.colour == Colour::MAIN { own.colour } else { shape.colour };
                            let mut corners: Vec<_> = shape.points().iter().map(|point| point.real()).collect();
                            // The front of a body is outside, however the part counts corners.
                            if clockwise == Some(true) {
                                corners.reverse();
                            }
                            (corners, Origin { colour, ..own })
                        });
                        // Surfaces with four corners don't have to be flat.
                        let halves = |(corners, origin): (Vec<Vector>, Origin)| {
                            triangles(&corners).map(|half| (half.to_vec(), origin)).collect::<Vec<_>>()
                        };
                        // Lines that make no sense as paths and shapes make nothing.
                        let swept =
                            (*form == Form::Extrusion).then(|| swept(shapes.iter().copied(), &accuracy.sweep).ok());
                        let swept = swept.flatten().unwrap_or_default().faces.into_iter().map(|corners| (corners, own));
                        mesh::Solid::new(surfaces.chain(swept).flat_map(halves))
                    }
                };
                (name, body.placed(&fine(placement, FINE)))
            }
            Solid::Copy { source, name, colour, placement } => {
                let Some(body) = bodies.get(&**source) else { continue };
                let copy = body.placed(&fine(placement, 1.0));
                let copy = copy.map(|copy| {
                    copy.marked(|origin| Origin {
                        colour: if origin.colour == Colour::MAIN {
                            colour.unwrap_or(Colour::MAIN)
                        } else {
                            origin.colour
                        },
                        line: line.id(),
                    })
                });
                (name, copy)
            }
            Solid::Combine { operation, sources: [a, b], name } => {
                let (Some(a), Some(b)) = (bodies.get(&**a), bodies.get(&**b)) else { continue };
                (name, a.combined(*operation, b, accuracy.tolerance))
            }
            Solid::Compile(name) => {
                if let Some(body) = bodies.get(&**name).filter(|body| size + body.size() <= MOST_FACES) {
                    size += body.size();
                    shown.push((line.id(), body.clone(), clockwise == Some(true)));
                }
                continue;
            }
        };
        size -= bodies.remove(&**name).map_or(0, |old| old.size());
        if let Some(body) = body.filter(|body| size + body.size() <= MOST_FACES) {
            size += body.size();
            bodies.insert(name, body);
        }
    }
    let reduction = (!accuracy.is_raw).then_some(accuracy.reduction);
    shown.into_iter().map(|(line, body, clockwise)| Compiled { line, body, reduction, clockwise }).collect()
}

/// Where a body is put in the units of the calculation, if its own coordinates are so many times smaller than those.
fn fine(placement: &Placement<Decimal>, times: f64) -> Placement {
    let Placement { matrix, offset } = placement.to::<f64>();
    Placement { matrix: matrix * Matrix::scale(Vector([times; 3])), offset: offset * FINE }
}

/// The shapes that belong to a body made of these lines. Between them only lines without a meaning for the part may
/// stand.
fn following<'a>(lines: impl Iterator<Item = &'a Meaning>, form: Form) -> impl Iterator<Item = &'a Shape> {
    let shapes = lines.map_while(move |meaning| {
        let (shape, is_textured) = match meaning {
            Meaning::Shape(shape) => (shape, false),
            Meaning::Textured(inner) => match &**inner {
                Meaning::Shape(shape) => (shape, true),
                _ => return Some(None),
            },
            Meaning::Reference(_) | Meaning::Facing(_) | Meaning::InvertNext | Meaning::Backdrop(_) => return None,
            Meaning::Solid(_) => return None,
            _ => return Some(None),
        };
        match shape.kind() {
            ShapeKind::Triangle | ShapeKind::Quad => Some(Some(&**shape)),
            ShapeKind::Line if form == Form::Extrusion => Some(Some(&**shape)),
            kind => (is_textured || kind == ShapeKind::Vertex).then_some(None),
        }
    });
    shapes.flatten()
}
