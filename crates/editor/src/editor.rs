use std::ops::Range;
use std::sync::Arc;

use decimal::Decimal;
use ldraw::{
    Author, Change, Colour, DataLimit, Document, Edit, Fault, FileKey, Layer, Library, Limits, LineId, Meaning,
    Palette, Reference,
};
use mesh::{Placement, Vector};
use smart_default::SmartDefault;
use store::StoreError;
use thiserror::Error;
use tools::{Clip, Fonts, Kind, Refusal, Select, Selection, Setup, Tool, WrongSetting};

use crate::history::{History, Moment, Step, When};
use crate::part::{Answer, Part, PartId, Trial};
use crate::{Home, Job, JobResult, Viewing, Work, WrongName};

/// All open parts and what they need: the whole app without a screen. Pages, the command line and agents only call it.
#[derive(Debug, SmartDefault)]
pub struct Editor {
    pub(crate) parts: Vec<Part>,
    /// Parts that were closed with changes, the last one at the end.
    pub(crate) closed: Vec<Part>,
    pub(crate) active: usize,
    pub(crate) opened: u32,
    library: Arc<Library>,
    palette: Arc<Palette>,
    /// What was copied last, from any part.
    pub(crate) clip: Clip,
    fonts: Fonts,
    /// Whether new lines go below the text cursor and not to the end.
    pub inserts_at_cursor: bool,
    /// How much a quad may be bent before it is an issue.
    pub limits: Limits,
    /// How large pictures in the text of a part may be.
    pub picture_limit: DataLimit,
    /// Who works on the parts.
    pub author: Author,
    /// Tells the date of today as `2024-12-31`.
    #[default(String::new)]
    pub today: fn() -> String,
    /// The colour that was used last, for what is added next.
    pub colour: Colour,
    /// Whether shapes that are pasted don't pull on what they touch.
    #[default = true]
    pub pasted_is_free: bool,
    /// The project whose files are at hand.
    pub project: String,
}

/// Why something can't be done.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum Problem {
    /// No part is open.
    #[error("Open a part first")]
    NoPart,
    /// The part can only be looked at.
    #[error("Files of the library can't be changed. Save a copy first")]
    ReadOnly,
    /// There is no point at the text cursor.
    #[error("Put the text cursor into the numbers of a point first")]
    NoPoint,
    /// A command that has to do with what is selected, while nothing is.
    #[error("Select something first")]
    NothingSelected,
    /// Lines that should go together into a file, while only some of them are on a picture that others are on too.
    #[error("Only some of these lines are on a picture. Select all lines with it, or none")]
    PartlyPictured,
    /// What is selected can't be moved, for example a corner of a used file.
    #[error("Nothing of this has a place that could be changed")]
    NothingMoves,
    /// All that is selected are points, but no shape with all of its points.
    #[error("Points go with their shapes. Select the shapes")]
    OnlyPoints,
    /// Nothing was copied that could be pasted.
    #[error("Copy something first")]
    NothingCopied,
    /// There is no point, edge or surface to go to.
    #[error("There is nothing to go to")]
    NothingNear,
    /// There is no such command.
    #[error("There is no command {0}")]
    UnknownCommand(String),
    /// A file isn't a font.
    #[error("This is no font that can be read")]
    NoFont,
    /// The header needs an author, and nobody said who that is.
    #[error("Enter your name in the settings first")]
    NoName,
    /// The tool refused.
    #[error(transparent)]
    Tool(#[from] Refusal),
    /// A file or a project can't have this name.
    #[error(transparent)]
    Name(#[from] WrongName),
    /// Neither the project nor a library has this file.
    #[error("{0} is neither in the project nor in the library")]
    NoFile(String),
    /// This file is still on its way.
    #[error("{0} is still being fetched. Try again in a moment")]
    NotLoaded(String),
    /// This file is a part of itself.
    #[error("{0} uses itself, so it has no end")]
    UsesItself(String),
    /// The part can't use this file, which is the part itself or uses it.
    #[error("With {0} in it, the part would use itself")]
    WouldUseItself(String),
    /// There is a file with this name already.
    #[error("There is a file with the name {0} already")]
    NameTaken(String),
    /// Only the capitals of the name would be others.
    #[error("Many computers take names that differ only in capitals for the same. Choose another one")]
    OnlyCapitals,
    /// A file is empty, or larger than a picture in a part may be.
    #[error("This picture is empty or larger than {} KB, which the settings can change", .0.kilobytes())]
    PictureSize(DataLimit),
    /// A picture to draw over needs a file.
    #[error("A picture needs a file. Delete it if you don't want it any more")]
    NoPictureName,
    /// What a part has as a picture is none, or it is larger than this.
    #[error("This is no simple PNG of up to {} KB, which the settings can change", .0.kilobytes())]
    NoPicture(DataLimit),
    /// The part has nothing of what the command needs. This says what.
    #[error("There is no {0} here")]
    Nothing(&'static str),
}

impl From<Problem> for StoreError {
    fn from(problem: Problem) -> Self {
        Self::Failed(problem.to_string())
    }
}

impl From<WrongSetting> for Problem {
    fn from(wrong: WrongSetting) -> Self {
        Self::Tool(wrong.into())
    }
}

impl Editor {
    /// An editor without parts.
    pub fn new() -> Self {
        Self::default()
    }

    /// The files that parts can use.
    pub const fn library(&self) -> &Arc<Library> {
        &self.library
    }

    /// Changes which files parts can use, or adds contents.
    pub fn update_library(&mut self, change: impl FnOnce(&mut Library)) {
        change(Arc::make_mut(&mut self.library));
        // What is selected may be in the files.
        self.parts.iter().for_each(|part| part.middle.set(None));
    }

    /// The colours.
    pub const fn palette(&self) -> &Arc<Palette> {
        &self.palette
    }

    /// Uses other colours.
    pub fn set_palette(&mut self, palette: Palette) {
        self.palette = Arc::new(palette);
    }

    /// Opens a part and shows it. `file` is its place in the library, if it has one.
    pub fn open(&mut self, name: impl Into<String>, file: Option<FileKey>, document: Document) -> PartId {
        let home = match file {
            Some(file) => Home { layer: file.layer, path: file.path.to_string() },
            None => Home { layer: Layer::Beside, path: name.into() },
        };
        self.add(home, true, document)
    }

    /// All open parts in their order.
    pub fn parts(&self) -> &[Part] {
        &self.parts
    }

    /// The part that is worked on.
    pub fn part(&self) -> Option<&Part> {
        self.parts.get(self.active)
    }

    /// The id of the part that is worked on.
    pub fn current(&self) -> Option<PartId> {
        self.part().map(Part::id)
    }

    /// An open part by its id.
    pub fn get(&self, id: PartId) -> Option<&Part> {
        self.parts.iter().find(|part| part.id() == id)
    }

    pub(crate) fn shown(&self) -> Result<&Part, Problem> {
        self.part().ok_or(Problem::NoPart)
    }

    /// All parts with something that isn't in a file.
    pub fn changed(&self) -> impl Iterator<Item = &Part> {
        self.parts.iter().filter(|part| part.is_unsaved())
    }

    pub(crate) fn part_mut(&mut self) -> Result<&mut Part, Problem> {
        self.parts.get_mut(self.active).ok_or(Problem::NoPart)
    }

    /// The part that is worked on, if it can be changed.
    pub(crate) fn writable(&mut self) -> Result<&mut Part, Problem> {
        self.part_mut().and_then(|part| if part.is_read_only() { Err(Problem::ReadOnly) } else { Ok(part) })
    }

    /// Works on another open part.
    pub fn show(&mut self, id: PartId) {
        // Nobody could let go of what is held in a part that isn't worked on.
        self.release();
        // Other parts may use the one that was worked on until now, so they get to know what it says.
        if let Some(part) = self.part() {
            self.publish(part.id());
        }
        if let Some(at) = self.parts.iter().position(|part| part.id() == id) {
            self.active = at;
        }
    }

    /// Selects something else.
    pub fn select(&mut self, selection: Selection) -> Result<(), Problem> {
        let part = self.part_mut()?;
        part.let_go();
        let old = &part.selection().points;
        part.last_point = selection.points.keys().rfind(|point| !old.contains_key(point)).copied().or(part.last_point);
        part.history.select(selection);
        part.follow_selection();
        // A tool may look at the selection.
        part.version += 1;
        Ok(())
    }

    /// Puts other lines in the place of those at some positions, as when somebody types. All positions are those before
    /// the change, and none is there twice.
    pub fn write(&mut self, changes: &[(Range<usize>, Vec<&str>)], step: Step) -> Result<(), Problem> {
        let part = self.part_mut()?;
        let before = part.document().clone();
        let splices = changes.iter().flat_map(|(at, texts)| before.splice(at.clone(), texts).changes);
        let edit = part.tied(splices.collect());
        // The other lines may have to wait for the next letter.
        let together = part.together.clone();
        self.edit(&edit, Select::Same, step)?;
        self.part_mut()?.together = together;
        Ok(())
    }

    /// Lets a line say something else.
    pub fn rewrite(&mut self, line: LineId, text: &str, step: Step) -> Result<(), Problem> {
        self.edit(&Change::Replace(line, text.to_owned()).into(), Select::Same, step)
    }

    /// The fonts that texts can have.
    pub fn fonts(&self) -> &Fonts {
        &self.fonts
    }

    /// Adds the font of a file, or tells that it can't be read.
    pub fn add_font(&mut self, name: &str, file: Vec<u8>) -> Result<(), Problem> {
        self.fonts.add(name, file).map_err(|_| Problem::NoFont)
    }

    /// Opens the file that the tool which is tried has made. The part with the tool stays as it is.
    pub fn open_made(&mut self) -> Result<PartId, Problem> {
        let answer = self.part().and_then(|part| part.answer());
        let made = answer.and_then(|answer| answer.output.file.clone()).ok_or(Problem::NothingSelected)?;
        let home = Home { layer: Layer::Project, path: made.path };
        if let Some(open) = self.find_open(&home.key()) {
            self.show(open);
        }
        self.create(home, Document::parse(&made.text))
    }

    /// Changes the part.
    pub(crate) fn edit(&mut self, edit: &Edit, select: Select, step: Step) -> Result<(), Problem> {
        let inserts_at_cursor = self.inserts_at_cursor;
        let part = self.writable()?;
        let says = |line: LineId, text: &str| part.document().line(line).is_some_and(|line| line.text() == text);
        let is_known = |change: &Change| match change {
            Change::Replace(line, text) => says(*line, text),
            Change::Reshape(line) => says(line.id(), line.text()),
            _ => false,
        };
        if edit.is_empty() || edit.changes.iter().all(is_known) {
            return Ok(());
        }
        // Edits are made from the part as it is now, so they always fit.
        let Ok(applied) = part.document().apply(edit) else { return Ok(()) };
        // The next new line goes below this one.
        if let Some(last) = applied.inserted.last().filter(|_| inserts_at_cursor) {
            part.cursor = Some((*last, 0));
        }
        let selection = part.selected_after(select, &applied.inserted);
        part.change(applied.document, selection, step);
        Ok(())
    }

    /// Which part is shown, and at which moment.
    pub fn now(&self) -> Option<(PartId, When)> {
        self.part().map(|part| (part.id(), part.history.when()))
    }

    /// Shows a file of the library in the part while somebody carries it over a view. Everything until
    /// [`Editor::put_down`] is one step for undo.
    pub fn carry(&mut self, name: &str, to: Vector<Decimal>) -> Result<(), Problem> {
        let (place, colour) = (self.place(), self.colour);
        let part = self.writable()?;
        let step = if part.carried.is_none() { Step::New } else { Step::Same };
        let start = part.carried.take().unwrap_or_else(|| part.document().clone());
        let placement = Placement { offset: to, ..Placement::IDENTITY };
        let reference = Reference { colour, placement, name: name.to_owned() };
        let Ok(applied) = start.apply(&Change::Insert(place, vec![reference.to_string()]).into()) else {
            return Ok(());
        };
        let selection = part.selected_after(Select::Added, &applied.inserted);
        part.change(applied.document, selection, step);
        part.carried = Some(start);
        Ok(())
    }

    /// Ends what [`Editor::carry`] began: the file stays where it is, or is taken away again.
    pub fn put_down(&mut self, stays: bool) {
        if let Ok(part) = self.part_mut()
            && part.carried.take().is_some()
            && !stays
        {
            part.travel(History::take_back);
        }
    }

    /// Shows what a tool would do with the settings it had last.
    pub fn try_tool(&mut self, viewing: &Viewing, tool: &'static Tool) -> Result<(), Problem> {
        let setup = self.begin(viewing, tool);
        let part = self.part_mut()?;
        part.trial = Some(Trial { tool, setup, outcome: None });
        part.version += 1;
        Ok(())
    }

    /// Leaves the tool that is tried.
    pub fn drop_tool(&mut self) {
        if let Ok(part) = self.part_mut() {
            part.trial = None;
        }
    }

    /// Which work is needed to know what the tool would do now. Nothing if no tool is tried or it is known.
    pub fn wanted(&self) -> Option<Work> {
        let part = self.part().filter(|part| part.trial().is_some() && part.outcome().is_none())?;
        Some(Work { part: part.id(), version: part.version })
    }

    /// The work that is [wanted](Editor::wanted).
    pub fn job(&self) -> Option<Job> {
        let (work, part) = (self.wanted()?, self.part()?);
        let trial = part.trial()?;
        let mut library = self.library.used_by(part.document());
        self.library.files().filter(|file| file.path.starts_with("p/")).for_each(|file| library.list(file.clone()));
        let font = trial.tool.fields.iter().find(|field| field.kind == Kind::Font);
        let font = font.and_then(|field| trial.setup.get(field.id));
        Some(Job {
            work,
            tool: trial.tool,
            setup: trial.setup.clone(),
            document: part.document().clone(),
            selection: part.selection().clone(),
            hidden: part.hidden().clone(),
            file: part.file().cloned(),
            library: Arc::new(library),
            fonts: font.map(|name| self.fonts.only(name)).unwrap_or_default(),
            palette: self.palette.clone(),
            place: self.place(),
        })
    }

    /// Takes the result of a [`Job`]. One that comes too late is left out.
    pub fn answer(&mut self, result: JobResult) -> Result<(), Problem> {
        let Ok(part) = self.get_mut(result.work.part) else { return Ok(()) };
        let version = part.version;
        let before = part.document().clone();
        let Some(trial) = part.trial.as_mut().filter(|_| version == result.work.version) else {
            tracing::debug!("a result came too late");
            return Ok(());
        };
        let answer = match result.output {
            Ok(output) => {
                let Ok(applied) = before.apply(&output.edit) else { return Ok(()) };
                let changed = applied.document.difference(&before).changed;
                let mut lines = changed.iter().filter_map(|line| applied.document.line(*line));
                if lines.any(|line| matches!(line.meaning(), Meaning::Faulty(Fault::TooFar))) {
                    Err(Refusal::Impossible("Something would become too large or too far away to be drawn".into()))
                } else {
                    let changed = changed.into_iter().collect();
                    Ok(Answer { output, document: applied.document, changed, added: applied.inserted })
                }
            }
            Err(refusal) => Err(refusal),
        };
        trial.outcome = Some((version, answer));
        Ok(())
    }

    /// Makes what the tool shows real.
    pub fn apply_tool(&mut self) -> Result<Answer, Problem> {
        let part = self.part_mut()?;
        let Some(outcome) = part.outcome().cloned() else { return Err(Problem::NothingSelected) };
        let answer = outcome?;
        if !answer.output.edit.is_empty() && part.is_read_only() {
            return Err(Problem::ReadOnly);
        }
        let selection = part.selected_after(answer.output.select.clone(), &answer.added);
        let colour = part.trial.take().and_then(|trial| trial.colour());
        let hidden = answer.output.hide.as_ref().map_or_else(
            || part.hidden().clone(),
            |hide| {
                let added = hide.added.iter().filter_map(|at| answer.added.get(*at));
                Selection::of_lines(hide.lines.iter().chain(added).copied())
            },
        );
        if answer.output.edit.is_empty() && hidden == *part.hidden() {
            // It has found something without changing it.
            self.select(selection)?;
        } else {
            part.become_like(Moment { document: answer.document.clone(), selection, hidden }, Step::New);
        }
        self.colour = colour.unwrap_or(self.colour);
        Ok(answer)
    }

    /// Lets a tool do its work at once, for one that is quick. One that is tried stays open.
    pub fn apply_now(&mut self, tool: &'static Tool, setup: Setup) -> Result<Answer, Problem> {
        tool.check(&setup)?;
        let tried = self.part_mut()?.trial.replace(Trial { tool, setup, outcome: None });
        let result = self.job().map(|job| job.run(&|_| {})).map_or(Ok(()), |result| self.answer(result));
        let answer = result.and_then(|()| self.apply_tool());
        self.part_mut()?.trial = tried;
        answer
    }
}
