use decimal::Decimal;
use ldraw::{Meaning, Point, ShapeKind};
use tools::{counted, keyed};
use viewport::Frame;

use crate::contents::kind_name;
use crate::{Addition, Aim, Editor, Part, Unit, Viewing};

/// What a line below the views tells: where the pointer is, and what else is worth to know right now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    /// The place under the pointer where something new would go, in the chosen unit.
    pub place: Option<[String; 3]>,
    /// What is news when it changes, the most important first.
    pub notes: Vec<String>,
    /// How large the part is seen.
    pub zoom: Option<String>,
    /// How something goes on that was begun.
    pub guide: Vec<String>,
    /// How long the line is that is being added.
    pub length: Option<String>,
}

/// Steps below this are so small that numbers must not be tidied up.
const TINY: Decimal = Decimal::new(1, 3);

impl Status {
    /// The status for the view under the pointer, or for the one that was used last. `pointer` is measured in it, and
    /// `selected` is what [`Part::selected`] tells.
    pub fn new(
        editor: &Editor,
        viewing: &Viewing,
        selected: Option<String>,
        frame: Option<&Frame>,
        pointer: Option<[f64; 2]>,
    ) -> Self {
        let mut notes = Vec::new();
        let measuring = "Draw or select a line on the picture whose real length you know";
        let measuring = viewing.measuring.map(|_| measuring.to_owned());
        let guide = [measuring, putting(viewing), adding_keys(viewing)].into_iter().flatten().collect();
        notes.extend(selected);
        if let Some((part, frame)) = editor.part().zip(frame) {
            notes.extend(selected_points(part, frame, viewing.unit));
        }
        if viewing.handling.takes_neighbours && editor.part().is_some_and(|part| !part.selection().is_empty()) {
            notes.push("Neighbours move too".to_owned());
        }
        notes.extend(filter(viewing).map(str::to_owned));
        if viewing.snap.steps().shift < TINY {
            notes.push("Steps below .001: numbers are not tidied up".to_owned());
        }
        // Where the next point goes can be a point that is there, or on a surface.
        let next = viewing.adding.as_ref().and_then(|adding| adding.next);
        let place = frame.zip(pointer).map(|(frame, [x, y])| {
            let place = next.unwrap_or_else(|| viewing.snap.place(frame.unproject(x, y)));
            place.0.map(|value| length(value, viewing.unit, 4))
        });
        Self {
            place,
            notes,
            zoom: frame.map(|frame| percent(frame.camera.scale / 10.0)),
            guide,
            length: length_added(viewing),
        }
    }
}

/// A length in a unit.
fn length(value: Decimal, unit: Unit, places: i32) -> String {
    rounded(value.to_f64() * unit.per_ldu(), places)
}

/// A share with two places, or two digits if it is so small that these would be zeros.
fn percent(value: f64) -> String {
    let zeros = -value.log10().floor();
    format!("{} %", rounded(value, if zeros.is_finite() { (zeros as i32 + 1).max(2) } else { 2 }))
}

fn rounded(value: f64, places: i32) -> String {
    Decimal::from_f64(value).round_places(places).stripped().to_string()
}

/// What is selected, by kind. A single subpart comes with its name.
pub(crate) fn selected(part: &Part) -> Option<String> {
    let selection = part.selection();
    let mut names: Vec<(&str, usize)> = Vec::new();
    let mut file = None;
    // A line that is only a point comes with that point.
    let lines = selection.lines.iter().filter_map(|id| part.document().line(*id)?.meaning().shape());
    let alone =
        keyed(lines.filter(|shape| shape.kind() == ShapeKind::Vertex).flat_map(|shape| shape.points()).copied());
    let points = selection.points.keys().filter(|point| !alone.contains_key(point)).count();
    if points > 0 {
        names.push(("Point", points));
    }
    for line in selection.lines.iter().filter_map(|id| part.document().line(*id)) {
        if let Meaning::Reference(reference) = line.meaning() {
            file = Some(&reference.name);
        }
        let name = kind_name(line.meaning());
        match names.iter_mut().find(|(other, _)| *other == name) {
            Some((_, number)) => *number += 1,
            None => names.push((name, 1)),
        }
    }
    if !selection.inside.is_empty() {
        names.push(("shape in subpart", selection.inside.len()));
    }
    let words = names.into_iter().map(|(name, number)| match (name, number, file) {
        ("Subpart", 1, Some(file)) => file.clone(),
        ("shape in subpart", ..) => counted(number, "shape in a subpart", "shapes in subparts"),
        _ => counted(number, &name.to_lowercase(), &format!("{}s", name.to_lowercase())),
    });
    let words = words.collect::<Vec<_>>().join(", ");
    (!words.is_empty()).then_some(words)
}

/// Up to four selected points as they are on the screen, from top to bottom. The more there are, the fewer places.
fn selected_points(part: &Part, frame: &Frame, unit: Unit) -> Option<String> {
    let points = &part.selection().points;
    let places = match points.len() {
        1 => 4,
        2 => 2,
        3 => 1,
        4 => 0,
        _ => return None,
    };
    let mut points: Vec<_> = points.values().map(|point| (frame.project(point.real()), *point)).collect();
    points.sort_by(|(a, _), (b, _)| a[1].total_cmp(&b[1]).then(a[0].total_cmp(&b[0])));
    let written = |(_, point): (_, Point)| {
        let numbers = point.0.map(|value| length(value, unit, places));
        format!("({})", numbers.join("; "))
    };
    Some(points.into_iter().map(written).collect::<Vec<_>>().join(" "))
}

/// What the selection leaves out, if somebody could wonder why.
const fn filter(viewing: &Viewing) -> Option<&'static str> {
    let kinds = viewing.kinds;
    match (viewing.aim, kinds.triangles, kinds.quads, kinds.lines, kinds.conditionals) {
        (Aim::Faces, true, false, ..) => Some("Only triangles can be selected. Escape allows quads too"),
        (Aim::Faces, false, true, ..) => Some("Only quads can be selected. Escape allows triangles too"),
        (Aim::Edges, _, _, true, false) => Some("Only lines can be selected. Escape allows conditional lines too"),
        (Aim::Edges, _, _, false, true) => Some("Only conditional lines can be selected. Escape allows lines too"),
        _ => None,
    }
}

/// Which keys help while something is added, except for what needs only one place.
fn adding_keys(viewing: &Viewing) -> Option<String> {
    let adding = viewing.adding.as_ref()?;
    let is_single = matches!(adding.what, Addition::Shape(ShapeKind::Vertex) | Addition::Subpart(_));
    (!is_single).then(|| "Shift starts at the nearest edge, Ctrl keeps the start".to_owned())
}

/// What has to be done to add a file, as nothing of it can be seen before.
fn putting(viewing: &Viewing) -> Option<String> {
    let Addition::Subpart(name) = &viewing.adding.as_ref()?.what else { return None };
    Some(format!("Press the place in a view where {name} goes"))
}

/// How long the line is that is being added.
fn length_added(viewing: &Viewing) -> Option<String> {
    let adding = viewing.adding.as_ref()?;
    let (Addition::Shape(ShapeKind::Line | ShapeKind::Distance), [first], Some(next)) =
        (&adding.what, &adding.points[..], adding.next)
    else {
        return None;
    };
    let length = (next.real() - first.real()).length();
    Some(format!("{} LDU, {} mm", rounded(length, 4), rounded(length * Unit::Millimetres.per_ldu(), 2)))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "a test may stop")]
mod tests {
    use ldraw::Document;
    use tools::{Kinds, Selection, SnapSize};
    use viewport::{Area, USUAL_SCALE, Viewpoint};

    use super::*;

    const FRAME: Frame = Frame {
        camera: viewport::Camera { scale: USUAL_SCALE, ..viewport::Camera::FRONT },
        area: Area { x: 0.0, y: 0.0, width: 200.0, height: 100.0 },
    };

    fn notes(selection: Selection, change: impl FnOnce(&mut Viewing)) -> Vec<String> {
        let mut editor = Editor::new();
        let text = "3 16 0 0 0 1 0 0 0 1 0\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 stud.dat\n2 24 0 0 0 1 0 0\n2 24 0 0 0 0 1 0";
        editor.open("a.dat", None, Document::parse(text));
        editor.select(selection).unwrap();
        let mut viewing = Viewing::default();
        viewing.look_from(Viewpoint::Front);
        change(&mut viewing);
        Status::new(&editor, &viewing, editor.part().unwrap().selected(), Some(&FRAME), None).notes
    }

    fn points(points: &[[&str; 3]]) -> Selection {
        let point = |numbers: &[&str; 3]| mesh::Vector(numbers.map(|number| number.parse().unwrap()));
        Selection::of_points(points.iter().map(point))
    }

    /// What `GuiStatusManager` of the original writes for the same points, apart from the zeros at the end.
    ///
    /// proves: RND-088
    #[test]
    fn selected_points_are_told_from_top_to_bottom_with_fewer_places_the_more_there_are() {
        let one = notes(points(&[["1.23456", "-2", "3.5"]]), |_| {});
        assert_eq!(one, ["1 point", "(1.2346; -2; 3.5)"]);
        let two = notes(points(&[["1.236", "5", "0"], ["7", "-2", ".004"]]), |_| {});
        assert_eq!(two[1], "(7; -2; 0) (1.24; 5; 0)");
        let four = [["9.6", "0", "0"], ["1.4", "0", "0"], ["2", "-8", "0"], ["3", "4.1", "0"]];
        assert_eq!(notes(points(&four), |_| {})[1], "(2; -8; 0) (1; 0; 0) (10; 0; 0) (3; 4; 0)");
        assert_eq!(notes(points(&four), |viewing| viewing.unit = Unit::Millimetres)[1].split(' ').next(), Some("(1;"));
    }

    /// proves: RND-088
    #[test]
    fn selected_lines_are_counted_and_a_single_subpart_is_named() {
        let mut editor = Editor::new();
        editor.open(
            "a.dat",
            None,
            Document::parse("1 16 0 0 0 1 0 0 0 1 0 0 0 1 stud.dat\n2 24 0 0 0 1 0 0\n2 24 0 0 0 0 1 0"),
        );
        let all = Selection::of_lines(editor.part().unwrap().document().lines().map(|line| line.id()));
        editor.select(all).unwrap();
        assert_eq!(editor.part().unwrap().selected().as_deref(), Some("stud.dat, 2 lines"));
    }

    /// proves: INT-109a INT-109b
    #[test]
    fn what_could_surprise_is_told() {
        let quads = notes(Selection::default(), |viewing| viewing.kinds = Kinds { triangles: false, ..Kinds::ALL });
        assert_eq!(quads[0], "Only quads can be selected. Escape allows triangles too");
        let tiny = notes(Selection::default(), |viewing| {
            viewing.snap.size = SnapSize::Fine;
            viewing.snap.steps[0].shift = Decimal::new(9, 4);
        });
        let point = || points(&[["1", "2", "3"]]);
        let neighbours = notes(point(), |viewing| viewing.handling.takes_neighbours = true);
        assert_eq!(neighbours[2], "Neighbours move too");
        assert_eq!(notes(point(), |_| {}).len(), 2);
        assert_eq!(tiny[0], "Steps below .001: numbers are not tidied up");
        assert_eq!(notes(Selection::default(), |viewing| viewing.snap.steps[1].shift = TINY).len(), 0);
    }

    #[test]
    fn no_zoom_is_told_as_nothing() {
        assert_eq!(
            [1.0, 0.255, 0.01, 0.000_123, 10_000.0].map(percent),
            ["1 %", ".26 %", ".01 %", ".00012 %", "10000 %"]
        );
    }

    #[test]
    fn a_line_that_is_a_point_is_one_point() {
        let mut editor = Editor::new();
        editor.open("a.dat", None, Document::parse("0 !LPE VERTEX 5 5 5\n2 24 5 5 5 1 0 0"));
        editor.run(&mut Viewing::default(), "select-all").unwrap();
        let part = editor.part().unwrap();
        assert!(part.selection().points.len() > 1);
        assert_eq!(
            part.selected().as_deref(),
            Some("2 points, 1 line"),
            "the ends of the line, one of which is a line"
        );
    }

    #[test]
    fn the_place_is_on_the_step_before_the_pointer() {
        let mut viewing = Viewing::default();
        let place = |viewing: &Viewing| {
            Status::new(&Editor::new(), viewing, None, Some(&FRAME), Some([113.0, 38.0])).place.unwrap().join(" ")
        };
        viewing.snap.steps[1].shift = "0.5".parse().unwrap();
        assert_eq!(place(&viewing), "1 -1 0");
        // 13 pixels are 1.3 units, which a computer can't write exactly.
        viewing.snap.steps[1].shift = ".1".parse().unwrap();
        assert_eq!(place(&viewing), "1.3 -1.2 0");
        viewing.snap.steps[1].shift = "0.5".parse().unwrap();
        viewing.unit = Unit::Millimetres;
        assert_eq!(place(&viewing), ".4 -.4 0");
    }
}
