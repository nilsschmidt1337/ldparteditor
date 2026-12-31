/// Commands of a group. Each one is a row: its name, its title, what it was called in the original program, its keys,
/// the group it belongs to if that is `in` another one, when it can be used, and its [`Action`].
macro_rules! table {
    ($group:ident; $(
        $id:literal $title:literal $formerly:tt $keys:tt $(in $other:ident)? $ready:expr, $action:expr;
    )*) => {
        pub(super) const COMMANDS: &[Command] = &[$(Command {
            id: $id,
            title: $title,
            formerly: &$formerly,
            group: table!(@ $group $($other)?),
            keys: &$keys,
            ready: $ready,
            action: $action,
        },)*];
    };
    (@ $group:ident) => { Group::$group };
    (@ $group:ident $other:ident) => { Group::$other };
}

/// Does something. Whatever becomes a [`Done`] can come of it.
macro_rules! does {
    ($run:expr) => {
        Do(|editor, viewing| {
            let run: fn(&mut crate::Editor, &mut crate::Viewing) -> Result<_, crate::Problem> = $run;
            Ok(run(editor, viewing)?.into())
        })
    };
}

/// Chooses one of several things: `|viewing| place => value`. Without a value it changes whether something is so.
macro_rules! choose {
    (|$viewing:ident| $place:expr) => {
        choose!(@ |$viewing| $place, $place = !$place)
    };
    (|$viewing:ident| $place:expr => $value:expr) => {
        choose!(@ |$viewing| $place == $value, $place = $value)
    };
    (@ |$viewing:ident| $is_on:expr, $change:expr) => {
        Choose {
            is_on: |$viewing| $is_on,
            choose: |_, $viewing| {
                $change;
                Ok(())
            },
        }
    };
}

/// What a command can be told, as settings of some type: what they say at first, if that isn't what is usual for them,
/// and what is done with them.
macro_rules! form {
    ($settings:ty, $run:expr) => {
        form!($settings, |_, _| <$settings>::default(), $run)
    };
    ($settings:ty, $usual:expr, $run:expr) => {
        Form {
            fields: <$settings>::FIELDS,
            usual: |editor, viewing| {
                let usual: fn(&crate::Editor, &crate::Viewing) -> $settings = $usual;
                usual(editor, viewing).write()
            },
            run: |editor, viewing, setup| {
                let run: fn(&mut crate::Editor, &mut crate::Viewing, $settings) -> Result<_, crate::Problem> = $run;
                Ok(run(editor, viewing, <$settings>::read(setup)?)?.into())
            },
        }
    };
}

/// The [`Command`] with this name, or the first one whose name begins like this if it ends in `-`. It doesn't compile
/// if there is none.
#[macro_export]
macro_rules! command {
    ($name:literal) => {
        const { $crate::Command::known($name) }
    };
}

/// Several commands by their names, see [`command!`](crate::command).
#[macro_export]
macro_rules! commands {
    [$($name:literal),* $(,)?] => {
        const { &[$($crate::Command::known($name)),*] }
    };
}

mod add;
mod clipboard;
mod edit;
mod file;
mod handles;
mod moving;
mod now;
mod pictures;
mod select;
mod text;
mod view;

use ldraw::Layer;
pub(crate) use text::show;
use tools::{Field, Setup, TOOLS, Tool, WrongSetting};

use crate::project::Renaming;
use crate::{Editor, Part, PartId, Problem, Viewing};

/// Something the user can do. Menus, buttons, search, keys, the command line and agents all use this one list, see
/// [`commands`].
#[derive(Clone, Copy)]
pub struct Command {
    /// Its lasting name.
    pub id: &'static str,
    /// What people read.
    pub title: &'static str,
    /// What it was called in the original program, to find it by.
    pub formerly: &'static [&'static str],
    /// What it belongs to.
    pub group: Group,
    /// The usual keys, for example `Ctrl+Shift+Z`.
    pub keys: &'static [&'static str],
    ready: fn(&Editor) -> Result<(), Problem>,
    action: Action,
}

/// What a [`Command`] belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Group {
    /// Parts, projects and their files.
    File,
    /// The program itself: its windows, settings, colours and help.
    Program,
    /// What is written. The keys of these count only while somebody writes in the text, and there before all others.
    Text,
    /// Changes in general.
    Edit,
    /// What is selected.
    Select,
    /// New shapes.
    Add,
    /// The handles, and moving with them.
    Handles,
    /// What is moved at the moment. The keys of these count only while something is, and there before all others.
    Moving,
    /// What is shown, and how.
    View,
    /// Tools that change the part.
    Tool,
}

#[derive(Clone, Copy, Debug)]
enum Action {
    /// Made by [`does!`].
    Do(fn(&mut Editor, &mut Viewing) -> Result<Done, Problem>),
    /// Only changes how the user looks at parts.
    Look(fn(&mut Viewing)),
    /// Chooses or switches something. See [`choose!`].
    Choose {
        is_on: fn(&Viewing) -> bool,
        choose: fn(&mut Editor, &mut Viewing) -> Result<(), Problem>,
    },
    /// Something that only the program around the editor can do.
    Page(&'static Request),
    /// Asks first.
    Ask(Form),
    /// Does it at once, but can be told more.
    With(Form),
    Try(&'static Tool),
}

/// What a command can be told before it does something. Made by [`form!`] from [`tools::settings!`].
#[derive(Clone, Copy, Debug)]
struct Form {
    fields: &'static [Field],
    /// What the fields say at first.
    usual: fn(&Editor, &Viewing) -> Setup,
    /// Gets a value for every field.
    run: fn(&mut Editor, &mut Viewing, &Setup) -> Result<Done, Problem>,
}

/// What came of a [`Command`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Done {
    /// What to tell the user, if it can't be seen anyway.
    pub message: Option<String>,
    /// What only the program around the editor can do.
    pub request: Option<Request>,
}

/// Something that needs files, a clipboard or another part of the system around the editor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// Ask for the settings of a command, see [`Command::fields`], and give them to [`Editor::run_with`].
    Ask(Command),
    /// Show something that lies over the page.
    Show(Screen),
    /// Let the user choose files and open them.
    Open,
    /// Write parts to their files.
    Save(Vec<PartId>),
    /// Give this text to other programs.
    Copy(String),
    /// Let the user choose a picture file and give it to [`Editor::use_picture`].
    ChoosePicture,
    /// Let the user choose a picture file and give it to [`Editor::embed_picture`].
    EmbedPicture,
    /// Write these pictures to files with these names.
    SavePictures(Vec<(String, Vec<u8>)>),
    /// Let the user see a length in every unit.
    ConvertUnits,
    /// Let the user change the colours of the views and the text.
    ChooseTones,
    /// Keep the arrangement of the page under a name.
    SaveLayout,
    /// Close a part, after asking about what isn't saved.
    Close(PartId),
    /// Give away a part with all files it needs, as an archive.
    Export {
        /// The part.
        part: PartId,
        /// How the archive is called, if somebody chose that.
        name: Option<String>,
    },
    /// Copy a part to the unofficial library.
    CopyToUnofficial(PartId, Copying),
    /// Begin a project with this name.
    NewProject(String),
    /// Give the project another name.
    RenameProject(String),
    /// Open the files that refer to a renamed one and give each to [`Editor::refer`]. The shown part stays the same.
    Refer(Renaming),
    /// Look again what is in the folders.
    Synchronise,
    /// Take a part that waits for its release, with all its files, to look at it.
    Review {
        /// Its file name.
        name: String,
        /// Whether its files are kept as a project.
        is_kept: bool,
    },
    /// Go back to the project from before the review.
    EndReview,
    /// Give a preference this value.
    Set(&'static str, String),
    /// Make a dark page light and a light one dark. Only the page knows what the device wants.
    SwitchLight,
    /// Give all preferences their usual values.
    ResetSettings,
    /// Write all settings to a file.
    SaveSettings,
    /// Read settings from a file, also from one of the original program.
    LoadSettings,
    /// Write the own colours to a file.
    SavePalette,
    /// Read own colours from a file.
    LoadPalette,
    /// Have so many own colours.
    ResizePalette(u8),
    /// Let the user choose a file with the definitions of all colours.
    ChooseColours,
    /// Use the colours of the library again.
    UsualColours,
    /// Let the user choose a folder for a layer, in place of what is there usually.
    ChooseFolder(Layer),
    /// Use the libraries that are there usually again.
    UsualLibraries,
    /// Keep the whole library on the device.
    KeepLibrary,
    /// Show the same parts in a second window.
    SecondWindow,
}

/// What can lie over the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    /// All settings.
    Settings,
    /// All commands with their keys, which can be changed.
    Keys,
    /// The most important keys on one page.
    Help,
    /// What this program is and who made it.
    About,
    /// What went wrong until now.
    Messages,
    /// Files and projects that were open before.
    Recent,
    /// All colours as a table.
    Colours,
}

tools::choice! {
    /// What goes to the unofficial library together with a part.
    pub enum Copying {
        /// Nothing.
        Alone = "nothing", "nothing else";
        /// All files it needs.
        WithNeeded = "needed", "the files it needs";
        /// All files it needs, and all that need it.
        WithRelated = "related", "the files it needs and those that need it";
    }
}

/// Nothing to tell, as one sees what it did.
impl From<()> for Done {
    fn from((): ()) -> Self {
        Self::default()
    }
}

impl From<Request> for Done {
    fn from(request: Request) -> Self {
        Self { message: None, request: Some(request) }
    }
}

impl From<String> for Done {
    fn from(message: String) -> Self {
        Self { message: Some(message), request: None }
    }
}

impl From<&str> for Done {
    fn from(message: &str) -> Self {
        message.to_owned().into()
    }
}

impl<T: Into<Self>> From<Option<T>> for Done {
    fn from(something: Option<T>) -> Self {
        something.map(Into::into).unwrap_or_default()
    }
}

/// Whether a name is this one, or its beginning up to a `-`.
const fn is_meant(name: &str, id: &str) -> bool {
    let (name, id) = (name.as_bytes(), id.as_bytes());
    let mut at = 0;
    while at < name.len() && at < id.len() && name[at] == id[at] {
        at += 1;
    }
    at == name.len() && (at == id.len() || name[at - 1] == b'-')
}

const fn always(_: &Editor) -> Result<(), Problem> {
    Ok(())
}

/// What has to be so in the part that is worked on, and what is wrong if it isn't.
fn needs(editor: &Editor, is_met: impl FnOnce(&Part) -> bool, or: Problem) -> Result<(), Problem> {
    if is_met(editor.part().ok_or(Problem::NoPart)?) { Ok(()) } else { Err(or) }
}

fn has_part(editor: &Editor) -> Result<(), Problem> {
    editor.part().map(drop).ok_or(Problem::NoPart)
}

fn has_selection(editor: &Editor) -> Result<(), Problem> {
    needs(editor, |part| !part.selection().is_empty(), Problem::NothingSelected)
}

fn has_lines(editor: &Editor) -> Result<(), Problem> {
    has_selection(editor)?;
    needs(editor, |part| !part.selection().lines.is_empty(), Problem::OnlyPoints)
}

const GROUPS: &[&[Command]] = &[
    file::COMMANDS,
    edit::COMMANDS,
    text::COMMANDS,
    clipboard::COMMANDS,
    select::COMMANDS,
    add::COMMANDS,
    handles::COMMANDS,
    moving::COMMANDS,
    pictures::COMMANDS,
    view::COMMANDS,
    now::COMMANDS,
];

/// Everything the user can do.
pub fn commands() -> impl Iterator<Item = Command> {
    GROUPS.iter().copied().flatten().copied().chain(TOOLS.iter().map(Command::of_tool))
}

/// It is the same command if it has the same name.
impl PartialEq for Command {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for Command {}

impl std::fmt::Debug for Command {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.debug_tuple("Command").field(&self.id).finish()
    }
}

impl Command {
    /// The one that tries a tool.
    pub const fn of_tool(tool: &'static Tool) -> Self {
        Self {
            id: tool.id,
            title: tool.title,
            formerly: tool.formerly,
            group: Group::Tool,
            keys: &[],
            ready: has_part,
            action: Action::Try(tool),
        }
    }

    /// Finds a command while the program is compiled, see [`command!`](crate::command).
    #[doc(hidden)]
    pub const fn known(name: &str) -> Self {
        let mut group = 0;
        while group < GROUPS.len() {
            let mut at = 0;
            while at < GROUPS[group].len() {
                if is_meant(name, GROUPS[group][at].id) {
                    return GROUPS[group][at];
                }
                at += 1;
            }
            group += 1;
        }
        let mut at = 0;
        while !is_meant(name, TOOLS[at].id) {
            at += 1;
        }
        Self::of_tool(&TOOLS[at])
    }

    /// The command with this name.
    pub fn named(id: &str) -> Result<Self, Problem> {
        commands().find(|command| command.id == id).ok_or_else(|| Problem::UnknownCommand(id.to_owned()))
    }

    /// Whether only the window that has the files and the past can do it, see [`Mirror`](crate::Mirror).
    pub fn needs_first_window(&self) -> bool {
        self.group == Group::File || matches!(self.id, "undo" | "redo")
    }

    /// Whether it would do something now, or what it lacks.
    pub fn check(&self, editor: &Editor) -> Result<(), Problem> {
        (self.ready)(editor)
    }

    /// Whether it would do something now.
    pub fn is_ready(&self, editor: &Editor) -> bool {
        self.check(editor).is_ok()
    }

    /// Whether what it switches or chooses is so, if it does that.
    pub fn is_on(&self, viewing: &Viewing) -> Option<bool> {
        if let Action::Choose { is_on, .. } = self.action { Some(is_on(viewing)) } else { None }
    }

    /// Whether it wants to know something before it does anything.
    pub const fn asks(&self) -> bool {
        matches!(self.action, Action::Ask(_))
    }

    /// The values it can be given.
    pub const fn fields(&self) -> &'static [Field] {
        match &self.action {
            Action::Do(_) | Action::Look(_) | Action::Choose { .. } | Action::Page(_) => &[],
            Action::Ask(form) | Action::With(form) => form.fields,
            Action::Try(tool) => tool.fields,
        }
    }

    /// The values it takes where it is given none.
    pub fn usual_setup(&self, editor: &Editor, viewing: &Viewing) -> Setup {
        match &self.action {
            Action::Ask(form) | Action::With(form) => (form.usual)(editor, viewing),
            Action::Try(tool) => editor.begin(viewing, tool),
            _ => Setup::new(),
        }
    }
}

impl Editor {
    /// Does what a command says. A tool only shows what it would do, see [`Editor::apply_tool`]. A command that has to
    /// know something asks for it, see [`Request::Ask`].
    pub fn run(&mut self, viewing: &mut Viewing, id: &str) -> Result<Done, Problem> {
        let command = Command::named(id)?;
        if command.asks() {
            return Ok(Request::Ask(command).into());
        }
        self.run_with(viewing, id, &Setup::new())
    }

    /// Does what a command says, with everything it has to know. What is missing in `values` has its usual value.
    pub fn run_with(&mut self, viewing: &mut Viewing, id: &str, values: &Setup) -> Result<Done, Problem> {
        tracing::debug!(id, "command");
        let command = Command::named(id)?;
        if let Some(id) = values.keys().find(|id| !command.fields().iter().any(|field| field.id == *id)) {
            return Err(WrongSetting::unknown(id).into());
        }
        viewing.travel(|viewing| self.act(viewing, command, values))
    }

    fn act(&mut self, viewing: &mut Viewing, command: Command, values: &Setup) -> Result<Done, Problem> {
        match command.action {
            Action::Do(run) => run(self, viewing),
            Action::Choose { choose, .. } => choose(self, viewing).map(Done::from),
            Action::Look(look) => {
                look(viewing);
                Ok(Done::default())
            }
            Action::Page(request) => Ok(request.clone().into()),
            Action::Ask(form) | Action::With(form) => {
                let mut setup = (form.usual)(self, viewing);
                setup.extend(values.clone());
                (form.run)(self, viewing, &setup)
            }
            Action::Try(tool) => {
                self.try_tool(viewing, tool)?;
                values.iter().try_for_each(|(field, value)| self.set(viewing, field, value))?;
                Ok(Done::default())
            }
        }
    }
}
