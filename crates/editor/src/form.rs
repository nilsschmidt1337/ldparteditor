//! The fields of a tool: what they begin with, what can be put into them from around, and which ones follow others.

use decimal::Decimal;
use ldraw::{Change, Colour, Drawn, Meaning, Point, ShapeKind};
use mesh::{Matrix, Placement, Vector};
use tools::{Axes, Field, Kind, Meant, NewFile, Refusal, Select, Selection, SettingValue, Setup, Start, Tool, counted};
use viewport::{Camera, Viewpoint};

use crate::{Answer, Editor, Part, Problem, Viewing};

/// A value that can be put into a field with one press.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    /// Where it comes from.
    pub from: &'static str,
    /// The value.
    pub value: String,
}

/// What a tool says before it is applied.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Told {
    /// What it has found or would do, or why it can't do anything.
    pub sentence: String,
    /// What the button does.
    pub button: String,
    /// Whether there is anything to do.
    pub is_ready: bool,
    /// A text to take along.
    pub text: Option<String>,
    /// The same as a file of its own.
    pub file: Option<NewFile>,
}

impl Part {
    /// Whether there is nothing to see in it, apart from what a tool shows.
    pub fn draws_nothing(&self) -> bool {
        self.document().lines().all(|line| Drawn::of(line.meaning()).is_none())
    }

    /// What the tool that is tried says, as soon as its result is known.
    pub fn told(&self) -> Option<Told> {
        let nothing = |sentence| Told { sentence, button: "Nothing to do".into(), ..Told::default() };
        Some(match self.outcome()? {
            Ok(answer) => {
                let sentence = answer.sentence();
                let told = match answer.action(self.selection()) {
                    Some(button) => Told { sentence, button, is_ready: true, ..Told::default() },
                    None => nothing(sentence),
                };
                Told { text: answer.output.text.clone(), file: answer.output.file.clone(), ..told }
            }
            Err(Refusal::NeedsSelection(_)) if self.selection().is_all_inside() => {
                nothing(format!("{}.", Refusal::InSubpart))
            }
            Err(refusal) => nothing(format!("{refusal}.")),
        })
    }
}

impl Answer {
    /// What it has found or changed.
    pub(crate) fn sentence(&self) -> String {
        let counts = self.output.counts.iter().filter(|count| count.number > 0).map(ToString::to_string);
        listed(&counts.collect::<Vec<_>>())
    }

    /// What applying it does.
    fn action(&self, selected: &Selection) -> Option<String> {
        let (mut added, mut removed, mut replaced) = (0, 0, 0);
        for change in &self.output.edit.changes {
            match change {
                Change::Insert(_, lines) => added += lines.len(),
                Change::Remove(_) => removed += 1,
                Change::Swap(_, lines) => (added, removed) = (added + lines.len(), removed + 1),
                Change::Replace(..) | Change::Reshape(..) => replaced += 1,
            }
        }
        let lines = |number| counted(number, "line", "lines");
        Some(match (added, removed, replaced) {
            (0, 0, 0) => match &self.output.select {
                Select::These(selection) if selection != selected && !selection.is_empty() => "Select them".to_owned(),
                _ => return None,
            },
            (_, 0, 0) => format!("Add {}", lines(added)),
            (0, _, 0) => format!("Remove {}", lines(removed)),
            (0, 0, _) => format!("Change {}", lines(replaced)),
            (0, _, _) => format!("Change {}", lines(removed + replaced)),
            (_, 0, _) => format!("Add {}, change {replaced}", lines(added)),
            _ => format!("Replace {}", lines(removed + replaced)),
        })
    }
}

/// Everything in one sentence.
fn listed(counts: &[String]) -> String {
    match counts {
        [] => "Nothing here to change.".to_owned(),
        [only] => format!("{only}."),
        [first @ .., last] => format!("{} and {last}.", first.join(", ")),
    }
}

impl Editor {
    /// Opens a tool with the settings it had last. What depends on the part begins anew.
    pub(crate) fn begin(&self, viewing: &Viewing, tool: &Tool) -> Setup {
        let mut setup = tool.usual_setup();
        for field in tool.fields {
            // Fonts from files are gone when the program begins anew.
            let is_there =
                |value: &&String| field.kind != Kind::Font || self.fonts().names().any(|name| name == *value);
            let kept = || viewing.tools.get(tool.id)?.get(field.id).filter(is_there).cloned();
            let value = field.start.map_or_else(kept, |start| self.start(viewing, start));
            let usual = value.and_then(|value| setup.insert(field.id.to_owned(), value));
            // What was kept by another version may not fit any more.
            if let Some(usual) = usual.filter(|_| tool.check(&setup).is_err()) {
                setup.insert(field.id.to_owned(), usual);
            }
        }
        setup
    }

    fn start(&self, viewing: &Viewing, start: Start) -> Option<String> {
        match start {
            Start::Handle => Some(self.pivot().write()),
            Start::View => Some(seen(&viewing.eye().camera).write()),
            Start::Grid => Some(viewing.snap.steps().shift.write()),
            Start::Line(code) => self.line(Some(Colour::Code(code))).map(|ends| Some(ends).write()),
            Start::LastPoint => self.chosen_point().map(|point| point.write()),
            // Who selects only points means the places, with all that is there.
            Start::Neighbours => {
                let are_points =
                    |selection: &Selection| !selection.points.is_empty() && selection.len() == selection.points.len();
                let are_points = self.part().is_some_and(|part| are_points(part.selection()));
                Some((viewing.handling.takes_neighbours || are_points).write())
            }
            Start::Colour => Some(self.colour.write()),
        }
    }

    /// What can be put into a field of the tool that is tried.
    pub fn offers(&self, viewing: &Viewing, field: &Field) -> Vec<Offer> {
        let offer = |from, value: Option<String>| value.map(|value| Offer { from, value });
        let pivot = self.pivot();
        let offers = match field.kind {
            Kind::Point(meant @ (Meant::Place | Meant::PlaceIn { .. })) => {
                let into = self.frame(meant).inverse().unwrap_or_default();
                let place = |point: Option<Point>| point.map(|point| (into * point).write());
                vec![
                    offer("Handles", place(Some(pivot.offset))),
                    offer("Selected point", place(self.chosen_point())),
                    offer("Copied point", place(self.clip.point())),
                ]
            }
            Kind::Point(Meant::Distance) => vec![
                offer("To the handles", Some(pivot.offset.write())),
                offer("Back from the handles", Some((-pivot.offset).write())),
            ],
            Kind::Point(Meant::Direction) => {
                let [x, y, z] = pivot.matrix.columns().map(|axis| Some(axis.write()));
                vec![offer("X of the handles", x), offer("Y of the handles", y), offer("Z of the handles", z)]
            }
            Kind::View => {
                let sides = sides().map(|(side, view)| offer(side, Some(view.write())));
                [offer("This view", Some(seen(&viewing.eye().camera).write()))].into_iter().chain(sides).collect()
            }
            Kind::Frame => {
                vec![offer("Part", Some(Placement::<Decimal>::IDENTITY.write())), offer("Handles", Some(pivot.write()))]
            }
            Kind::Segment => vec![offer("Selected line", self.line(None).map(|ends| Some(ends).write()))],
            _ => Vec::new(),
        };
        offers.into_iter().flatten().collect()
    }

    /// Changes a setting of the tool that is tried, and those that follow it. It is kept for the next time.
    pub fn set(&mut self, viewing: &mut Viewing, field: &str, value: impl Into<String>) -> Result<(), Problem> {
        let part = self.part_mut()?;
        let Some(trial) = &mut part.trial else { return Ok(()) };
        let mut setup = trial.setup.clone();
        let old = setup.insert(field.to_owned(), value.into());
        trial.tool.check(&setup)?;
        follow(trial.tool, field, old, &mut setup);
        let is_kept = |id: &str| trial.tool.fields.iter().any(|field| field.id == id && field.start.is_none());
        let kept = setup.iter().filter(|(id, _)| is_kept(id)).map(|(id, value)| (id.clone(), value.clone()));
        viewing.tools.insert(trial.tool.id.to_owned(), kept.collect());
        trial.setup = setup;
        part.version += 1;
        Ok(())
    }

    /// The axes along which the coordinates of a field count.
    fn frame(&self, meant: Meant) -> Placement<Decimal> {
        let setup = self.part().and_then(|part| part.trial()).map(|trial| &trial.setup);
        match meant {
            Meant::PlaceIn { frame, .. } => setup.and_then(|setup| read(setup, frame, &Kind::Frame)),
            _ => None,
        }
        .unwrap_or_default()
    }

    /// The place that a field of the tool that is tried says, in the part itself.
    pub fn place_in(&self, field: &Field) -> Option<Point> {
        let Kind::Point(meant) = field.kind else { return None };
        let setup = &self.part()?.trial()?.setup;
        let place: Point = read(setup, field.id, &field.kind)?;
        Some(self.frame(meant) * place)
    }

    /// The point that was selected last.
    fn chosen_point(&self) -> Option<Point> {
        let part = self.part()?;
        part.selection().points.get(&part.last_point?).copied()
    }

    /// The ends of the first selected line, or the only two selected points. With a colour only a line that has it.
    fn line(&self, colour: Option<Colour>) -> Option<[Point; 2]> {
        let part = self.part()?;
        let selection = part.selection();
        let line = part.document().lines().filter(|line| selection.lines.contains(&line.id())).find_map(|line| {
            let Meaning::Shape(shape) = line.meaning() else { return None };
            let fits = shape.kind() == ShapeKind::Line && colour.is_none_or(|colour| shape.colour == colour);
            <[Point; 2]>::try_from(shape.points()).ok().filter(|_| fits)
        });
        let points = || <[Point; 2]>::try_from(selection.points.values().copied().collect::<Vec<_>>()).ok();
        line.or_else(|| points().filter(|_| colour.is_none()))
    }
}

fn read<T: SettingValue>(setup: &Setup, field: &str, kind: &Kind) -> Option<T> {
    T::read(setup.get(field)?, kind)
}

/// Changes what depends on a field that has changed.
fn follow(tool: &Tool, changed: &str, old: Option<String>, setup: &mut Setup) {
    for field in tool.fields {
        let Kind::Point(Meant::PlaceIn { frame, axes }) = field.kind else { continue };
        if changed == frame {
            // The place stays where it is, so its coordinates along other axes are different.
            let old: Option<Placement<Decimal>> = old.as_deref().and_then(|old| SettingValue::read(old, &Kind::Frame));
            let new: Option<Placement<Decimal>> = read(setup, frame, &Kind::Frame);
            let place: Option<Point> = read(setup, field.id, &field.kind);
            if let (Some(old), Some(back), Some(place)) = (old, new.and_then(Placement::inverse), place) {
                let place = (back * (old * place)).map(|value| value.round_places(PLACES));
                setup.insert(field.id.to_owned(), place.write());
            }
        } else if changed == field.id {
            // Typing a coordinate means that it counts.
            let old: Option<Point> = old.as_deref().and_then(|old| SettingValue::read(old, &field.kind));
            let new: Option<Point> = read(setup, field.id, &field.kind);
            let marked: Option<Axes> = read(setup, axes, &Kind::Axes);
            if let (Some(old), Some(new), Some(Axes(mut marked))) = (old, new, marked) {
                (0..3).for_each(|axis| marked[axis] |= old[axis] != new[axis]);
                setup.insert(axes.to_owned(), Axes(marked).write());
            }
        }
    }
}

/// How many digits a place keeps when it is seen from other axes.
const PLACES: i32 = 12;

/// The sides of a part, from which something can be seen, and how it is seen from there.
fn sides() -> impl Iterator<Item = (&'static str, Matrix<Decimal>)> {
    let sides = Viewpoint::NAMED.into_iter().filter(|(side, _)| !side.is_corner());
    sides.map(|(side, name)| (name, seen(&side.camera(1.0))))
}

/// The value of a [`Kind::View`] in words: the side, and whether the view is turned there.
pub fn seen_from(value: &str) -> String {
    let Some(view) = Matrix::read(value, &Kind::View) else { return String::new() };
    let away = |view: &Matrix<Decimal>| view.columns()[2].real();
    let near = sides().max_by(|(_, a), (_, b)| away(&view).dot(away(a)).total_cmp(&away(&view).dot(away(b))));
    near.map_or_else(String::new, |(side, known)| if known == view { side.into() } else { format!("{side}, turned") })
}

/// The axes of the part that point most to the right, down and away.
fn seen(camera: &Camera) -> Matrix<Decimal> {
    let [right, up, away] = camera.orientation.0;
    let mut free = [true; 3];
    let axes = [right, -up, away].map(|direction| {
        let rank = |axis: &usize| if free[*axis] { direction[*axis].abs() } else { -1.0 };
        let axis = (0..3).max_by(|a, b| rank(a).total_cmp(&rank(b))).unwrap_or_default();
        free[axis] = false;
        if direction[axis] < 0.0 { -Vector::AXES[axis] } else { Vector::AXES[axis] }
    });
    Matrix::from_columns(axes)
}
