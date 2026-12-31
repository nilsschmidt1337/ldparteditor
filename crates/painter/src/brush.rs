use std::collections::{BTreeMap, HashSet};

use ldraw::{Colour, Finish, Palette, Shape, ShapeKind};
use mesh::{Folds, Vector, VertexKey};
use viewport::{Face, Grain, Ink, Layer, Mark, Model, Stroke, Tag};

/// Stands for colours that don't exist.
pub const UNKNOWN: [u8; 4] = [255, 0, 255, 255];

/// What the lines before a shape and the user say about it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Manner {
    pub clockwise: Option<bool>,
    pub clipped: bool,
    pub mark: Mark,
}

/// The colours in which something is drawn.
#[derive(Clone, Copy)]
pub struct Tones<'a> {
    pub palette: &'a Palette,
    /// Whether everything is dark and can be seen through.
    pub is_dim: bool,
}

impl Tones<'_> {
    fn dimmed(self, [red, green, blue, opacity]: [u8; 4]) -> [u8; 4] {
        if self.is_dim { [red / 3, green / 3, blue / 3, (opacity / 3).max(64)] } else { [red, green, blue, opacity] }
    }

    fn surface(self, colour: Colour) -> [u8; 4] {
        self.dimmed(self.palette.surface(colour).unwrap_or(UNKNOWN))
    }

    /// The surface and the edge colour of parts with this main colour.
    pub fn of(self, main: Colour) -> [[u8; 4]; 2] {
        let [red, green, blue] = self.palette.edge(main);
        [self.surface(main), self.dimmed([red, green, blue, 255])]
    }

    /// What surfaces of this colour are made of.
    pub fn finish(self, colour: Colour) -> viewport::Finish {
        let Colour::Code(code) = colour else { return viewport::Finish::Plain };
        let grain =
            |ldraw::Grain { colour, fraction, smallest, largest }| Grain { colour, fraction, smallest, largest };
        match self.palette.get(code).map(|paint| paint.finish).unwrap_or_default() {
            Finish::Plastic => viewport::Finish::Plain,
            Finish::Chrome => viewport::Finish::Chrome,
            Finish::Pearlescent => viewport::Finish::Pearl,
            Finish::Rubber => viewport::Finish::Rubber,
            Finish::MatteMetallic => viewport::Finish::Matte,
            Finish::Metal => viewport::Finish::Metal,
            Finish::Glitter(with) => viewport::Finish::Glitter(grain(with)),
            Finish::Speckle(with) => viewport::Finish::Speckle(grain(with)),
        }
    }
}

/// Adds shapes to a model.
pub struct Brush<'a> {
    tones: Tones<'a>,
    folds: &'a Folds,
    /// The layer for the borders of surfaces, if they are needed.
    borders: Option<Layer>,
    points: HashSet<VertexKey>,
    controls: Vec<(Vector<f32>, Tag)>,
    model: Model,
}

impl<'a> Brush<'a> {
    pub fn new(tones: Tones<'a>, folds: &'a Folds, borders: Option<Layer>) -> Self {
        Self { tones, folds, borders, points: HashSet::new(), controls: Vec::new(), model: Model::default() }
    }

    /// What was drawn, and all points that belong to it.
    pub fn done(mut self) -> (Model, HashSet<VertexKey>) {
        for (point, tag) in std::mem::take(&mut self.controls) {
            if self.points.insert(VertexKey::from_floats(point)) {
                self.model.draw(Layer::Control, dot(point, tag));
            }
        }
        (self.model, self.points)
    }

    pub fn shape(&mut self, shape: &Shape, manner: Manner, tag: Tag) {
        self.outline(shape, manner, tag);
        self.dots(shape, tag);
    }

    /// The points of a shape, which can be taken and are often shared with others.
    pub fn dots(&mut self, shape: &Shape, tag: Tag) {
        if shape.kind() == ShapeKind::Conditional {
            self.controls.extend(shape.points()[2..].iter().map(|control| (control.drawn(), tag)));
        }
        for point in shape.ends() {
            if self.points.insert(VertexKey::new(*point)) {
                self.model.draw(Layer::Point, dot(point.drawn(), tag));
            }
        }
    }

    /// A shape without its points.
    pub fn outline(&mut self, shape: &Shape, manner: Manner, tag: Tag) {
        let at = |at: usize| shape.points()[at].drawn();
        let ink = self.ink(shape.colour);
        let stroke = |controls| Stroke { ends: [at(0), at(1)], controls, ink, tag };
        match shape.kind() {
            ShapeKind::Line => self.edge(Layer::Edge, manner.mark, stroke(None)),
            ShapeKind::Distance => self.edge(Layer::Distance, manner.mark, stroke(None)),
            ShapeKind::Conditional => self.edge(Layer::Conditional, manner.mark, stroke(Some([at(2), at(3)]))),
            ShapeKind::Triangle => self.surface([at(0), at(1), at(2), at(2)], manner, shape.colour, tag),
            ShapeKind::Quad => self.surface([at(0), at(1), at(2), at(3)], manner, shape.colour, tag),
            ShapeKind::Protractor => self.angle([at(0), at(1), at(2)], manner.mark, ink, tag),
            ShapeKind::Vertex => {}
        }
    }

    /// The triangles of a solid body, which go around its outside. They have no points that could be taken.
    pub fn body<'t>(&mut self, body: impl Iterator<Item = &'t (Colour, [Vector<f32>; 3])>, mark: Mark, tag: Tag) {
        let manner = Manner { clockwise: Some(false), clipped: true, mark };
        let first = self.model.faces.len();
        for (colour, [a, b, c]) in body {
            self.face([*a, *b, *c, *c], manner, *colour, tag);
        }
        if mark != Mark::None {
            let rim = rim(&self.model.faces[first..], tag);
            rim.for_each(|side| self.model.draw(Layer::HeldBorder, side));
        }
    }

    /// A surface of the part, with its outline if it is marked.
    fn surface(&mut self, corners: [Vector<f32>; 4], manner: Manner, colour: Colour, tag: Tag) {
        let face = self.face(corners, manner, colour, tag);
        if manner.mark != Mark::None {
            border(&mut self.model, Layer::HeldBorder, &face);
        }
    }

    /// Both sides of an angle, the first one in a grey that differs from its colour, and an arc between them.
    fn angle(&mut self, [middle, first, second]: [Vector<f32>; 3], mark: Mark, ink: Ink, tag: Tag) {
        const ARC: [[f32; 2]; 5] = [[0.2, 0.0], [0.168, 0.072], [0.125, 0.125], [0.072, 0.168], [0.0, 0.2]];
        let grey = match ink {
            Ink::Fixed([red, green, blue, opacity]) => {
                let mean = [red, green, blue].map(u16::from).iter().sum::<u16>() / 3;
                let [grey, _] = (mean + 128).to_le_bytes();
                Ink::Fixed([grey, grey, grey, opacity])
            }
            _ => Ink::Fixed([128, 128, 128, 255]),
        };
        let mut side = |ends, ink| self.edge(Layer::Angle, mark, Stroke { ends, controls: None, ink, tag });
        side([middle, first], grey);
        side([middle, second], ink);
        let arc = ARC.map(|[a, b]| middle + (first - middle) * a + (second - middle) * b);
        arc.windows(2).for_each(|ends| side([ends[0], ends[1]], ink));
    }

    fn edge(&mut self, layer: Layer, mark: Mark, stroke: Stroke) {
        self.model.draw(layer, stroke);
        match marked(mark) {
            Some(Layer::Held) => hold(&mut self.model, stroke),
            layer => layer.into_iter().for_each(|layer| self.model.draw(layer, stroke)),
        }
    }

    fn face(&mut self, corners: [Vector<f32>; 4], manner: Manner, colour: Colour, tag: Tag) -> Face {
        let side =
            manner.clockwise.map_or(viewport::Side::Unknown, |_| viewport::Side::Known { clipped: manner.clipped });
        let corners = if manner.clockwise == Some(true) { turned(corners) } else { corners };
        let (ink, finish) = (self.ink(colour), self.tones.finish(colour));
        let face = Face { corners, normals: None, bulges: [0.0; 4], ink, finish, side, mark: manner.mark, tag };
        let count = if corners[2] == corners[3] { 3 } else { 4 };
        let normals = self.folds.normals(&corners[..count], face.normal());
        self.model.faces.push(Face { normals, ..face });
        if let Some(layer) = self.borders {
            border(&mut self.model, layer, &face);
        }
        face
    }

    fn ink(&self, colour: Colour) -> Ink {
        match colour {
            Colour::MAIN => Ink::Main,
            Colour::EDGE => Ink::Edge,
            _ => Ink::Fixed(self.tones.surface(colour)),
        }
    }
}

/// Where edges with this mark are drawn once more.
pub const fn marked(mark: Mark) -> Option<Layer> {
    match mark {
        Mark::None => None,
        Mark::Held => Some(Layer::Held),
        Mark::Preview => Some(Layer::Preview),
    }
}

/// Draws an edge as a selected one, with lines to its control points.
pub fn hold(model: &mut Model, stroke: Stroke) {
    model.draw(Layer::Held, stroke);
    for (layer, control) in
        [Layer::HeldControl, Layer::HeldSecondControl].into_iter().zip(stroke.controls.into_iter().flatten())
    {
        model.draw(layer, line([stroke.ends[0], control], stroke.tag));
    }
}

/// Draws around a surface.
pub fn border(model: &mut Model, layer: Layer, face: &Face) {
    sides(face).for_each(|ends| model.draw(layer, line(ends, face.tag)));
}

/// The sides of a surface. A triangle has its last corner twice.
fn sides(face: &Face) -> impl Iterator<Item = [Vector<f32>; 2]> + use<> {
    let [a, b, c, d] = face.corners;
    [[a, b], [b, c], [c, d], [d, a]].into_iter().filter(|[from, to]| from != to)
}

/// The outline of surfaces as one body, without the sides where they go on in the same plane.
pub fn rim(faces: &[Face], tag: Tag) -> impl Iterator<Item = Stroke> + use<> {
    /// Between surfaces whose directions have at least this cosine there is no edge.
    const FLAT: f32 = 0.9;
    struct Side {
        ends: [Vector<f32>; 2],
        /// The direction of the first surface there.
        normal: Vector<f32>,
        is_edge: bool,
    }
    let mut known: BTreeMap<[VertexKey; 2], Side> = BTreeMap::new();
    for face in faces {
        let normal = face.normal().unit().unwrap_or_default();
        for ends in sides(face) {
            let mut names = ends.map(VertexKey::from_floats);
            names.sort_unstable();
            let side = known.entry(names);
            side.and_modify(|side| side.is_edge = normal.dot(side.normal).abs() < FLAT).or_insert(Side {
                ends,
                normal,
                is_edge: true,
            });
        }
    }
    known.into_values().filter(|side| side.is_edge).map(move |side| line(side.ends, tag))
}

/// The same corners the other way around, with the same first one. A triangle still has its last one twice.
pub fn turned<T: Copy + PartialEq>([a, b, c, d]: [T; 4]) -> [T; 4] {
    if c == d { [a, c, b, b] } else { [a, d, c, b] }
}

pub const fn line(ends: [Vector<f32>; 2], tag: Tag) -> Stroke {
    Stroke { ends, controls: None, ink: Ink::Edge, tag }
}

pub const fn dot(point: Vector<f32>, tag: Tag) -> Stroke {
    line([point; 2], tag)
}
