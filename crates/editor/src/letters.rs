//! Letters, numbers and flat lines over a view that tell about the part: distances, angles, axes, rulers.

use std::collections::BTreeSet;

use decimal::Decimal;
use ldraw::{Layer, LineId, Meaning, Point, ShapeKind};
use mesh::Vector;
use viewport::{Area, FaceMode, Frame, Viewpoint};

use crate::{Display, Editor, Form, LineStyle, Role, Sketch, Unit, Viewing};

/// How far lines of words are apart, in pixels.
const LINE_HEIGHT: f64 = 15.0;
/// How wide a digit is.
const DIGIT: f64 = 6.0;
/// How long the small axes are, and how far their origin is from the borders.
const AXIS: f64 = 34.0;
const CORNER: f64 = 54.0;
/// How far the cross at the pointer reaches.
const CROSS: f64 = 50.0;
/// How wide a ruler is.
const RULER: f64 = 16.0;

impl Display {
    /// How wide the strips at the upper and the left border are that rulers take, in pixels.
    pub const fn border(&self) -> f64 {
        if self.rulers { RULER } else { 0.0 }
    }
}

impl Viewing {
    /// What lies over a view besides the handles. `pointer` is where the pointer is in it.
    pub fn letters(&self, editor: &Editor, eye: usize, frame: Frame, pointer: Option<[f64; 2]>) -> Vec<Sketch> {
        let mut sketches = Vec::new();
        let display = &self.eyes[eye].display;
        let Some(part) = self.eyes[eye].part.and_then(|part| editor.get(part)) else { return sketches };
        let is_active = editor.part().is_some_and(|active| active.id() == part.id());
        if self.eyes.len() > 1 && is_active {
            let is_fixed = part.file().is_some_and(|file| matches!(file.layer, Layer::Official | Layer::Unofficial));
            let role = match eye == self.active {
                _ if is_fixed => Role::Ink,
                true => Role::Held,
                false => Role::Quiet,
            };
            let Area { width, height, .. } = frame.area;
            let corners =
                [[1.0, 1.0], [width - 1.0, 1.0], [width - 1.0, height - 1.0], [1.0, height - 1.0], [1.0, 1.0]];
            sketches.push(Sketch::line(corners.to_vec(), 2.0, role));
        }
        if display.origin {
            let [x, y] = frame.place(Vector::ZERO);
            sketches.push(Sketch::line(vec![[0.0, y], [frame.area.width, y]], 1.5, Role::Quiet));
            sketches.push(Sketch::line(vec![[x, 0.0], [x, frame.area.height]], 1.5, Role::Quiet));
        }
        if display.faces != FaceMode::Real && self.line_width > 0.0 {
            let hidden = |line| part.hidden().lines.contains(&line);
            let axes = self.handling.pivot(editor.pivot_of(part)).matrix.columns();
            let tried = part.answer().map(|answer| &answer.changed).into_iter().flatten();
            let lines: BTreeSet<LineId> = part.contents().measures.iter().chain(tried).copied().collect();
            for line in lines.into_iter().filter(|line| !hidden(*line)) {
                let Some(Meaning::Shape(shape)) = part.shown().line(line).map(|line| line.meaning()) else { continue };
                match (shape.kind(), shape.points()) {
                    (ShapeKind::Distance, [a, b]) if display.lines != LineStyle::Hidden => {
                        sketches.extend(distance(frame, [*a, *b], axes));
                    }
                    (ShapeKind::Protractor, [a, b, c]) => sketches.extend(angle(frame, [*a, *b, *c])),
                    _ => {}
                }
            }
        }
        if display.axes {
            let Area { width, height, .. } = frame.area;
            let middle =
                if display.axes_in_middle { [width / 2.0, height / 2.0] } else { [width - CORNER, height - CORNER] };
            let is_shown = |sketch: &Sketch| display.axis_letters || !matches!(sketch.form, Form::Words { .. });
            sketches.extend(small_axes(frame, middle).into_iter().filter(is_shown));
        }
        if display.rulers {
            sketches.extend(rulers(frame, self.unit, pointer));
        }
        if let (Some([x, y]), true) = (pointer, self.adding.is_some()) {
            sketches.push(Sketch::line(vec![[x - CROSS, y], [x + CROSS, y]], 2.0, Role::Axis(0)));
            sketches.push(Sketch::line(vec![[x, y - CROSS], [x, y + CROSS]], 2.0, Role::Axis(2)));
        }
        sketches
    }
}

/// A number with a fixed count of digits behind the point and a comma before every three digits.
fn grouped(value: Decimal, places: usize) -> String {
    let number = format!("{:.places$}", value.abs().round_places(places as i32).to_f64());
    let (whole, part) = number.split_once('.').unwrap_or((&number, ""));
    let digits: Vec<&str> =
        whole.as_bytes().rchunks(3).rev().filter_map(|digits| str::from_utf8(digits).ok()).collect();
    let is_negative = value.is_negative() && number.bytes().any(|digit| (b'1'..=b'9').contains(&digit));
    format!("{}{}.{part}", if is_negative { "-" } else { "" }, digits.join(","))
}

/// How far two points are apart, in all units and along the axes that count.
fn distance(frame: Frame, [a, b]: [Point; 2], axes: [Point; 3]) -> Vec<Sketch> {
    let [x, y] = frame.place(a.real().toward(b.real(), 0.5));
    let way = b - a;
    let length = way.length();
    let along = axes.map(|axis| axis.dot(way));
    let factor = |unit: Unit| Decimal::from_f64(unit.per_ldu());
    let rows = [
        (0, "D", length),
        (1, "Dmm", length * factor(Unit::Millimetres)),
        (2, "Dst", length * factor(Unit::Studs)),
        (4, "dX", along[0]),
        (5, "dY", along[1]),
        (6, "dZ", along[2]),
    ];
    let row = |(at, name, value): (i32, &str, Decimal)| {
        Sketch::words([x, y + f64::from(at) * LINE_HEIGHT], format!("{name} {}", grouped(value, 4)), Role::Ink)
    };
    let [x, y] = frame.place(a.real());
    std::iter::once(Sketch::words([x, y], "*", Role::Ink)).chain(rows.map(row)).collect()
}

/// How wide the angle at the first point is.
fn angle(frame: Frame, [middle, first, second]: [Point; 3]) -> Option<Sketch> {
    let [first, second] = [first, second].map(|point| (point - middle).real());
    let angle = Decimal::from_f64(first.angle(second));
    let [x, y] = frame.place(middle.real());
    let can_tell = first != Vector::ZERO && second != Vector::ZERO;
    can_tell.then(|| Sketch::words([x, y], format!("{}°", grouped(angle, 4)), Role::Ink))
}

/// The directions of the part.
fn small_axes(frame: Frame, [x, y]: [f64; 2]) -> Vec<Sketch> {
    let shown = |axis: usize| {
        let [right, up, away] = frame.camera.orientation.transposed()[axis].0;
        (axis, [right, -up], away)
    };
    let mut axes = [0, 1, 2].map(shown);
    // The one that points at the viewer comes last.
    axes.sort_by(|a, b| b.2.total_cmp(&a.2));
    let sketches = axes.into_iter().flat_map(|(axis, [right, down], _)| {
        let at = |part: f64| [x + right * AXIS * part, y + down * AXIS * part];
        let length = right.hypot(down);
        let arrow = (length > 0.18).then(|| {
            let (across, along) = ([-down / length * 4.0, right / length * 4.0], at(1.0 - 0.25 / length));
            let side = |sign: f64| [along[0] + across[0] * sign, along[1] + across[1] * sign];
            let head = Sketch::area([at(1.0), side(1.0), side(-1.0)], Role::Axis(axis));
            let letter = at(1.0 + 0.3 / length.max(0.4));
            [
                Sketch::line(vec![[x, y], along], 2.0, Role::Axis(axis)),
                head,
                Sketch::words(letter, ["X", "Y", "Z"][axis], Role::Axis(axis)),
            ]
        });
        arrow.into_iter().flatten()
    });
    sketches.collect()
}

/// Scales at the upper and the left border. They only have numbers where the view looks along an axis of the part.
fn rulers(frame: Frame, unit: Unit, pointer: Option<[f64; 2]>) -> Vec<Sketch> {
    let Area { width, height, .. } = frame.area;
    let mut sketches = Vec::new();
    let is_straight = Viewpoint::of(&frame.camera).is_some_and(|viewpoint| !viewpoint.is_corner());
    if is_straight {
        sketches.push(Sketch::words([RULER, RULER / 2.0], unit.name(), Role::Quiet));
        for (is_level, length) in [(true, width), (false, height)] {
            let at = |along: f64, beside: f64| if is_level { [along, beside] } else { [beside, along] };
            let way = frame.camera.orientation[usize::from(!is_level)];
            // Which axis it measures, and which way that goes on the screen.
            let axis = (0..3).max_by(|a, b| way[*a].abs().total_cmp(&way[*b].abs())).unwrap_or(0);
            let sign = way[axis].signum() * if is_level { 1.0 } else { -1.0 };
            let [x, y] = frame.place(Vector::ZERO);
            let zero = if is_level { x } else { y };
            let pixels = frame.camera.scale / unit.per_ldu();
            // Between 5 and 50 pixels, which stand for 1 or 5 and some zeros.
            let normal = pixels / 10_f64.powf(pixels.log10().floor()) * 10.0;
            let step = if normal > 10.0 { normal / 2.0 } else { normal };
            let value = |number: f64| number * step / pixels * sign;
            let numbers = ((-zero / step).ceil() as i64)..=(((length - zero) / step).floor() as i64);
            // One line with a tooth for each step.
            let mut teeth = vec![at(0.0, RULER)];
            for number in numbers {
                let place = zero + number as f64 * step;
                if place < RULER + 4.0 {
                    continue;
                }
                let depth = match number {
                    0 => 0.0,
                    _ if number % 10 == 0 => 5.0,
                    _ if number % 2 == 0 => 10.0,
                    _ => 13.0,
                };
                teeth.extend([at(place, RULER), at(place, depth), at(place, RULER)]);
                if number % 10 == 0 {
                    let text = grouped(Decimal::from_f64(value(number as f64)), 2);
                    let half = text.len() as f64 * DIGIT / 2.0;
                    let place = if is_level { [place + half + 4.0, 6.0] } else { [RULER + half + 4.0, place] };
                    sketches.push(Sketch::words(place, text, Role::Quiet));
                }
            }
            teeth.push(at(length, RULER));
            sketches.push(Sketch::line(teeth, 1.0, Role::Quiet));
        }
    }
    if let Some([x, y]) = pointer {
        for (along, is_level) in [(x, true), (y, false)] {
            let at = |along: f64, beside: f64| if is_level { [along, beside] } else { [beside, along] };
            let corners = [at(along - 5.0, 10.0), at(along, RULER), at(along + 5.0, 10.0)];
            sketches.push(Sketch::area(corners, Role::Ink));
        }
    }
    sketches
}
