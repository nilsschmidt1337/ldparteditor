//! Pictures behind the part to draw over. A picture is a line of the part, so the one that is worked on is the one
//! that is selected.

use std::sync::Arc;

use decimal::Decimal;
use ldraw::{Backdrop, Change, Content, LineId, Meaning, Picture, Place, Point, ShapeKind};
use mesh::{Matrix, Vector};
use tools::{Kinds, Select, Selection, measure};
use viewport::Camera;

use crate::{Act, Aim, Editor, Home, Problem, Step, Viewing};

/// A line that shows how long something on a picture really is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measured {
    /// The line of the picture.
    pub picture: LineId,
    /// The ends of what was drawn or selected on it.
    pub ends: [Point; 2],
}

impl Editor {
    /// All pictures of the part in their order.
    pub fn pictures(&self) -> impl Iterator<Item = (LineId, &Backdrop)> {
        let lines = self.part().into_iter().flat_map(|part| part.document().lines());
        lines.filter_map(|line| match line.meaning() {
            Meaning::Backdrop(picture) => Some((line.id(), &**picture)),
            _ => None,
        })
    }

    /// The picture that is worked on: the one that is selected and nothing else.
    pub fn picture(&self) -> Option<(LineId, &Backdrop)> {
        let id = self.part()?.selection().single()?;
        self.pictures().find(|(picture, _)| *picture == id)
    }

    /// Works on the next or the previous picture, and on a new one if the part has none.
    pub(crate) fn turn_to_picture(&mut self, forward: bool) -> Result<(), Problem> {
        let all: Vec<_> = self.pictures().map(|(id, _)| id).collect();
        let now = self.picture().and_then(|(id, _)| all.iter().position(|other| *other == id));
        let next = match now {
            Some(at) => all.get(if forward { at + 1 } else { at + all.len() - 1 } % all.len()),
            None if forward => all.first(),
            None => all.last(),
        };
        match next {
            Some(id) => self.select_line(*id),
            None => self.add_picture(".png"),
        }
    }

    /// The picture that is worked on. If there is none, the next one is from now on.
    pub(crate) fn some_picture(&mut self) -> Result<(LineId, &Backdrop), Problem> {
        if self.picture().is_none() {
            self.turn_to_picture(true)?;
        }
        self.picture().ok_or(Problem::NothingSelected)
    }

    fn add_picture(&mut self, path: &str) -> Result<(), Problem> {
        let picture =
            Backdrop { origin: Vector::ZERO, angles: Vector::ZERO, scale: [Decimal::ONE; 2], path: path.to_owned() };
        self.edit(&Change::Insert(Place::End, vec![picture.to_string()]).into(), Select::Added, Step::New)
    }

    /// Selects a line and nothing else.
    pub fn select_line(&mut self, line: LineId) -> Result<(), Problem> {
        self.select(Selection::of_lines([line]))
    }

    /// Changes the picture that is worked on.
    pub fn change_picture(&mut self, step: Step, change: impl FnOnce(&mut Backdrop)) -> Result<(), Problem> {
        let (id, picture) = self.picture().ok_or(Problem::NothingSelected)?;
        let mut picture = picture.clone();
        change(&mut picture);
        if picture.path.trim().is_empty() {
            return Err(Problem::NoPictureName);
        }
        self.rewrite(id, &picture.to_string(), step)
    }

    /// Shows a picture that is in a file: in the picture that is worked on, or in a new one.
    pub fn use_picture(&mut self, home: &Home, picture: Picture) -> Result<(), Problem> {
        let name = home.name();
        self.update_library(|library| library.insert(home.key(), Content::Picture(Some(Arc::new(picture)))));
        if self.picture().is_some() {
            self.change_picture(Step::New, |picture| name.clone_into(&mut picture.path))
        } else {
            self.add_picture(name)
        }
    }

    /// What shows the real size of a picture, once it is selected: a single line, conditional line or distance.
    pub fn measured(&self, viewing: &Viewing) -> Option<Measured> {
        let picture = viewing.measuring?;
        let part = self.part()?;
        let line = part.document().line(part.selection().single()?)?;
        let Meaning::Shape(shape) = line.meaning() else { return None };
        match (shape.kind(), shape.points()) {
            (ShapeKind::Line | ShapeKind::Conditional | ShapeKind::Distance, [a, b, ..]) => {
                Some(Measured { picture, ends: [*a, *b] })
            }
            _ => None,
        }
    }

    /// Makes a picture so large that something on it has this length, and works on the picture again.
    pub fn calibrate(&mut self, measured: Measured, length: Decimal) -> Result<(), Problem> {
        self.select_line(measured.picture)?;
        let (id, picture) = self.picture().ok_or(Problem::NothingSelected)?;
        match measure::calibrated(picture, measured.ends, length) {
            Some(picture) => self.rewrite(id, &picture.to_string(), Step::New),
            None => Ok(()),
        }
    }
}

/// The camera that looks straight at a picture, which then stands upright.
pub(crate) fn facing(picture: &Backdrop, camera: Camera) -> Camera {
    let placement = picture.placement();
    let [right, down, away] = placement.matrix.columns();
    Camera { orientation: Matrix([right, -down, away]), centre: placement.offset, ..camera }
}

impl Viewing {
    /// Lets the user show a length on this picture, by a line that is drawn or selected.
    pub(crate) fn begin_measuring(&mut self, picture: LineId) {
        self.measuring = Some(picture);
        (self.adding, self.act, self.aim, self.kinds) = (None, Act::Select, Aim::Edges, Kinds::ALL);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "a test may stop")]
mod tests {
    use ldraw::{Document, Layer};
    use viewport::{Area, Frame};

    use super::*;
    use crate::Request;

    fn text(editor: &Editor) -> String {
        editor.part().unwrap().document().lines().map(|line| line.text().to_owned()).collect::<Vec<_>>().join("\n")
    }

    /// proves: INT-098 GEA-062
    #[test]
    fn going_to_a_picture_adds_the_first_and_then_goes_round() {
        let (mut editor, mut viewing) = (Editor::new(), Viewing::default());
        editor.open("a.dat", None, Document::parse("0 A"));
        editor.run(&mut viewing, "next-picture").unwrap();
        assert_eq!(text(&editor), "0 A\n0 !LPE PNG 0 0 0 0 0 0 1 1 .png");
        editor.change_picture(Step::New, |picture| picture.path = String::from("b.png")).unwrap();
        editor.run(&mut viewing, "undo").unwrap();
        assert_eq!(editor.picture().unwrap().1.path, ".png", "each change is one step");
        editor.write(&[(2..2, vec!["0 !LPE PNG 1 2 3 4 5 6 7 8 c.png"])], Step::New).unwrap();
        let mut paths = Vec::new();
        for id in ["next-picture", "next-picture", "previous-picture", "previous-picture"] {
            editor.run(&mut viewing, id).unwrap();
            paths.push(editor.picture().unwrap().1.path.clone());
        }
        assert_eq!(paths, ["c.png", ".png", "c.png", ".png"]);
    }

    /// proves: INT-100
    #[test]
    fn a_chosen_file_goes_into_the_picture_or_makes_one() {
        let (mut editor, mut viewing) = (Editor::new(), Viewing::default());
        editor.open("a.dat", None, Document::parse("0 A"));
        assert_eq!(editor.run(&mut viewing, "choose-picture").unwrap().request, Some(Request::ChoosePicture));
        let [side, top] = ["Side view.png", "Top.png"].map(|name| Home::picture(Layer::Project, name));
        let picture = || Picture { width: 1, height: 1, pixels: vec![0; 4] };
        editor.use_picture(&side, picture()).unwrap();
        assert_eq!(text(&editor), "0 A\n0 !LPE PNG 0 0 0 0 0 0 1 1 Side view.png");
        editor.use_picture(&top, picture()).unwrap();
        assert_eq!(editor.picture().unwrap().1.path, "Top.png");
        editor.run(&mut viewing, "undo").unwrap();
        assert_eq!(editor.picture().unwrap().1.path, "Side view.png");
        assert!(
            ["Side view.png", "Top.png"]
                .iter()
                .all(|name| { matches!(editor.library().pictures.find(name), ldraw::FoundPicture::Here(_)) })
        );
    }

    /// proves: INT-099
    #[test]
    fn the_view_looks_straight_at_the_picture() {
        let (mut editor, mut viewing) = (Editor::new(), Viewing::default());
        editor.open("a.dat", None, Document::parse("0 !LPE PNG 10 -4 3 30 20 70 40 30 a.png"));
        editor.run(&mut viewing, "next-picture").unwrap();
        editor.run(&mut viewing, "face-picture").unwrap();
        let placement = editor.picture().unwrap().1.placement();
        let camera = Camera { scale: 1.0, ..viewing.eye().camera };
        let frame = Frame { camera, area: Area { x: 0.0, y: 0.0, width: 200.0, height: 100.0 } };
        let corner = placement * Vector([40.0, 30.0, 0.0]);
        let [x, y, depth] = frame.project(corner).0;
        assert!((x - 140.0).abs() < 1e-9 && (y - 80.0).abs() < 1e-9 && depth.abs() < 1e-9, "{x} {y} {depth}");
    }

    /// proves: FMT-047a
    #[test]
    fn whoever_writes_the_line_of_a_picture_works_on_it() {
        let mut editor = Editor::new();
        editor.open(
            "a.dat",
            None,
            Document::parse("0 !LPE PNG 0 0 0 0 0 0 1 1 a.png\n0 !LPE PNG 0 0 0 0 0 0 1 1 b.png"),
        );
        editor.put_cursor(1..2, 0).unwrap();
        editor.write(&[(1..2, vec!["0 !LPE PNG 0 0 0 0 0 0 1 1 c.png"])], Step::New).unwrap();
        assert_eq!(editor.picture().unwrap().1.path, "c.png");
        editor.write(&[(1..2, vec!["0 !LPE PNG 0 0 0 0 0 x 1 1 c.png"])], Step::New).unwrap();
        assert_eq!(editor.picture(), None, "a wrong number is only a comment");
    }

    /// proves: RND-088e
    #[test]
    fn a_line_on_the_picture_gives_it_its_size() {
        let (mut editor, mut viewing) = (Editor::new(), Viewing::default());
        editor.open("a.dat", None, Document::parse("0 !LPE PNG 0 0 0 0 0 0 40 30 a.png\n2 24 10 0 0 20 0 0"));
        editor.run(&mut viewing, "next-picture").unwrap();
        viewing.kinds.lines = false;
        editor.run(&mut viewing, "measure-picture").unwrap();
        assert_eq!((viewing.aim, viewing.kinds), (Aim::Edges, Kinds::ALL));
        assert_eq!(editor.measured(&viewing), None);
        let line = editor.part().unwrap().document().lines().nth(1).unwrap().id();
        editor.select_line(line).unwrap();
        editor.calibrate(editor.measured(&viewing).unwrap(), Decimal::new(20, 0)).unwrap();
        assert_eq!(text(&editor).lines().next(), Some("0 !LPE PNG -10 0 0 0 0 0 80 60 a.png"));
        assert!(editor.picture().is_some());
    }
}
