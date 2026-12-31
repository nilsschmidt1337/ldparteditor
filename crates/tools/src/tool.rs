use std::borrow::Cow;
use std::collections::BTreeSet;
use std::fmt;

use decimal::Tidy;
use ldraw::{
    Change, Document, Edit, FileKey, Flattened, Library, LineId, Meaning, Palette, Place, Placed, Point, Shape, flatten,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::settings::{Field, Settings, Setup, WrongSetting};
use crate::sound::mending;
use crate::{Fonts, Grip, Scope, Selection};

/// What a tool works on.
#[derive(Clone, Copy)]
pub struct Input<'a> {
    /// The part.
    pub document: &'a Document,
    /// Where the part itself is in the library, if it is there.
    pub file: Option<&'a FileKey>,
    /// The files it uses.
    pub library: &'a Library,
    /// The colours.
    pub palette: &'a Palette,
    /// What is selected.
    pub selection: &'a Selection,
    /// What isn't shown. Without the word for it, a tool takes it like everything else.
    pub hidden: &'a Selection,
    /// Where new lines go.
    pub place: Place,
    /// The fonts for texts, besides the one that is always there.
    pub fonts: &'a Fonts,
    /// Told how much is done, from 0 to 1.
    pub progress: &'a dyn Fn(f32),
}

impl Input<'_> {
    /// Everything the part and its files draw.
    pub fn flattened(&self) -> Flattened {
        flatten(self.document, self.file, self.library)
    }

    /// Takes hold of what is selected, with everything that shares a point with it if `neighbours` move too.
    pub(crate) fn grip(&self, neighbours: bool, tidy: Tidy) -> Result<Grip, Refusal> {
        let grip = if neighbours {
            Grip::with_neighbours(self.document, self.file, self.library, self.selection, tidy)
        } else {
            Grip::new(self.document, self.selection, tidy)
        };
        match self.selection {
            _ if !grip.is_empty() => Ok(grip),
            selection if selection.lines.is_empty() && !selection.is_empty() => Err(Refusal::InSubpart),
            _ => Err(Refusal::NeedsSelection("what you want to change".into())),
        }
    }

    /// The part's own shapes that are selected.
    pub fn selected_shapes(&self) -> impl Iterator<Item = (LineId, &Shape)> {
        self.own_shapes().filter(|(line, _)| self.selection.lines.contains(line))
    }

    /// The part's own shapes.
    pub fn own_shapes(&self) -> impl Iterator<Item = (LineId, &Shape)> {
        self.document.lines().filter_map(|line| match line.meaning() {
            Meaning::Shape(shape) => Some((line.id(), &**shape)),
            _ => None,
        })
    }

    /// Whether a scope includes a shape.
    pub fn is_in(&self, scope: Scope, placed: &Placed) -> bool {
        match (scope, placed.inside) {
            (Scope::Everything, _) | (Scope::OwnLines, None) => true,
            (Scope::OwnLines, Some(_)) => false,
            (Scope::Selection, _) => self.selection.holds(placed),
        }
    }
}

/// A number with its word.
pub fn counted(number: usize, one: &str, several: &str) -> String {
    format!("{number} {}", if number == 1 { one } else { several })
}

/// How many of something a tool made or found.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Count {
    /// How many.
    pub number: usize,
    /// The words for one and for several of them, for example `["edge", "edges"]`.
    pub words: [Cow<'static, str>; 2],
}

impl Count {
    /// So many of something, with the words for one and for several.
    pub const fn new(number: usize, one: &'static str, several: &'static str) -> Self {
        Self { number, words: [Cow::Borrowed(one), Cow::Borrowed(several)] }
    }
}

impl fmt::Display for Count {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(&counted(self.number, &self.words[0], &self.words[1]))
    }
}

/// What is selected afterwards.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Select {
    /// The same as before, as far as it still exists.
    #[default]
    Same,
    /// All lines the tool added.
    Added,
    /// This.
    These(Selection),
}

/// What isn't shown afterwards. Everything else is.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hidden {
    /// Lines the part had before.
    pub lines: BTreeSet<LineId>,
    /// New lines, by their positions among all lines the tool added.
    pub added: BTreeSet<usize>,
}

/// What a tool answers.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Output {
    /// The changes. They fit the part the tool was given.
    pub edit: Edit,
    /// What is selected afterwards.
    pub select: Select,
    /// What isn't shown afterwards, if the tool changes that.
    pub hide: Option<Hidden>,
    /// What was made or found, the most important first.
    pub counts: Vec<Count>,
    /// A text to take along, such as a line that isn't complete yet.
    pub text: Option<String>,
    /// The same as a file of its own.
    pub file: Option<NewFile>,
    /// How many shapes had to go because no area or length was left of them. [`Tool::run`] tells it.
    #[serde(skip)]
    pub(crate) lost: usize,
}

impl Output {
    /// These changes, and what is selected afterwards.
    pub(crate) fn new(edit: Edit, select: Select) -> Self {
        Self { edit, select, ..Self::default() }
    }

    /// The same with so many of something made or found, with the words for one and for several.
    pub(crate) fn count(mut self, number: usize, one: &'static str, several: &'static str) -> Self {
        self.counts.push(Count::new(number, one, several));
        self
    }

    /// Of a tool that only changes lines. What says the same as before isn't a change, and shapes of which something is
    /// left stay as that.
    pub(crate) fn changed(input: &Input<'_>, mut edit: Edit) -> Self {
        let line = |id: &LineId| input.document.line(*id);
        edit.changes.retain(|change| match change {
            Change::Replace(id, text) => line(id).is_none_or(|line| line.text() != text),
            Change::Reshape(new) => line(&new.id()).is_none_or(|line| line.meaning() != new.meaning()),
            Change::Remove(_) | Change::Swap(..) | Change::Insert(..) => true,
        });
        let (edit, lost) = mending(input.document, edit);
        Self { lost, ..Self::new(edit, Select::Same) }
    }

    /// The same with the words for one and for several of these lines.
    pub(crate) fn changing(input: &Input<'_>, edit: Edit, one: &'static str, several: &'static str) -> Self {
        let output = Self::changed(input, edit);
        let count = output.edit.changes.len() - output.lost;
        output.count(count, one, several)
    }

    /// Like [`Output::changing`] for a tool that moves points: those that were selected still are, where they are then.
    pub(crate) fn moving(
        input: &Input<'_>,
        edit: Edit,
        to: impl Fn(Point) -> Point,
        one: &'static str,
        several: &'static str,
    ) -> Self {
        let points = crate::keyed(input.selection.points.values().map(|point| to(*point)));
        let selection = Selection { points, ..input.selection.clone() };
        Self { select: Select::These(selection), ..Self::changing(input, edit, one, several) }
    }

    /// New lines at a place, which are selected afterwards.
    pub(crate) fn adding<T: ToString>(place: Place, new: impl IntoIterator<Item = T>) -> Self {
        Self { select: Select::Added, ..Self::replacing([], place, new) }
    }

    /// New lines at a place instead of some others. Nothing is selected afterwards.
    pub fn replacing<T: ToString>(
        others: impl IntoIterator<Item = LineId>,
        place: Place,
        new: impl IntoIterator<Item = T>,
    ) -> Self {
        let new: Vec<String> = new.into_iter().map(|line| line.to_string()).collect();
        let new = (!new.is_empty()).then_some(Change::Insert(place, new));
        let edit = others.into_iter().map(Change::Remove).chain(new).collect();
        Self::new(edit, Select::These(Selection::default()))
    }
}

/// A file that a tool has made beside its changes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewFile {
    /// Where it belongs in the library, with `/` between folders.
    pub path: String,
    /// Its text.
    pub text: String,
    /// Whether the official library takes files like this one.
    pub is_official: bool,
}

/// Why a tool can't do anything.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Error)]
pub enum Refusal {
    /// Something has to be selected first; this says what.
    #[error("Select {0} first")]
    NeedsSelection(Cow<'static, str>),
    /// All that is selected belongs to used files, which only those files can change.
    #[error("This belongs to a subpart. Open the subpart to change it")]
    InSubpart,
    /// A setting is wrong.
    #[error(transparent)]
    Setting(#[from] WrongSetting),
    /// It can't be done with this part; this says why, as a sentence without its full stop.
    #[error("{0}")]
    Impossible(Cow<'static, str>),
}

impl Refusal {
    /// Refuses unless enough is selected; `what` has to be selected otherwise.
    pub(crate) fn unless_selected(is_selected: bool, what: &'static str) -> Result<(), Self> {
        if is_selected { Ok(()) } else { Err(Self::NeedsSelection(what.into())) }
    }

    /// Refuses unless it can be done; `why` says why not, as a sentence without its full stop.
    pub(crate) fn unless(is_possible: bool, why: &'static str) -> Result<(), Self> {
        if is_possible { Ok(()) } else { Err(Self::Impossible(why.into())) }
    }
}

/// What a tool is for. The list of tools is divided by it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Section {
    /// Makes and changes edges.
    Edges,
    /// Changes how surfaces are divided.
    Faces,
    /// Removes what is wrong or not needed.
    Clean,
    /// Cuts and combines bodies.
    Cut,
    /// Makes something new.
    Make,
    /// Puts things somewhere else.
    Place,
}

impl Section {
    /// All of them, in the order in which people see them.
    pub const ALL: [Self; 6] = [Self::Edges, Self::Faces, Self::Clean, Self::Cut, Self::Make, Self::Place];

    /// What people read.
    pub const fn title(self) -> &'static str {
        match self {
            Self::Edges => "Edges",
            Self::Faces => "Faces",
            Self::Clean => "Clean up",
            Self::Cut => "Cut and combine",
            Self::Make => "Make",
            Self::Place => "Place",
        }
    }
}

/// The settings of a tool, which know how to do its work.
pub trait Operation: Settings {
    /// Does the work.
    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal>;
}

/// An [`Operation`] of any type.
#[derive(Clone, Copy, Debug)]
pub struct Tool {
    /// Its lasting name.
    pub id: &'static str,
    /// What people read.
    pub title: &'static str,
    /// What it does and what it needs for that, if the title can't say it.
    pub about: &'static str,
    /// What it is for.
    pub section: Section,
    /// What it was called in the original program, to find it by.
    pub formerly: &'static [&'static str],
    /// What can be set.
    pub fields: &'static [Field],
    usual: fn() -> Setup,
    check: fn(&Setup) -> Result<(), WrongSetting>,
    run: fn(&Input<'_>, &Setup) -> Result<Output, Refusal>,
}

impl Serialize for Tool {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        self.id.serialize(to)
    }
}

impl<'de> Deserialize<'de> for &'static Tool {
    fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let id = Cow::<'_, str>::deserialize(from)?;
        Tool::named(&id).ok_or_else(|| serde::de::Error::custom(format!("there is no tool {id}")))
    }
}

impl Tool {
    /// The tool with this id.
    pub fn named(id: &str) -> Option<&'static Self> {
        crate::TOOLS.iter().find(|tool| tool.id == id)
    }

    pub(crate) const fn of<O: Operation>(
        id: &'static str,
        title: &'static str,
        section: Section,
        formerly: &'static [&'static str],
    ) -> Self {
        Self {
            id,
            title,
            about: "",
            section,
            formerly,
            fields: O::FIELDS,
            usual: || O::default().write(),
            check: |setup| O::read(setup).map(drop),
            run: |input, setup| O::read(setup)?.run(input),
        }
    }

    /// The same with an explanation.
    pub(crate) const fn about(self, about: &'static str) -> Self {
        Self { about, ..self }
    }

    /// The usual value of every setting.
    pub fn usual_setup(&self) -> Setup {
        (self.usual)()
    }

    /// Whether the settings can be used.
    pub fn check(&self, setup: &Setup) -> Result<(), WrongSetting> {
        (self.check)(setup)
    }

    /// Does the work.
    pub fn run(&self, input: &Input<'_>, setup: &Setup) -> Result<Output, Refusal> {
        let mut output = (self.run)(input, setup)?;
        let removed = output.edit.changes.iter().filter_map(|change| match change {
            Change::Remove(line) => Some(*line),
            _ => None,
        });
        let removed: BTreeSet<_> = removed.collect();
        // What is written before a line only for it goes with it.
        let all = input.document.with_statements(removed.iter().copied());
        output.edit.changes.extend(all.difference(&removed).copied().map(Change::Remove));
        let lost = std::mem::take(&mut output.lost);
        Ok(if lost > 0 {
            output.count(lost, "shape without size removed", "shapes without size removed")
        } else {
            output
        })
    }
}
