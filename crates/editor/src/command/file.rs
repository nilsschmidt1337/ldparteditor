use ldraw::{Kind, Layer};
use tools::Kind::{Switch, Text};
use tools::{SettingValue, Settings, choice, settings};

use super::Action::{Ask, Do, Page};
use super::{Command, Copying, Done, Form, Group, Request, Screen, always, has_lines, has_part, needs};
use crate::project::{extract, new_part};
use crate::settings::whole;
use crate::{Editor, Home, OwnColours, Part, Problem, Step, Viewing, WrongName};

table! {
    File;
    "new" "New part" ["New Part File"] ["Alt+N"] always, Ask(form!(New, new));
    "draft" "New draft" ["New Draft"] ["Alt+Shift+N"] always, does!(draft);
    "open" "Open" ["Open Part File", "Open DAT File"] ["Ctrl+O"] in Program always, Page(&Request::Open);
    "import" "Import an STL file" ["Open STL"] [] in Program always, Page(&Request::Open);
    "recent" "Open again" ["Last opened Files/Projects"] ["Alt+O"] in Program always,
        Page(&Request::Show(Screen::Recent));
    "save" "Save" [] ["Ctrl+S"] |editor| needs(editor, Part::is_changed, SAVED), does!(save);
    "save-as" "Save as" [] ["Ctrl+Shift+S"] has_part, Ask(form!(Place, present_place, save_as));
    "save-all" "Save everything" ["Save All"] ["Alt+Shift+S"] |editor| editor.changed().next().map(drop).ok_or(SAVED),
        does!(|editor, _| Ok(Request::Save(editor.changed().map(Part::id).collect())));
    "save-project" "Save the project" ["Save Project Or Selection"] [] |editor| in_project(editor).next().map(drop).ok_or(SAVED),
        does!(|editor, _| Ok(Request::Save(in_project(editor).map(Part::id).collect())));
    "export" "Save a copy with all its files" ["Save As ZIP"] [] has_part,
        does!(|editor, _| Ok(Request::Export { part: editor.shown()?.id(), name: None }));
    "rename" "Rename or move" ["Rename / Move"] ["Shift+F2"] has_part, Ask(form!(Place, present_place, rename));
    "revert" "Back to the saved version" ["Revert All Changes / Reload"] []
        |editor| needs(editor, |part| part.is_changed() && !part.is_new(), Problem::Nothing("saved version")), does!(|editor, _| {
            editor.revert(editor.shown()?.id())?;
            Ok("The part is as it was saved. Undo brings your changes back")
        });
    "close" "Close" ["Close", "Close tab"] ["Alt+W"] has_part,
        does!(|editor, _| Ok(Request::Close(editor.shown()?.id())));
    "next-part" "Next open part" [] ["Alt+PageDown"] in Program has_part, does!(|editor, _| step(editor, 1));
    "previous-part" "Previous open part" [] ["Alt+PageUp"] in Program has_part,
        does!(|editor, _| step(editor, editor.parts().len().saturating_sub(1)));
    "move-part-left" "Move this part to the left" [] ["Alt+Shift+PageUp"] has_part,
        does!(|editor, _| shift(editor, |at| at.saturating_sub(1)));
    "move-part-right" "Move this part to the right" [] ["Alt+Shift+PageDown"] has_part,
        does!(|editor, _| shift(editor, |at| at + 1));
    "subfile" "Subfile from the selection" ["Create a Subpart (from the selection in the 3D view)"] [] has_lines,
        Ask(form!(Subfile, usual_subfile, subfile));
    "compile-subfiles" "Blocks of subfiles to their files" ["Update/Compile Subfile Data"] [] has_part,
        does!(compile_subfiles);
    "copy-to-unofficial" "Copy to the unofficial library" ["Copy To Unofficial Library"] [] has_part,
        Ask(form!(Copy, |editor, _, Copy { with }| Ok(Request::CopyToUnofficial(editor.shown()?.id(), with))));
    "new-project" "New project" ["New Project"] [] always,
        Ask(form!(Project, |_, _, project| Ok(Request::NewProject(project.checked()?))));
    "open-project" "Open a project" ["Open Project"] [] in Program always, Page(&Request::Show(Screen::Recent));
    "rename-project" "Rename the project" ["Rename / Move"] [] always,
        Ask(form!(Project, |_, _, project| Ok(Request::RenameProject(project.checked()?))));
    "synchronise" "Look for changed files" ["Synchronise Folders / Editor Content"] ["Alt+R"] always,
        Page(&Request::Synchronise);
    "review" "Review someone's part" ["Part Review"] [] always, Ask(form!(Review, review));
    "end-review" "End the review" ["End Review"] [] always, Page(&Request::EndReview);
    "theme" "Light or dark" ["Theme"] [] in Program always, Page(&Request::SwitchLight);
    "settings" "Settings" ["Options"] ["Ctrl+,"] in Program always, Page(&Request::Show(Screen::Settings));
    "keys" "Keys" ["Shortkeys"] [] in Program always, Page(&Request::Show(Screen::Keys));
    "help" "The most important keys" ["Show Help (Infographic)", "Cheat sheet"] ["F1", "?"] in Program always,
        Page(&Request::Show(Screen::Help));
    "about" "About this program" ["Splash screen"] [] in Program always, Page(&Request::Show(Screen::About));
    "messages" "What went wrong" ["Show Error Logs"] [] in Program always, Page(&Request::Show(Screen::Messages));
    "save-settings" "Save the settings to a file" ["Save User Settings"] [] in Program always,
        Page(&Request::SaveSettings);
    "load-settings" "Load settings from a file" ["Load User Settings"] [] in Program always,
        Page(&Request::LoadSettings);
    "reset-settings" "Reset all settings" ["Reset All Settings On Restart"] [] in Program always,
        Page(&Request::ResetSettings);
    "colour-table" "Table of all colours" ["Show Colour Table"] [] in Program always,
        Page(&Request::Show(Screen::Colours));
    "save-palette" "Save the own colours to a file" ["Save Palette"] [] in Program always, Page(&Request::SavePalette);
    "load-palette" "Load own colours from a file" ["Load Palette"] [] in Program always, Page(&Request::LoadPalette);
    "resize-palette" "Number of own colours" ["Set Palette Size"] [] in Program always,
        Ask(form!(PaletteSize, |_, _, PaletteSize { size }| Ok(Request::ResizePalette(size))));
    "reset-palette" "Usual own colours" ["Reset Palette"] [] in Program always,
        does!(|_, _| Ok(Request::Set("palette", OwnColours::default().write())));
    "choose-colours" "Use another colour file" ["Select ldconfig.ldr"] [] in Program always,
        Page(&Request::ChooseColours);
    "usual-colours" "Use the official colours" ["Download ldconfig.ldr"] [] in Program always,
        Page(&Request::UsualColours);
    "project-folder" "Work in a folder of this device" ["Authoring folder"] [] in Program always,
        Page(&Request::ChooseFolder(Layer::Project));
    "unofficial-folder" "Choose the folder of the unofficial library" ["Unofficial folder"] [] in Program always,
        Page(&Request::ChooseFolder(Layer::Unofficial));
    "official-folder" "Choose the folder of the official library" ["LDraw folder"] [] in Program always,
        Page(&Request::ChooseFolder(Layer::Official));
    "usual-libraries" "Use the usual libraries again" [] [] in Program always, Page(&Request::UsualLibraries);
    "keep-library" "Keep the whole library on this device" [] [] in Program always, Page(&Request::KeepLibrary);
    "second-window" "Second window" ["Open Text Editor Window"] [] in Program has_part, Page(&Request::SecondWindow);
}

choice! {
    /// What a file is, in the order of [`Kind::ALL`].
    pub enum What {
        Part = "part", "Part";
        Subpart = "subpart", "Subpart";
        Primitive = "primitive", "Primitive";
        FinePrimitive = "fine-primitive", "Primitive with 48 segments";
        CoarsePrimitive = "coarse-primitive", "Primitive with 8 segments";
    }
}

const FOLDER: &str = "It decides the folder and what the header says.";

settings! {
    /// The file that a part belongs to.
    pub struct Place {
        kind: What = What::Part, "What it is", What::KIND, FOLDER;
        name: String = String::new(), "File name", Text, "";
    }
}

settings! {
    /// A part that doesn't exist yet.
    pub struct New {
        kind: What = What::Part, "What it is", What::KIND, FOLDER;
        name: String = String::new(), "File name", Text, "";
        title: String = String::new(), "What people call it", Text, "The first line, for example “Brick 2 x 4”.";
    }
}

settings! {
    /// The file for the selection.
    pub struct Subfile {
        kind: What = What::Subpart, "What it is", What::KIND, "";
        name: String = String::new(), "File name", Text, "";
        cut: bool = true, "Use it in place of the selection", Switch, "";
    }
}

settings! {
    /// What is copied.
    pub struct Copy {
        with: Copying = Copying::WithNeeded, "Together with", Copying::KIND, "";
    }
}

settings! {
    /// How a project is called.
    pub struct Project {
        name: String = String::new(), "Name of the project", Text, "";
    }
}

settings! {
    /// Which part to look at.
    pub struct Review {
        name: String = String::new(), "Name of the part", Text,
            "It is taken from the parts that wait for their release at LDraw.org.";
        keep: bool = true, "Keep its files as a project", Switch, "";
    }
}

settings! {
    /// How many own colours there are.
    pub struct PaletteSize {
        size: u8 = 17, "How many", whole(1, OwnColours::MOST as u32), "";
    }
}

/// What lacks if everything is saved.
const SAVED: Problem = Problem::Nothing("change to save");

fn in_project(editor: &Editor) -> impl Iterator<Item = &Part> {
    editor.changed().filter(|part| part.home().layer == Layer::Project)
}

/// The place in the project for a file. A name without the ending of a part gets the usual one.
fn home(kind: What, name: &str) -> Result<Home, Problem> {
    let name = name.trim();
    let is_whole = [".dat", ".ldr"].iter().any(|ending| name.to_ascii_lowercase().ends_with(ending));
    let ending = if name.is_empty() || is_whole { "" } else { ".dat" };
    let name = format!("{name}{ending}");
    crate::check_name(&name)?;
    Ok(Home::new(Layer::Project, Kind::ALL[kind as usize], &name))
}

/// The place of a file that isn't in any project, like that of a part. The user chooses its folder when it is written.
fn beside(part: &Part, home: &Home) -> Home {
    if home.name().eq_ignore_ascii_case(part.name()) {
        return part.home().clone();
    }
    Home { layer: Layer::Beside, path: home.name().to_owned() }
}

/// The name and the kind that a part has now.
fn present_place(editor: &Editor, _: &Viewing) -> Place {
    let place = |part: &Part| Place { kind: What::ALL[part.home().kind() as usize], name: part.name().to_owned() };
    editor.part().map(place).unwrap_or_default()
}

fn usual_subfile(editor: &Editor, _: &Viewing) -> Subfile {
    let name = editor.part().map_or("", Part::name);
    let name = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    Subfile { name: format!("{name}s01.dat"), ..Subfile::default() }
}

impl Project {
    /// Its name, if it can have that.
    fn checked(&self) -> Result<String, Problem> {
        let name = self.name.trim();
        crate::check_name(name)?;
        // These are the folders inside of a project.
        if ["parts", "s", "p", "48", "8"].contains(&&*name.to_ascii_lowercase()) {
            return Err(WrongName::NotAllowed(name.to_owned()).into());
        }
        Ok(name.to_owned())
    }
}

fn new(editor: &mut Editor, _: &mut Viewing, New { kind, name, title }: New) -> Result<(), Problem> {
    let home = home(kind, &name)?;
    let document = new_part(&editor.author, home.kind(), home.name(), title.trim());
    editor.create(home, document).map(drop)
}

fn draft(editor: &mut Editor, _: &mut Viewing) -> Result<(), Problem> {
    let home = editor.free_draft().ok_or(Problem::Nothing("free name"))?;
    let document = new_part(&editor.author, Kind::Part, home.name(), "");
    editor.create(home, document).map(drop)
}

fn save(editor: &mut Editor, _: &mut Viewing) -> Result<Request, Problem> {
    let part = editor.shown()?;
    // Nobody has chosen the name of a draft.
    Ok(if part.is_draft() { Request::Ask(command!("save-as")) } else { Request::Save(vec![part.id()]) })
}

fn save_as(editor: &mut Editor, _: &mut Viewing, Place { kind, name }: Place) -> Result<Request, Problem> {
    let (part, name) = (editor.shown()?, name.trim());
    let id = part.id();
    if name.to_ascii_lowercase().ends_with(".zip") {
        return Ok(Request::Export { part: id, name: Some(name.to_owned()) });
    }
    let mut home = home(kind, name)?;
    if part.home().layer == Layer::Beside {
        home = beside(part, &home);
    }
    let is_same = home.key().path == part.home().key().path;
    let id = if is_same && !part.is_read_only() {
        id
    } else if is_same || part.is_new() {
        editor.rename(id, home).map(|_| id)?
    } else {
        editor.copy_as(id, home)?
    };
    Ok(Request::Save(vec![id]))
}

fn rename(editor: &mut Editor, _: &mut Viewing, Place { kind, name }: Place) -> Result<Done, Problem> {
    let (part, mut home) = (editor.shown()?, home(kind, &name)?);
    let mut follows = "The file follows when you save";
    match part.home().layer {
        // A page can only write where the user said so, and never take a file away from there.
        Layer::Beside => {
            (home, follows) = (beside(part, &home), "Choose where it goes when you save. The old file stays")
        }
        Layer::Unofficial => home.layer = Layer::Unofficial,
        Layer::Project | Layer::Official => {}
    }
    let renaming = editor.rename(part.id(), home)?;
    if renaming.users.is_empty() {
        return Ok(follows.into());
    }
    let users = renaming.users.iter().map(|user| user.path.rsplit('/').next().unwrap_or_default());
    let message =
        format!("{follows}. Save these too, as they use its new name now: {}", users.collect::<Vec<_>>().join(", "));
    Ok(Done { message: Some(message), request: Some(Request::Refer(renaming)) })
}

fn step(editor: &mut Editor, by: usize) -> Result<(), Problem> {
    let next = (editor.active + by) % editor.parts().len().max(1);
    if let Some(id) = editor.parts().get(next).map(Part::id) {
        editor.show(id);
    }
    Ok(())
}

fn shift(editor: &mut Editor, to: fn(usize) -> usize) -> Result<(), Problem> {
    editor.move_part(editor.shown()?.id(), to(editor.active));
    Ok(())
}

fn subfile(editor: &mut Editor, _: &mut Viewing, Subfile { kind, name, cut }: Subfile) -> Result<(), Problem> {
    let (part, home) = (editor.shown()?, home(kind, &name)?);
    let id = part.id();
    let extracted = extract(part.document(), &part.selection().lines, &editor.author, home.kind(), home.name())?;
    editor.create(home, extracted.document)?;
    if cut { editor.edit_part(id, &extracted.edit, Step::New) } else { Ok(()) }
}

/// Every file of a block is opened or gets its new content, but nothing is saved.
fn compile_subfiles(editor: &mut Editor, _: &mut Viewing) -> Result<String, Problem> {
    let (count, wrong) = editor.update_subfiles(true)?;
    let lines = wrong.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ");
    let wrong = match (count, lines.as_str()) {
        (0, "") => return Err(Problem::Nothing("changed block of a subfile")),
        (_, "") => String::new(),
        (_, lines) => format!(". The blocks in these lines can't be read: {lines}"),
    };
    Ok(format!("{} updated, not saved yet{wrong}", tools::counted(count, "subfile", "subfiles")))
}

fn review(_: &mut Editor, _: &mut Viewing, Review { name, keep }: Review) -> Result<Request, Problem> {
    let name = name.trim().to_lowercase().replace('\\', "/");
    let name = name.rsplit('/').next().unwrap_or_default();
    let name = name.strip_suffix(".dat").unwrap_or(name);
    crate::check_name(name)?;
    let name = format!("{name}.dat");
    if name.len() > 64 {
        return Err(WrongName::NotAllowed(name).into());
    }
    Ok(Request::Review { name, is_kept: keep })
}
