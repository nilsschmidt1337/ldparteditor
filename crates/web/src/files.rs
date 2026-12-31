//! Opening, saving and closing parts, wherever their files are.

use std::collections::BTreeSet;
use std::sync::Arc;

use dioxus::prelude::{ReadableExt, WritableExt};
use editor::{
    Copying, Editor, Errand, Home, News, Part, PartId, Problem, Recent, Renaming, Saved, Saving, Shelves, command,
    file_content, read_stl, shortcut_target, uses,
};
use ldraw::{Document, FileKey, Found, Kind, Layer, Library};
use store::{LARGEST, StoreError, entries};
use tools::counted;
use wasm_bindgen::JsValue;
use web_sys::{FileSystemFileHandle, FileSystemHandle, FileSystemHandleKind};

use crate::app::App;
use crate::device::{self, Chosen};
use crate::folder::{Folder, Picked, Place};
use crate::window;

/// The files that can be opened.
pub const ENDINGS: &str = ".dat,.zip,.stl,.lnk";

/// The lines of a file that somebody opens.
fn text(content: &[u8]) -> Result<Document, StoreError> {
    Document::open(content).ok_or_else(|| StoreError::Failed("This is no text file".into()))
}

impl App {
    /// The name of a part that is open.
    fn name(self, part: PartId) -> String {
        self.editor.peek().get(part).map_or("", Part::name).to_owned()
    }

    /// Lets the user choose files and opens them.
    pub async fn open(self) {
        if let Some(files) = self.report(device::pick(ENDINGS, true).await) {
            self.open_given(&files).await;
        }
    }

    /// Lets the user choose one file.
    pub async fn choose(self, endings: &str) -> Option<Chosen> {
        Chosen::read(&self.report(device::pick(endings, false).await)?).pop()
    }

    /// Opens files that the user chose, dropped or opened with this program, as the browser gives them.
    pub async fn open_given(self, files: &JsValue) {
        if window::gives(self, files) {
            return;
        }
        for file in Chosen::read(files) {
            self.open_chosen(file).await;
        }
        // Only one can be the project.
        if let Some(folder) = device::folders_in(files).pop() {
            self.take_folder(folder).await;
        }
    }

    async fn open_chosen(self, file: Chosen) {
        let name = file.name.clone();
        self.report_as(&name, self.open_one(file).await);
    }

    async fn open_one(mut self, file: Chosen) -> Result<(), StoreError> {
        let (stem, ending) = file.name.rsplit_once('.').unwrap_or((&file.name, ""));
        match ending.to_ascii_lowercase().as_str() {
            "stl" => {
                let name = format!("{stem}.dat");
                let imported = read_stl(&file.content, &name, &self.settings.peek().author);
                let imported = imported.map_err(|wrong| StoreError::Failed(wrong.to_string()))?;
                let summary = imported.summary();
                self.editor.write().create(Home::new(Layer::Project, Kind::Part, &name), imported.document)?;
                self.say(summary);
                Ok(())
            }
            "zip" => self.open_archive(&file.content).await,
            // A page can't follow it.
            "lnk" => {
                let target = shortcut_target(&file.content).unwrap_or_default();
                Err(StoreError::Failed(format!("This is a shortcut. Open the file itself: {target}")))
            }
            "dat" | "ldr" | "txt" => self.open_part(file).await,
            _ => Err(StoreError::Failed("This program opens .dat, .zip and .stl files".into())),
        }
    }

    async fn open_part(self, file: Chosen) -> Result<(), StoreError> {
        let document = text(&file.content)?;
        let home = match file.handle {
            Some(handle) => match self.place_of(&handle).await {
                Some(home) => home,
                None => Home { layer: Layer::Beside, path: Picked::add(&file.name, &handle).await },
            },
            // This browser can't write into it, so the project gets a copy.
            None => {
                let home = Home::new(Layer::Project, kind_of(&document), &file.name);
                if !self.write_files(&[(home.clone(), file.content)], "The project").await? {
                    return Ok(());
                }
                home
            }
        };
        self.shelves.peek().note(&home);
        self.show_file(home, document);
        Ok(())
    }

    /// The place of a chosen file, if it is in one of the folders.
    async fn place_of(self, file: &FileSystemFileHandle) -> Option<Home> {
        let shelves = self.places().await;
        for (layer, place) in shelves.all() {
            if let Place::Folder(Folder(folder)) = place
                && let Ok(Some(path)) = device::path_in(folder, file).await
            {
                return Some(Home { layer, path });
            }
        }
        None
    }

    /// Shows a part that is in a file and notes that it was open.
    fn show_file(mut self, home: Home, document: Document) {
        self.note_recent(&home);
        self.editor.write().open_at(home, document);
    }

    fn note_recent(mut self, home: &Home) {
        // What goes when the page is closed can't be opened again.
        if !matches!(self.shelves.peek().writable(home.layer), Some(Place::Memory(_))) {
            let project = self.editor.peek().project.clone();
            self.settings.write().note_recent(Recent::File(project, home.clone()));
        }
    }

    /// Writes files after asking about those that are there with other content. Says whether the user wants that.
    pub async fn write_files(mut self, files: &[(Home, Vec<u8>)], place: &str) -> Result<bool, StoreError> {
        let shelves = self.places().await;
        let replaced: Vec<Home> = shelves.replaced(files).await.into_iter().cloned().collect();
        let Some(kept) = self.choose_kept(&replaced, place).await else { return Ok(false) };
        let files: Vec<_> = files.iter().filter(|(home, _)| !kept.contains(home)).collect();
        for (home, content) in &files {
            shelves.write(home, content).await?;
        }
        let parts = files.iter().map(|(home, content)| (home.key(), content));
        let parts = parts.filter(|(file, _)| file.path.ends_with(".dat"));
        let rewritten = parts.map(|(file, content)| (file, Document::read(content))).collect();
        self.editor.write().note_news(&News { rewritten, ..News::default() });
        self.follow(&shelves).await;
        Ok(true)
    }

    /// Asks which of the files that are there already stay as they are. Nothing if the user doesn't go on at all.
    async fn choose_kept(self, there: &[Home], place: &str) -> Option<Vec<Home>> {
        const TITLE: &str = "Replace files?";
        let names: Vec<&str> = there.iter().map(Home::name).collect();
        let text = format!("{place} has these with other content: {}", names.join(", "));
        match there {
            [] => return Some(Vec::new()),
            [_] => return (self.ask(TITLE, text, &["Replace", "Cancel"]).await? == 0).then(Vec::new),
            _ => match self.ask(TITLE, text, &["Replace all", "Choose", "Cancel"]).await? {
                0 => return Some(Vec::new()),
                1 => {}
                _ => return None,
            },
        }
        let mut kept = Vec::new();
        for (at, home) in there.iter().enumerate() {
            let text = format!("{} of {}: {place} has {} with other content.", at + 1, there.len(), home.name());
            match self.ask(TITLE, text, &["Replace", "Keep it", "Cancel"]).await? {
                0 => {}
                1 => kept.push(home.clone()),
                _ => return None,
            }
        }
        Some(kept)
    }

    /// Takes an archive into the project and opens what no other file in it needs.
    async fn open_archive(self, archive: &[u8]) -> Result<(), StoreError> {
        let mut files = Vec::new();
        for entry in entries(archive, LARGEST)? {
            let (path, name) = (entry.path.to_lowercase(), entry.path.rsplit('/').next().unwrap_or(&entry.path));
            if path.ends_with(".dat") {
                let content = entry.content()?;
                let document = text(&content).map_err(|wrong| StoreError::Failed(format!("{name}: {wrong}")))?;
                let kind = Kind::of_path(&path).unwrap_or_else(|| kind_of(&document));
                files.push((Home::new(Layer::Project, kind, name), content));
            } else if path.ends_with(".png") {
                files.push((Home::picture(Layer::Project, name), entry.content()?));
            }
        }
        if files.is_empty() {
            return Err(StoreError::Failed("There are no parts in this archive".into()));
        }
        if !self.write_files(&files, "The project").await? {
            return Ok(());
        }
        let library = self.editor.peek().library().clone();
        let parts = files.into_iter().filter_map(|(home, _)| Some((library.document(&home.key())?.clone(), home)));
        let parts: Vec<(Document, Home)> = parts.collect();
        let used = |(document, home): &(Document, Home)| {
            let own = home.key();
            uses(&library, document).filter(|file| *file != own).collect::<Vec<_>>()
        };
        let used: BTreeSet<FileKey> = parts.iter().flat_map(used).collect();
        let shown = parts.into_iter().filter(|(_, home)| !used.contains(&home.key()));
        shown.for_each(|(document, home)| self.show_file(home, document));
        Ok(())
    }

    /// Opens a file of a project or a library.
    pub async fn open_file(mut self, file: FileKey) {
        let open = self.editor.peek().find_open(&file);
        if let Some(open) = open {
            return self.editor.write().show(open);
        }
        if window::asks(self, || Errand::Open(file.clone())) {
            return;
        }
        let shelves = self.places().await;
        let name = file.path.rsplit('/').next().unwrap_or_default();
        let document = shelves.read(&file).await.and_then(|content| text(&content));
        if let Some(document) = self.report_as(name, document) {
            self.show_file(shelves.home(&file), document);
        }
    }

    /// Lets all files that refer to a renamed one use its new name.
    pub async fn refer(mut self, renaming: &Renaming) {
        let shown = self.editor.peek().current();
        for user in &renaming.users {
            if self.editor.peek().find_open(user).is_none() {
                self.open_file(user.clone()).await;
            }
            let open = self.editor.peek().find_open(user);
            if let Some(open) = open {
                self.change(|editor| editor.refer(open, renaming));
            }
        }
        if let Some(shown) = shown {
            self.editor.write().show(shown);
        }
    }

    /// Opens a file again that was open before, wherever it was. One of a project is opened there.
    pub async fn open_again(mut self, project: String, home: Home) {
        if window::asks(self, || Errand::OpenAgain(project.clone(), home.clone())) {
            return;
        }
        if home.layer == Layer::Project && project != self.editor.peek().project {
            self.switch_project(project.clone()).await;
            if self.editor.peek().project != project {
                return;
            }
        }
        let shelves = self.places().await;
        let content = match Picked::file(&home.path).await {
            Some(file) if home.layer == Layer::Beside => {
                // The press that led here lets the browser ask.
                if !device::is_allowed(&file, true).await {
                    return;
                }
                device::read(&file).await.map_err(Into::into)
            }
            _ => shelves.read(&home.key()).await,
        };
        match content.and_then(|content| text(&content)) {
            Ok(document) => self.show_file(home, document),
            Err(StoreError::Missing(_)) => {
                self.say(format!("{} isn't there any more", home.label()));
                self.settings.write().forget_recent(&Recent::File(project, home));
            }
            Err(error) => self.fail(format!("{}: {error}", home.label())),
        }
    }

    /// Opens the file that a line of a part names.
    pub async fn open_reference(self, name: String) {
        self.places().await;
        let found = self.editor.peek().library().find(&name);
        match found {
            Found::Here(file, _) | Found::NotLoaded(file) => self.open_file(file).await,
            Found::Missing => self.say(Problem::NoFile(name).to_string()),
        }
    }

    /// Lets the user decide about a change that the views show and that isn't made. Says whether to go on.
    async fn settle_tool(mut self, part: PartId) -> bool {
        let Some(tool) = self.editor.peek().get(part).and_then(Part::pending) else { return true };
        self.editor.write().show(part);
        let title = format!("Apply “{}” first?", tool.title);
        let text = "The picture shows a preview. It isn't in the part yet.";
        match self.ask(&title, text, &["Apply it", "Leave it out", "Cancel"]).await {
            Some(0) => self.change(Editor::apply_tool).is_some(),
            Some(1) => {
                self.editor.write().drop_tool();
                true
            }
            _ => false,
        }
    }

    /// Writes parts to their files, after asking about what a tool shows of them. Says whether all of them are saved.
    pub async fn save(self, parts: Vec<PartId>) -> bool {
        for part in &parts {
            if !self.settle_tool(*part).await {
                return false;
            }
        }
        self.write_parts(parts).await
    }

    /// Writes parts as they are to their files, with a question wherever something could get lost. One that can't be
    /// saved keeps none of the others from it. Says whether all of them are saved.
    pub async fn write_parts(mut self, parts: Vec<PartId>) -> bool {
        let (mut texts, mut left) = (Vec::new(), Vec::new());
        for part in &parts {
            let is_draft = self.editor.peek().get(*part).is_some_and(Part::is_draft);
            let is_saved = if is_draft {
                // Nobody has chosen its name yet.
                self.editor.write().show(*part);
                match self.fill(command!("save-as")).await {
                    Some(done) => Box::pin(self.finish(done)).await,
                    None => false,
                }
            } else {
                let saved = self.save_one(*part).await;
                let text = self.report_as(&format!("{} isn't saved", self.name(*part)), saved).flatten();
                texts.extend(text.clone());
                text.is_some()
            };
            if !is_saved {
                left.push(self.name(*part));
            }
        }
        match parts.len() {
            // Whoever saves a single one knows why it isn't, or was told.
            0 | 1 => texts.into_iter().for_each(|text| self.say(text)),
            _ if !left.is_empty() => self.say(format!("Not saved: {}", left.join(", "))),
            count => self.say(format!("Saved {count} parts")),
        }
        left.is_empty()
    }

    /// Writes a part to its file, and gives what to tell about it. Nothing if the user doesn't want to.
    async fn save_one(mut self, part: PartId) -> Result<Option<String>, StoreError> {
        let mut replaced = Vec::new();
        // Where the user has just put it, by a window that has asked about what is there.
        let mut chosen = None;
        loop {
            let Some(saving) = self.editor.peek().saving(part) else { return Ok(Some("Saved".into())) };
            let saving = saving.anyway(replaced.iter().cloned());
            let shelves = self.places().await;
            if shelves.writable(saving.home.layer).is_none() {
                if saving.home.layer == Layer::Project {
                    return Err(StoreError::Failed("There is no project yet".into()));
                }
                let text = "Files of the library stay as they are. The project gets a version of its own.";
                if self.ask("Take it into the project?", text, &["Take it", "Cancel"]).await != Some(0) {
                    return Ok(None);
                }
                self.editor.write().rename(part, Home { layer: Layer::Project, path: saving.home.path })?;
                continue;
            }
            if saving.needs_place() && chosen.as_ref() != Some(&saving.home) {
                let Some(path) = Picked::choose(saving.home.name(), saving.old()).await? else { return Ok(None) };
                let home = Home { layer: Layer::Beside, path };
                shelves.note(&home);
                if let Ok(there) = shelves.read(&home.key()).await {
                    replaced.push(Document::read(&there));
                }
                self.editor.write().rename(part, home.clone())?;
                chosen = Some(home);
                continue;
            }
            let (home, there) = match shelves.save(&saving).await {
                Ok(Saved::Written) => {
                    let is_first = self.editor.peek().get(part).is_some_and(Part::is_new) || saving.old().is_some();
                    self.editor.write().note_written(&saving);
                    if let Some(old) = saving.old() {
                        let project = self.editor.peek().project.clone();
                        self.settings.write().forget_recent(&Recent::File(project, old.clone()));
                    }
                    self.note_recent(&saving.home);
                    return Ok(Some(self.told_place(&saving, &shelves, is_first)));
                }
                Ok(Saved::Changed(home, there)) => (home, there),
                // The allowance ends with the page. Another press can renew it.
                Err(StoreError::Forbidden(_)) if self.allow(&saving.home, &shelves).await => continue,
                Err(error) => return Err(error),
            };
            // It may have been saved by itself meanwhile.
            if self.editor.peek().saving(part).is_some_and(|saving| saving.may_replace(&home, &there)) {
                continue;
            }
            let (name, is_own) = (home.name(), saving.is_own(&home));
            let (title, text, answers): (_, _, &[&str]) = if is_own {
                let text = "Another program has written the file since you opened it.";
                (format!("{name} was changed elsewhere"), text, &["Keep mine", "Take the other version", "Cancel"])
            } else {
                let text = "There is a file with this name and other content.";
                (format!("Replace {name}?"), text, &["Replace", "Cancel"])
            };
            match self.ask(&title, text, answers).await {
                Some(0) => replaced.push(there),
                Some(1) if is_own => {
                    let taken = self.change(|editor| {
                        editor.note_saved(part, home, there);
                        editor.revert(part)
                    });
                    return Ok(taken.map(|()| "This is the other version".into()));
                }
                _ => return Ok(None),
            }
        }
    }

    /// What to say about a part that was written: also where it is, if that is new, and what else there is of it.
    fn told_place(self, saving: &Saving, shelves: &Shelves<Place>, is_first: bool) -> String {
        let name = saving.home.name();
        if matches!(shelves.writable(saving.home.layer), Some(Place::Memory(_))) {
            device::download(name, &file_content(&saving.document));
            return format!("{name} is with your downloads. This browser keeps no files here");
        }
        match saving.old() {
            _ if !is_first => "Saved".into(),
            Some(old) if old.layer == Layer::Beside => format!("Saved as {name}. {} is still there", old.name()),
            _ => format!("Saved as {name} in {}", self.place_name(&saving.home)),
        }
    }

    /// How people call the place of a file.
    pub fn place_name(self, home: &Home) -> String {
        match home.layer {
            Layer::Beside => "a folder of this device".into(),
            Layer::Project => self.editor.peek().project.clone(),
            Layer::Unofficial => "the unofficial library".into(),
            Layer::Official => "the official library".into(),
        }
    }

    /// Whether saving a part needs nobody: it has a file, and that stays when the page is closed.
    pub fn saves_alone(self, part: &Part) -> bool {
        let shelves = self.shelves.peek();
        let is_lasting = !matches!(shelves.writable(part.home().layer), Some(Place::Memory(_)));
        is_lasting && !part.is_draft() && (part.home().layer != Layer::Beside || part.saved() == Some(part.home()))
    }

    /// Asks the browser to let this program use the place of a file again. Says no if it isn't about that.
    async fn allow(self, home: &Home, shelves: &Shelves<Place>) -> bool {
        let handle: Option<FileSystemHandle> = match shelves.writable(home.layer) {
            Some(Place::Folder(Folder(folder))) => Some(folder.clone().into()),
            Some(Place::Picked(_)) => Picked::file(&home.path).await.map(Into::into),
            _ => None,
        };
        let Some(handle) = handle else { return false };
        !device::is_allowed(&handle, false).await && self.allow_again(&handle).await
    }

    /// Whether a folder or a file may be used, after asking if it was allowed before. The press on the answer is what
    /// the browser wants to see.
    pub async fn allow_again(self, handle: &FileSystemHandle) -> bool {
        let what = if handle.kind() == FileSystemHandleKind::Directory { "folder" } else { "file" };
        let title = format!("Use the {what} “{}” again?", handle.name());
        let text = "The browser forgets it when the page is closed.";
        device::is_allowed(handle, false).await
            || self.ask(&title, text, &["Allow", "Cancel"]).await == Some(0) && device::is_allowed(handle, true).await
    }

    /// Asks what to do with parts that aren't saved, one after the other. The files of a review go without a question.
    /// Says whether to go on.
    pub async fn settle(self, parts: &[PartId]) -> bool {
        for part in parts {
            if !self.settle_tool(*part).await {
                return false;
            }
            let is_unsaved = self.editor.peek().get(*part).is_some_and(Part::is_unsaved);
            if !is_unsaved || self.is_reviewed(*part) {
                continue;
            }
            let title = format!("Save changes to {}?", self.name(*part));
            match self.ask(&title, "Without saving they are gone.", &["Save", "Don't save", "Cancel"]).await {
                Some(0) if Box::pin(self.save(vec![*part])).await => {}
                Some(1) => {}
                _ => return false,
            }
        }
        true
    }

    /// Closes a part, after asking about what isn't saved.
    pub async fn close(mut self, part: PartId) -> bool {
        if window::asks(self, || Errand::Close(part)) {
            return true;
        }
        let may_close = self.settle(&[part]).await;
        if may_close {
            self.editor.write().close(part);
        }
        may_close
    }

    /// A part to give away, and the files around it. Nothing if the user changed their mind.
    async fn given(self, part: PartId) -> Option<(Home, Document, Arc<Library>)> {
        if !self.settle_tool(part).await {
            return None;
        }
        let editor = self.editor.peek();
        let part = editor.get(part)?;
        Some((part.home().clone(), part.document().clone(), Arc::clone(editor.library())))
    }

    /// Gives the user a part with everything it needs, in an archive with this name. Without one, a part that needs
    /// nothing else stays a single file.
    pub async fn export(self, part: PartId, name: Option<String>) {
        let Some((home, document, library)) = self.given(part).await else { return };
        let shelves = self.places().await;
        let archive = shelves.archive(&library, &home, &document).await;
        let (name, content) = match name {
            Some(name) => (name, archive.content),
            None if archive.files == 1 => (home.name().to_owned(), file_content(&document)),
            None => (format!("{}.zip", home.name().trim_end_matches(".dat")), archive.content),
        };
        device::download(&name, &content);
        let missing: Vec<&str> = archive.missing.keys().map(String::as_str).collect();
        if missing.is_empty() {
            self.say(format!("{name} is with your downloads"));
        } else {
            self.fail(format!("{name} is with your downloads, but these files don't exist: {}", missing.join(", ")));
        }
    }

    /// Copies a part to the unofficial library.
    pub async fn copy_to_unofficial(self, part: PartId, with: Copying) {
        let Some((home, document, library)) = self.given(part).await else { return };
        let shelves = self.places().await;
        let copies = shelves.copies(&library, &home, &document, with).await;
        if self.report(self.write_files(&copies, "The unofficial library").await) == Some(true) {
            self.say(format!("{} copied to the unofficial library", counted(copies.len(), "file", "files")));
        }
    }
}

/// What the header of a part says it is.
fn kind_of(document: &Document) -> Kind {
    document.lines().take(10).find_map(|line| Kind::of_header(line.text())).unwrap_or(Kind::Part)
}
