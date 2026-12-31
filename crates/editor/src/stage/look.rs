//! What a view shows and how, from what the user chose.

use std::sync::Arc;

use ldraw::ShapeKind;
use mesh::{Bounds, Vector};
use viewport::{
    FaceMode, Frame, Ink, Instance, Layer, Look, Model, Pattern, Shadow, Stroke, StrokeColour, StrokeRule, StrokeStyle,
    Tag, View,
};

use super::Stage;
use crate::theme::Tone;
use crate::{Adding, Addition, Display, LineStyle, Theme, Viewing};

/// Black lines are not quite black.
const BLACK: Tone = [0.02, 0.03, 0.04];
/// What is held where the part itself is yellow, and the lines on it.
const ON_YELLOW: [Tone; 2] = [[0.118, 0.353, 0.659], [1.0, 1.0, 1.0]];
/// Quads are nearly flat below the first number of degrees, and not allowed from the second one on.
const BENDS: [f32; 2] = [1.0, 3.0];
/// How far studs are apart, and the radius of a stud.
const STUDS: f64 = 20.0;
const STUD: f64 = 6.0;
/// How far guide lines go to each side.
const GUIDE: f32 = 1000.0;
/// Lines of a grid in space to each side.
const GRID_LINES: i32 = 20;

/// Whether everything is shown as if a conditional line was added, which has to be seen by its colour.
fn shows_conditionals(display: &Display, viewing: &Viewing) -> bool {
    let is_added = viewing.adding.as_ref().is_some_and(|adding| adding.what == Addition::Shape(ShapeKind::Conditional));
    display.lines == LineStyle::Conditional || is_added
}

impl Stage {
    /// Whether some view of these tells which conditional lines were seen before.
    pub(super) fn has_memory(viewing: &Viewing) -> bool {
        viewing.eyes.iter().any(|eye| shows_conditionals(&eye.display, viewing))
    }

    /// How a view looks. `eye` is its place in [`Viewing::eyes`].
    pub fn view(&self, frame: Frame, eye: usize, viewing: &Viewing, theme: &Theme) -> View {
        let display = &viewing.eyes[eye].display;
        let is_real = display.faces == FaceMode::Real;
        let mut theme = *theme;
        if self.is_yellow {
            // What the user chose stays.
            let [mark, on_mark] = ON_YELLOW;
            for tone in [&mut theme.held, &mut theme.held_point, &mut theme.preview] {
                if *tone == Theme::LIGHT.held {
                    *tone = mark;
                    theme.on_held = on_mark;
                }
            }
        }
        let theme = &theme;
        let look = Look {
            faces: display.faces,
            lit: display.lit,
            smooth: display.smooth || is_real,
            strokes: strokes(display, viewing, theme),
            front: theme.front,
            back: theme.back,
            unknown: theme.unknown,
            held: theme.held,
            preview: theme.preview,
            lights: theme.lights,
            bends: BENDS,
            seen_from: if shows_conditionals(display, viewing) { self.seen_from.clone() } else { Vec::new() },
            backdrops: display.pictures,
            patterns: self.patterns(frame, display, theme),
            stereo: display.stereo && !is_real,
            density: 1.0,
        };
        let mut own = Model::default();
        if !is_real {
            self.guide(&mut own, frame, display, viewing, theme);
            if let Some(adding) = viewing.adding.as_ref().filter(|_| eye == viewing.active) {
                draw_adding(&mut own, adding);
            }
        }
        let own = (!own.is_empty()).then(|| Instance::plain(Arc::new(own), [0; 4], [0; 4]));
        View { frame, look, own: own.into_iter().collect() }
    }

    /// The baseplate under the part, and the grid behind it.
    fn patterns(&self, frame: Frame, display: &Display, theme: &Theme) -> Vec<Pattern> {
        let mut patterns = Vec::new();
        let colour = |[red, green, blue]: Tone, opacity| [red, green, blue, opacity];
        let away = frame.away();
        if display.floor && away[1].abs() > 0.05 {
            // Without anything on it, it shows where the origin is.
            let Bounds { low, high } = self.range.unwrap_or(Bounds { low: Vector([0.0; 3]), high: Vector([0.0; 3]) });
            let is_dark = theme.ink.iter().sum::<f32>() > 1.5;
            // The studs of the baseplate are where the part would be put onto them: its sides are between them.
            let side = |axis: usize| {
                let middle = f64::midpoint(low[axis], high[axis]);
                let start = (low[axis] / (STUDS / 2.0)).round() * (STUDS / 2.0);
                start + ((middle - start) / STUDS).round() * STUDS
            };
            let origin = Vector([side(0), high[1] + 0.02, side(2)]);
            let reach = (high[0] - low[0]).hypot(high[2] - low[2]) / 2.0;
            patterns.push(Pattern {
                origin,
                axes: [Vector::AXES[0], Vector::AXES[2]],
                step: STUDS,
                circles: STUD,
                colour: colour(theme.floor, 0.24),
                fade: Some((reach * 1.7).max(75.0)),
                shadow: (self.range.is_some() && away[1] > 0.0).then_some(Shadow {
                    range: [0, 2].map(|axis| [low[axis] - origin[axis] + 2.0, high[axis] - origin[axis] - 2.0]),
                    softness: 42_f64.sqrt(),
                    strength: if is_dark { 0.6 } else { 0.2 },
                }),
                is_before: away[1] < 0.0,
                ..Pattern::default()
            });
        }
        if display.grid && !display.space_grid {
            let [right, up, _] = frame.camera.orientation.0;
            // Lines are 8 to 80 pixels apart, whatever the size of the part.
            let step = 10_f64.powf((8.0 / frame.camera.scale).log10().ceil()) * display.grid_scale.max(0.01);
            let colour = colour(theme.grid, 0.18);
            patterns.push(Pattern { axes: [right, up], step, strong: 10, colour, ..Pattern::default() });
        }
        patterns
    }

    /// Grids through the handles, and lines along the axes on which something is moved without a pressed button.
    fn guide(&self, model: &mut Model, frame: Frame, display: &Display, viewing: &Viewing, theme: &Theme) {
        let pivot = viewing.handling.pivot(self.pivot);
        let origin = pivot.offset.drawn();
        let axes: [Vector<f32>; 3] = pivot.matrix.columns().map(|axis| axis.real().unit().unwrap_or_default().to());
        let mut draw = |axis: usize, middle: Vector<f32>, length: f32, opacity: f32| {
            let [red, green, blue] = theme.axes[axis].map(|part| (part * 255.0) as u8);
            let ends = [middle - axes[axis] * length, middle + axes[axis] * length];
            let ink = Ink::Fixed([red, green, blue, (opacity * 255.0) as u8]);
            model.draw(Layer::Guide, Stroke { ends, controls: None, ink, tag: Tag::default() });
        };
        self.guides.each().for_each(|axis| draw(axis, origin, GUIDE, 1.0));
        if display.space_grid {
            let step = 10_f64.powf((10.0 / frame.camera.scale).log10().ceil().clamp(-3.0, 1.0)) as f32;
            let length = step * GRID_LINES as f32;
            for axis in 0..3 {
                for beside in [1, 2].map(|other| axes[(axis + other) % 3]) {
                    (-GRID_LINES..=GRID_LINES)
                        .for_each(|at| draw(axis, origin + beside * (step * at as f32), length, 0.35));
                }
                draw(axis, origin, length, 1.0);
            }
        }
    }
}

/// All layers from the lowest to the highest.
fn strokes(display: &Display, viewing: &Viewing, theme: &Theme) -> Vec<StrokeStyle> {
    let fixed = |[red, green, blue]: Tone, opacity| StrokeColour::Fixed([red, green, blue, opacity]);
    let [ink, border, on_held] = [theme.ink, theme.border, theme.on_held].map(|tone| fixed(tone, 1.0));
    let [held, held_point, preview] = [theme.held, theme.held_point, theme.preview].map(|tone| fixed(tone, 1.0));
    let [control, second_control] = [theme.control, theme.control.map(|part| part / 2.0)].map(|tone| fixed(tone, 1.0));
    let memory = StrokeColour::Memory([theme.ink, theme.was_seen, theme.never_seen]);
    let colour = match (display.lines, display.faces) {
        (LineStyle::Black, _) => fixed(BLACK, 1.0),
        (_, FaceMode::RandomShapes) => StrokeColour::RandomShapes,
        (_, FaceMode::RandomInstances) => StrokeColour::RandomInstances,
        (_, FaceMode::Hidden) => ink,
        _ => StrokeColour::Own,
    };
    let (width, own) = (viewing.line_width, StrokeColour::Own);
    let covered_points = if display.covered_points { 0.5 } else { 0.0 };

    // Notes and marks are for those who work on the part.
    let is_working = display.faces != FaceMode::Real;
    let is_wireframe = display.faces == FaceMode::Hidden;
    let has_borders = is_wireframe || display.borders && is_working;
    let has_inner_borders = is_wireframe || display.inner_borders && has_borders;
    let has_lines = display.lines != LineStyle::Hidden && width > 0.0;
    let tells_seen = shows_conditionals(display, viewing);
    let has_edges = has_lines && !tells_seen;
    let has_conditionals = has_edges && display.lines != LineStyle::Edges;
    let has_controls = is_working && (display.control_points || tells_seen);
    // Whether it is shown, how wide it is, and how much of it is seen behind surfaces.
    let all = [
        (has_inner_borders, Layer::InnerBorder, 1.0, fixed(theme.border, 0.7), 0.0),
        (has_borders, Layer::Border, 1.0, border, 0.0),
        (display.logos, Layer::Logo, 1.5, fixed(theme.ink, 0.75), 0.0),
        (tells_seen, Layer::Edge, width.min(1.0), fixed(theme.ink, 0.3), 0.0),
        (tells_seen, Layer::Conditional, width.max(2.0), memory, 0.0),
        (has_conditionals, Layer::Conditional, width, colour, 0.0),
        (has_edges, Layer::Edge, width, colour, 0.0),
        (is_working && display.empty_subparts, Layer::Empty, 1.0, ink, 0.0),
        (is_working, Layer::Guide, 1.5, own, 0.0),
        (is_working && has_lines, Layer::Distance, 2.0, own, 0.0),
        (is_working && width > 0.0, Layer::Angle, 2.0, own, 0.0),
        (is_working && display.points, Layer::Point, 5.0, fixed(theme.point, 1.0), covered_points),
        (is_working, Layer::HeldControl, 3.0, control, 1.0),
        (is_working, Layer::HeldSecondControl, 3.0, second_control, 1.0),
        (is_working, Layer::HeldBorder, 5.0, on_held, 0.2),
        (is_working, Layer::HeldBorder, 3.0, held, 0.35),
        (is_working, Layer::Held, 7.0, on_held, 1.0),
        (is_working, Layer::Held, 4.0, held, 1.0),
        (is_working, Layer::Preview, 7.0, on_held, 1.0),
        (is_working, Layer::Preview, 4.0, preview, 1.0),
        (has_controls, Layer::Control, 5.0, control, 0.5),
        (is_working, Layer::HeldPoint, 10.0, on_held, 1.0),
        (is_working, Layer::HeldPoint, 7.0, held_point, 1.0),
    ];
    let shown = all.into_iter().filter(|(is_shown, ..)| *is_shown);
    let style = |(_, layer, width, colour, covered)| {
        let is_hinted = layer == Layer::Conditional && !tells_seen && display.lines != LineStyle::All;
        let rule = if is_hinted { StrokeRule::Controls } else { StrokeRule::Always };
        StrokeStyle { layer, width, colour, rule, covered, is_outline: false }
    };
    let mut styles: Vec<_> = shown.map(style).collect();
    if is_working {
        // Uses of files that are held, right below the lines that are.
        let place = styles.iter().position(|style| style.layer == Layer::HeldControl).unwrap_or(styles.len());
        let outline = [(5.0, on_held, 0.1), (3.0, held, 0.2)].into_iter().flat_map(|(width, colour, covered)| {
            [(Layer::Conditional, StrokeRule::Controls), (Layer::Edge, StrokeRule::Always)]
                .map(|(layer, rule)| StrokeStyle { layer, width, colour, rule, covered, is_outline: true })
        });
        styles.splice(place..place, outline);
    }
    styles
}

/// Draws what is there of a shape that is on its way into the part, as if the next point was pressed here.
fn draw_adding(model: &mut Model, adding: &Adding) {
    let points: Vec<Vector<f32>> = adding.points.iter().chain(&adding.next).map(|point| point.drawn()).collect();
    let Addition::Shape(kind) = adding.what else { return };
    let pairs: &[[usize; 2]] = match (kind, points.len()) {
        (ShapeKind::Vertex, _) => &[],
        (ShapeKind::Triangle, 3) => &[[0, 1], [1, 2], [2, 0]],
        (ShapeKind::Quad, 3) => &[[0, 1], [1, 2]],
        (ShapeKind::Quad, 4) => &[[0, 1], [1, 2], [2, 3], [3, 0]],
        (ShapeKind::Protractor, 3) => &[[0, 1], [0, 2]],
        (_, 2..) => &[[0, 1]],
        _ => &[],
    };
    let stroke = |ends| Stroke { ends, controls: None, ink: Ink::Edge, tag: Tag::default() };
    for pair in pairs {
        model.draw(Layer::Preview, stroke(pair.map(|at| points[at])));
    }
    if kind == ShapeKind::Conditional {
        for (layer, control) in [Layer::HeldControl, Layer::HeldSecondControl].into_iter().zip(points.iter().skip(2)) {
            model.draw(layer, stroke([points[0], *control]));
        }
    }
    points.iter().for_each(|point| model.draw(Layer::HeldPoint, stroke([*point; 2])));
}
