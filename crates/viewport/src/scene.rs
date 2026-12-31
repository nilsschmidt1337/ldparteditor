use std::sync::Arc;

use mesh::{Placement, Vector};
use serde::{Deserialize, Serialize};

use crate::{Decal, Finish, Frame, Trees};

/// Names what something belongs to, for whoever fills the Scene.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Tag(pub u64);

/// A colour, or how to get one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ink {
    /// The main colour of the [`Instance`].
    Main,
    /// The edge colour of the [`Instance`].
    Edge,
    /// Red, green, blue and opacity.
    Fixed([u8; 4]),
}

/// What is known about the front of a surface. Corners go counter-clockwise around it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// Nothing.
    Unknown,
    /// Front and back are known.
    Known {
        /// Whether the back may be left out.
        clipped: bool,
    },
}

/// Something that sets a surface apart from the others.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mark {
    /// Nothing.
    #[default]
    None,
    /// It is selected.
    Held,
    /// It would come into being.
    Preview,
}

/// A surface with three or four corners.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Face {
    /// Its corners. A triangle has the third one twice.
    pub corners: [Vector<f32>; 4],
    /// The directions of light at its corners, for looks in which round surfaces look round. Without them it is flat.
    pub normals: Option<[Vector<f32>; 4]>,
    /// How much the surface bulges at its corners, from 0 to 1, for [`FaceMode::Bulges`].
    pub bulges: [f32; 4],
    /// Its colour.
    pub ink: Ink,
    /// What it is made of, unless it has the main colour.
    pub finish: Finish,
    /// Which side is the front.
    pub side: Side,
    /// What sets it apart.
    pub mark: Mark,
    /// What it belongs to.
    pub tag: Tag,
}

impl Face {
    /// The direction its front points to; its length has no meaning.
    pub fn normal(&self) -> Vector<f32> {
        let [a, b, c, d] = self.corners;
        // The diagonals span the mean plane of a bent surface, and exactly the plane of a triangle.
        (c - a).cross(d - b) + (b - a).cross(c - a)
    }

    /// By how many degrees the directions of opposite corners differ. It is 0 if the surface is flat.
    pub fn bend(&self) -> f32 {
        let corners = self.corners.map(Vector::real);
        if corners[2] == corners[3] {
            return 0.0;
        }
        let [a, b, c, d] = [0, 1, 2, 3]
            .map(|at: usize| (corners[(at + 1) % 4] - corners[at]).cross(corners[(at + 3) % 4] - corners[at]));
        a.angle(c).max(b.angle(d)) as f32
    }
}

/// A line of even width on the screen, or a dot if both ends are the same.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    /// Its ends.
    pub ends: [Vector<f32>; 2],
    /// Two points that decide whether it is seen, see [`StrokeRule`].
    pub controls: Option<[Vector<f32>; 2]>,
    /// Its colour.
    pub ink: Ink,
    /// What it belongs to.
    pub tag: Tag,
}

/// Groups strokes that look alike and are shown or hidden together.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Layer {
    /// Borders of surfaces.
    Border,
    /// Borders of surfaces that come from other files.
    InnerBorder,
    /// Edges.
    Edge,
    /// Edges that are only seen from some directions.
    Conditional,
    /// Letters on surfaces.
    Logo,
    /// What stands for something that can't be seen.
    Empty,
    /// Lines of a grid or a guide in space.
    Guide,
    /// Lines that show how far something is apart.
    Distance,
    /// Lines that show how wide an angle is.
    Angle,
    /// Borders of what is selected.
    HeldBorder,
    /// Selected edges.
    Held,
    /// Lines that would come into being.
    Preview,
    /// Lines from a selected edge to its first control point.
    HeldControl,
    /// Lines from a selected edge to its second control point.
    HeldSecondControl,
    /// Points that only decide whether edges are seen.
    Control,
    /// Points.
    Point,
    /// Selected points.
    HeldPoint,
}

impl Layer {
    pub(crate) const COUNT: usize = Self::HeldPoint as usize + 1;
}

/// A piece of the picture that never changes. It is sent to the graphics chip once, however often it is used.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Model {
    /// Its surfaces.
    pub faces: Vec<Face>,
    /// Its lines and dots.
    pub strokes: [Vec<Stroke>; Layer::COUNT],
    /// Makes it quick to find things in it.
    pub trees: Trees,
}

impl Model {
    /// Adds a stroke to a layer.
    pub fn draw(&mut self, layer: Layer, stroke: Stroke) {
        self.strokes[layer as usize].push(stroke);
    }

    /// The strokes of a layer.
    pub fn layer(&self, layer: Layer) -> &[Stroke] {
        &self.strokes[layer as usize]
    }

    /// Whether nothing is in it.
    pub fn is_empty(&self) -> bool {
        self.faces.is_empty() && self.strokes.iter().all(Vec::is_empty)
    }
}

/// One use of a [`Model`].
#[derive(Clone, Debug, PartialEq)]
pub struct Instance {
    /// What is drawn.
    pub model: Arc<Model>,
    /// Where.
    pub placement: Placement<f32>,
    /// The colour of surfaces that leave it open.
    pub main: [u8; 4],
    /// The colour of edges that leave it open.
    pub edge: [u8; 4],
    /// Whether a mirror or an inversion turned the front inside, so that corners go around it the other way.
    pub inverted: bool,
    /// Whether backs may be left out here at all.
    pub clipped: bool,
    /// What sets all its surfaces apart.
    pub mark: Mark,
    /// What it belongs to. Without one, the tags inside count.
    pub tag: Option<Tag>,
    /// What comes on top of the tags inside, so that they differ from those of other models under the same tag.
    pub first: u64,
    /// What the surfaces with the main colour are made of.
    pub finish: Finish,
    /// The picture on it, and where that is, from the coordinates of the model to those of the picture.
    pub decal: Option<(Arc<Decal>, Placement<f32>)>,
    /// When it is seen.
    pub occasion: Occasion,
}

/// When an [`Instance`] is seen.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Occasion {
    /// Always.
    #[default]
    Always,
    /// In [`FaceMode::Real`] only.
    Real,
    /// In all modes but [`FaceMode::Real`].
    Working,
    /// In looks with [`Look::backdrops`], but not in [`FaceMode::Real`]. With a direction of length 1, only by who
    /// looks exactly that way.
    Backdrop(Option<Vector<f32>>),
}

impl Instance {
    /// The colour of an ink here.
    pub const fn colour(&self, ink: Ink) -> [u8; 4] {
        match ink {
            Ink::Main => self.main,
            Ink::Edge => self.edge,
            Ink::Fixed(colour) => colour,
        }
    }

    /// A model where it is, with everything as it says itself.
    pub fn plain(model: Arc<Model>, main: [u8; 4], edge: [u8; 4]) -> Self {
        let placement = Placement::IDENTITY;
        Self {
            model,
            placement,
            main,
            edge,
            inverted: false,
            clipped: true,
            mark: Mark::None,
            tag: None,
            first: 0,
            finish: Finish::Plain,
            decal: None,
            occasion: Occasion::Always,
        }
    }
}

/// Everything there is to see.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    /// What is drawn, in any order.
    pub instances: Vec<Instance>,
}

/// How surfaces are coloured.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FaceMode {
    /// In their own colour, seen from both sides.
    #[default]
    Own,
    /// Each in a random colour that belongs to its tag.
    RandomShapes,
    /// Each in a random colour that belongs to the tag of its instance, if that has one.
    RandomInstances,
    /// The front in one colour, the back in another, except where backs may not be left out.
    Sides,
    /// Their own colour, and the back in a warning colour, with the same exception.
    MarkedBack,
    /// Only fronts are seen.
    FrontOnly,
    /// From blue over green to red, the more a surface with four corners is bent.
    Flatness,
    /// From blue over green to red, by [`Face::bulges`].
    Bulges,
    /// With pictures and materials, and without marks.
    Real,
    /// Not at all.
    Hidden,
}

/// When a stroke with controls is seen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StrokeRule {
    /// Always.
    #[default]
    Always,
    /// Only while both controls are on the same side of it.
    Controls,
}

/// The colour of the strokes of a layer.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum StrokeColour {
    /// Their own.
    #[default]
    Own,
    /// This one.
    Fixed([f32; 4]),
    /// The random colour of the shape they belong to, as in [`FaceMode::RandomShapes`].
    RandomShapes,
    /// The random colour of the instance they belong to, as in [`FaceMode::RandomInstances`].
    RandomInstances,
    /// By their controls: one for those that are seen from here, one for those that would be seen from one of the
    /// directions in [`Look::seen_from`], and one for the others.
    Memory([[f32; 3]; 3]),
}

/// How the strokes of a layer look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StrokeStyle {
    /// Which strokes.
    pub layer: Layer,
    /// The width in pixels. They get thinner where they would cover too much of the picture.
    pub width: f32,
    /// Their colour.
    pub colour: StrokeColour,
    /// When they are seen.
    pub rule: StrokeRule,
    /// How much is left of them behind surfaces, from 0 for nothing to 1 for all.
    pub covered: f32,
    /// Whether it draws strokes once more, but only those of [`Mark::Held`] uses, as their outline.
    pub is_outline: bool,
}

/// Something flat and endless with a pattern, like the ground or a grid.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pattern {
    /// A point of it, where lines cross.
    pub origin: Vector<f64>,
    /// The two directions in which its lines run. They have length 1 and are at right angles.
    pub axes: [Vector<f64>; 2],
    /// How far its lines are apart.
    pub step: f64,
    /// Every line of this number is twice as wide. 0 is none.
    pub strong: u32,
    /// The radius of the circles between the lines. 0 is none.
    pub circles: f64,
    /// The colour of its lines and circles.
    pub colour: [f32; 4],
    /// The distance from the origin where it has faded away, if it does.
    pub fade: Option<f64>,
    /// The shadow on it.
    pub shadow: Option<Shadow>,
    /// Whether it is before everything else or behind it.
    pub is_before: bool,
}

/// The shadow of a box on a [`Pattern`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    /// The lowest and the highest place in the directions of the pattern, seen from its origin.
    pub range: [[f64; 2]; 2],
    /// How far it reaches beyond them.
    pub softness: f64,
    /// How dark it is.
    pub strength: f32,
}

/// How a view looks.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    /// How surfaces are coloured.
    pub faces: FaceMode,
    /// Whether light falls on them.
    pub lit: bool,
    /// Whether [`Face::normals`] count.
    pub smooth: bool,
    /// The layers to draw, from the lowest to the highest. A layer may come twice, for an outline.
    pub strokes: Vec<StrokeStyle>,
    /// The colour of fronts, for [`FaceMode::Sides`].
    pub front: [f32; 3],
    /// The colour of backs.
    pub back: [f32; 3],
    /// The colour of surfaces whose front is not known, where that matters.
    pub unknown: [f32; 3],
    /// The tint of what is selected.
    pub held: [f32; 3],
    /// The colour of what would come into being.
    pub preview: [f32; 3],
    /// The colours of the light: from above, from the side, and where something shines.
    pub lights: [[f32; 3]; 3],
    /// From how many degrees on [`FaceMode::Flatness`] warns, and from how many on it is an error.
    pub bends: [f32; 2],
    /// Directions for [`StrokeColour::Memory`]. No more than [`Look::MEMORY`] of them count.
    pub seen_from: Vec<Vector<f32>>,
    /// Whether pictures behind everything are seen, see [`Occasion::Backdrop`].
    pub backdrops: bool,
    /// What lies behind or before everything.
    pub patterns: Vec<Pattern>,
    /// Whether it is for glasses in red and cyan.
    pub stereo: bool,
    /// How many pixels of the picture a width of 1 takes. Screens with small pixels need more than 1.
    pub density: f32,
}

impl Look {
    /// The most directions that can be remembered.
    pub const MEMORY: usize = 96;

    /// How the strokes of a layer look, if they are shown at all.
    pub fn style_of(&self, layer: Layer) -> Option<&StrokeStyle> {
        self.strokes.iter().find(|style| style.layer == layer && !style.is_outline)
    }
}

/// One picture: from where, and how it looks.
#[derive(Clone, Debug, PartialEq)]
pub struct View {
    /// Camera and place on the screen.
    pub frame: Frame,
    /// Colours, layers and light.
    pub look: Look,
    /// What only this view shows, besides its scene. It can't be pointed at.
    pub own: Vec<Instance>,
}

impl View {
    /// Whether an instance is seen here.
    pub fn shows(&self, instance: &Instance) -> bool {
        let is_real = self.look.faces == FaceMode::Real;
        match instance.occasion {
            Occasion::Always => true,
            Occasion::Real => is_real,
            Occasion::Working => !is_real,
            Occasion::Backdrop(direction) => {
                let faces = |to: Vector<f32>| (to.real() - self.frame.away()).0.iter().all(|part| part.abs() < 0.001);
                !is_real && self.look.backdrops && direction.is_none_or(faces)
            }
        }
    }
}
