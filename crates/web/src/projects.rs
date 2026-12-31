//! Which folder is worked in, what is in it, and what changed there meanwhile.

use dioxus::prelude::{ReadableExt, WritableExt};
use editor::{Editor, Errand, News, Part, PartId, Recent, Settings, Shelves, command};
use futures_channel::oneshot;
use ldraw::{Content, Document, FileKey, Layer, Library};
use store::{Memory, Store, StoreError};
use web_sys::FileSystemDirectoryHandle;

use crate::app::{App, soon};
use crate::device::{self, remembered_folder};
use crate::folder::{Folder, Picked, Place};
use crate::{library, page, safety, window};

/// Where the browser's own storage has the projects.
const PROJECTS: &str = "projects";
/// What the names begin with under which it remembers folders of the device that are projects.
const PROJECT: &str = "project:";
/// Where it has own files of the unofficial library, which hide those of the pack.
const UNOFFICIAL: &str = "unofficial";
/// So many titles are read at once.
const MANY: usize = 1000;

impl App {
    /// Gets everything ready that needs time. The page can be used meanwhile.
    pub async fn start(mut self) {
        if let Ok(picked) = Shelves::with(Layer::Beside, Place::Picked(Picked), true).await {
            // Nobody finds them by their names unless they are open.
            self.shelves.write().append(&picked);
        }
        let mut usual = Vec::new();
        for layer in [Layer::Unofficial, Layer::Official] {
            let folder = remembered_folder(library_name(layer)).await;
            let is_there = match folder {
                Some(folder) => self.allow_again(&folder).await && self.use_library(layer, folder).await,
                None => false,
            };
            if !is_there {
                usual.push(layer);
            }
        }
        self.use_usual(&usual).await;
        let project = self.editor.peek().project.clone();
        self.use_project(&project).await;
        if self.shelves.peek().writable(Layer::Project).is_none() {
            self.use_project(&Settings::default().project).await;
        }
        self.starting.set(None);
        if !self.is_second {
            safety::offer(self).await;
            self.open_address().await;
            page::hear("opened", move |event: web_sys::CustomEvent| {
                soon(async move { self.open_given(&event.detail()).await });
            });
            device::take_opened();
        }
    }

    /// Where files are, once the page knows it.
    pub async fn places(mut self) -> Shelves<Place> {
        let started = self.starting.write().as_mut().map(|waiting| {
            let (tell, told) = oneshot::channel();
            waiting.push(tell);
            told
        });
        if let Some(started) = started {
            // Nobody tells anything: whoever waits goes on when the other end is gone.
            let _ = started.await;
        }
        self.shelves.peek().clone()
    }

    /// Opens the file that the address names, for example `?open=parts/3001.dat`.
    async fn open_address(self) {
        if let Some(name) = page::addressed("open") {
            self.open_reference(name).await;
        }
    }

    /// Puts places behind those that are there already.
    pub fn add(mut self, places: &Shelves<Place>) {
        let news = self.shelves.write().append(places);
        self.editor.write().note_news(&news);
    }

    /// Takes everything away from a layer.
    fn empty(mut self, layer: Layer) {
        self.shelves.write().clear(layer);
        self.editor.write().update_library(|library| library.clear(layer));
    }

    /// The names of all projects.
    pub async fn projects(self) -> Vec<String> {
        let mut names = device::all_remembered(PROJECT).await;
        if let Ok(own) = Folder::own(PROJECTS).await {
            names.extend(device::folders(&own.0).await.unwrap_or_default());
        }
        names.sort_unstable();
        names.dedup();
        names
    }

    /// Works in a project from now on. Its files are read, as somebody will want them. If it can't be used, everything
    /// stays as it is.
    pub async fn use_project(mut self, name: &str) {
        let folder = remembered_folder(&format!("{PROJECT}{name}")).await;
        let place = match &folder {
            Some(folder) if self.allow_again(folder).await => Place::Folder(Folder(folder.clone())),
            Some(_) => return,
            // What the first window doesn't keep isn't kept here either.
            None => match device::own(&format!("{PROJECTS}/{name}"), !self.is_second).await {
                Ok(folder) => Place::Folder(Folder(folder)),
                Err(error) => {
                    if !self.is_second {
                        self.fail(format!(
                            "This browser keeps no files here, so save copies of your parts: {}",
                            error.0
                        ));
                    }
                    memory()
                }
            },
        };
        if !self.show_project(name, place).await {
            return;
        }
        if !self.is_second {
            self.settings.with_mut(|settings| {
                name.clone_into(&mut settings.project);
                settings.note_recent(Recent::Project(name.to_owned()));
            });
        }
        // Elsewhere, and where the browser doesn't tell, it is looked when the window is used again.
        let _ = device::watch(folder.as_ref()).await;
        self.read_all(Layer::Project).await;
    }

    /// Lets the files of a place be the project. Says whether they are: it may be unreadable, or the user has chosen
    /// another project meanwhile.
    pub async fn show_project(mut self, name: &str, place: Place) -> bool {
        let before = self.editor.peek().project.clone();
        let place = Shelves::with(Layer::Project, place, true).await;
        let Some(place) = self.report_as(&format!("The project {name} can't be read"), place) else { return false };
        if self.editor.peek().project != before {
            return false;
        }
        self.empty(Layer::Project);
        name.clone_into(&mut self.editor.write().project);
        self.add(&place);
        true
    }

    /// Reads something for the library. If the places are others by then, it is read from those.
    pub async fn read<C: Into<Content>>(
        mut self,
        read: impl AsyncFn(&Shelves<Place>, &Library) -> Vec<(FileKey, Option<C>)>,
    ) {
        loop {
            let (shelves, library) = (self.shelves.peek().clone(), self.editor.peek().library().clone());
            let contents = read(&shelves, &library).await;
            if self.shelves.peek().is_same(&shelves) {
                if !contents.is_empty() {
                    self.editor.write().update_library(|library| library.complete(contents));
                }
                return;
            }
        }
    }

    /// Reads all parts of a layer that aren't read yet.
    async fn read_all(self, layer: Layer) {
        self.read(async |shelves, library| shelves.unread(library, layer).await).await;
    }

    /// Lets go of the project after asking about everything in it. Says whether to go on.
    async fn leave_project(mut self) -> bool {
        let in_project: Vec<PartId> = {
            let editor = self.editor.peek();
            let parts = editor.parts().iter().filter(|part| part.home().layer == Layer::Project);
            parts.map(Part::id).filter(|part| !self.is_reviewed(*part)).collect()
        };
        if in_project.is_empty() {
            return true;
        }
        if !self.settle(&in_project).await {
            return false;
        }
        let text = "Parts that stay open go into the other project when you save them.";
        let leave: fn(&mut Editor, PartId) =
            match self.ask("Close your parts?", text, &["Close them", "Keep them open", "Cancel"]).await {
                Some(0) => Editor::close,
                Some(1) => Editor::note_gone,
                _ => return false,
            };
        self.editor.with_mut(|editor| in_project.into_iter().for_each(|part| leave(editor, part)));
        true
    }

    /// Works in another project, after asking about this one.
    pub async fn switch_project(self, name: String) {
        if window::asks(self, || Errand::Project(name.clone())) {
            return;
        }
        self.places().await;
        if !self.leave_project().await {
            return;
        }
        let before = self.leave_review();
        self.use_project(&name).await;
        if self.editor.peek().project == name {
            self.say(format!("This is the project {name}"));
        } else if let Some(before) = before {
            self.use_project(&before).await;
        }
    }

    /// Begins a project. One that is there already can be used as well.
    pub async fn new_project(self, name: String) {
        if self.projects().await.contains(&name) {
            let title = format!("There is a project {name} already");
            let text = "Its files stay. You can go on in it or choose another name.";
            match self.ask(&title, text, &["Use it", "Another name", "Cancel"]).await {
                Some(0) => {}
                Some(1) => return self.run(command!("new-project")),
                _ => return,
            }
        }
        self.switch_project(name).await;
    }

    /// Gives the project another name. All files are copied before the old ones go.
    pub async fn rename_project(mut self, name: String) {
        self.places().await;
        let old = self.editor.peek().project.clone();
        if self.projects().await.contains(&name) {
            return self.fail(format!("There is a project {name} already"));
        }
        if self.review.peek().is_some() {
            return self.fail("End the review first");
        }
        if remembered_folder(&format!("{PROJECT}{old}")).await.is_some() {
            return self.fail("Rename the folder on your device and choose it again");
        }
        let Some(projects) = self.report(Folder::own(PROJECTS).await) else { return };
        let copied = async {
            let to = Folder::own(&format!("{PROJECTS}/{name}")).await?;
            for path in Folder::own(&format!("{PROJECTS}/{old}")).await?.list().await? {
                match projects.read(&format!("{old}/{path}")).await {
                    // Nobody wrote into it yet.
                    Err(StoreError::Missing(_)) => {}
                    content => to.write(&path, &content?).await?,
                }
            }
            Shelves::with(Layer::Project, Place::Folder(to), true).await
        };
        let copied = copied.await;
        let gone = if copied.is_ok() { &old } else { &name };
        if let Some(copied) = self.report_as("The project can't be renamed", copied) {
            self.shelves.write().clear(Layer::Project);
            name.clone_into(&mut self.editor.write().project);
            self.add(&copied);
            self.settings.with_mut(|settings| {
                settings.rename_project(&old, &name);
                settings.project.clone_from(&name);
            });
            self.say(format!("The project is {name} now"));
        }
        self.report(projects.remove(gone).await);
    }

    /// Lets the user choose a folder of the device for a layer.
    pub async fn choose_folder(self, layer: Layer) {
        if !device::can_pick_folders() {
            return self.fail("This browser can't use folders of your device. Your files are in its own storage");
        }
        let Some(Some(folder)) = self.report(device::pick_folder().await) else { return };
        if layer == Layer::Project {
            return self.work_in(folder).await;
        }
        if device::folder_in(&folder, "parts", false).await.is_err() {
            return self.fail(format!("There is no folder “parts” in “{}”", folder.name()));
        }
        device::remember(library_name(layer), &folder).await;
        self.places().await;
        self.use_library(layer, folder.clone()).await;
        // The unofficial library is usually a folder in the official one.
        if layer == Layer::Official
            && remembered_folder(library_name(Layer::Unofficial)).await.is_none()
            && let Ok(inner) = device::folder_in(&folder, "Unofficial", true).await
        {
            device::remember(library_name(Layer::Unofficial), &inner).await;
            self.use_library(Layer::Unofficial, inner).await;
        }
    }

    /// Works in a folder that somebody dropped, if that is what they want.
    pub async fn take_folder(self, folder: FileSystemDirectoryHandle) {
        let title = format!("Work in the folder “{}”?", folder.name());
        let text = "Its parts are your project then, and what you save goes into it.";
        if self.ask(&title, text, &["Work in it", "Cancel"]).await == Some(0) {
            if device::is_allowed(&folder, true).await {
                self.work_in(folder).await;
            } else {
                self.fail(format!("The browser doesn't allow the folder “{}”", folder.name()));
            }
        }
    }

    async fn work_in(self, folder: FileSystemDirectoryHandle) {
        let mut name = folder.name();
        if self.projects().await.contains(&name) && remembered_folder(&format!("{PROJECT}{name}")).await.is_none() {
            name = format!("{name} (folder)");
        }
        device::remember(&format!("{PROJECT}{name}"), &folder).await;
        self.switch_project(name).await;
    }

    /// Uses the libraries that come with the page again.
    pub async fn usual_libraries(self) {
        let layers = [Layer::Official, Layer::Unofficial];
        for layer in layers {
            device::forget(library_name(layer)).await;
            self.empty(layer);
        }
        self.use_usual(&layers).await;
    }

    /// Uses what comes with the page for some layers, and own files of the unofficial library in front of it.
    async fn use_usual(self, layers: &[Layer]) {
        if layers.contains(&Layer::Unofficial) {
            let own = Folder::own(UNOFFICIAL).await.map_or_else(|_| memory(), Place::Folder);
            if let Some(own) = self.report(Shelves::with(Layer::Unofficial, own, true).await) {
                self.add(&own);
                self.read_all(Layer::Unofficial).await;
            }
        }
        if !layers.is_empty() {
            library::open(self, layers).await;
        }
    }

    /// Uses a folder as a library, and reads the titles while somebody works already. Says whether it can be read.
    async fn use_library(mut self, layer: Layer, folder: FileSystemDirectoryHandle) -> bool {
        let folder = Shelves::with(layer, Place::Folder(Folder(folder)), layer == Layer::Unofficial).await;
        let Some(folder) = self.report(folder) else { return false };
        self.empty(layer);
        self.add(&folder);
        if layer == Layer::Official {
            library::use_colours(self).await;
        }
        let library = self.editor.peek().library().clone();
        let files = library.untitled().filter(|file| file.layer == layer && file.path.ends_with(".dat"));
        let files: Vec<FileKey> = files.cloned().collect();
        for files in files.chunks(MANY) {
            let titles = folder.titles(files.to_vec()).await;
            self.editor.write().update_library(|library| {
                for (file, title) in titles {
                    // It may be gone by now.
                    if library.title(&file).is_some() {
                        library.list_titled(file, title);
                    }
                }
            });
        }
        true
    }

    /// Looks what other programs did with the files, and with `rereads` also with those that nobody has opened. Says
    /// what it found, unless the places are others by then.
    pub async fn synchronise(mut self, rereads: bool) -> Option<String> {
        let (shelves, library) = (self.shelves.peek().clone(), self.editor.peek().library().clone());
        let news = shelves.look(rereads.then_some(&*library)).await;
        let unsaved = self.follow(&shelves).await?;
        if news != News::default() {
            self.editor.write().note_news(&news);
            self.read_all(Layer::Project).await;
        }
        let [new, gone] = [news.new.len(), news.gone.len()];
        Some(format!("{new} new, {gone} gone, {unsaved} open with changes that aren't saved"))
    }

    /// Lets the open parts say what their files say. Says how many have changes that aren't saved instead, or nothing
    /// if the places are others by then.
    pub async fn follow(self, shelves: &Shelves<Place>) -> Option<usize> {
        // The first window has the files of the open parts.
        let files = if self.is_second { Vec::new() } else { self.editor.peek().filed() };
        let changed = shelves.changed(files).await;
        self.shelves.peek().is_same(shelves).then(|| {
            let is_unsaved = |file, there: Option<&Document>| self.change(|editor| editor.note_file(file, there));
            changed.iter().filter(|(file, there)| is_unsaved(file, there.as_ref()) == Some(true)).count()
        })
    }
}

/// Under which name the folder of a library is remembered.
const fn library_name(layer: Layer) -> &'static str {
    match layer {
        Layer::Official => "official",
        _ => "unofficial",
    }
}

/// Files that are there until the page is closed.
pub fn memory() -> Place {
    Place::Memory(Memory::default())
}
