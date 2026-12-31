use std::sync::Arc;

use ldraw::{Document, Edit, FileKey, Kind, Layer, Spread};
use tools::Select;

use super::{Home, News, Renaming, Saving, check_name, difference, file_content, renamed};
use crate::history::History;
use crate::{Editor, Part, PartId, Problem, Step};

/// The file of an open part, and what it said the last time somebody looked.
#[derive(Clone, Debug)]
pub struct Filed {
    pub(crate) part: PartId,
    pub(crate) home: Home,
    /// Nothing if it was gone.
    pub(crate) known: Option<Document>,
}

/// What drafts are called: `draft-1.dat`, `draft-2.dat` and so on.
const DRAFT: &str = "draft-";

/// So many closed parts can be brought back.
const MOST_CLOSED: usize = 10;

/// Whether the program made up this name.
pub fn is_draft(name: &str) -> bool {
    let number = name.strip_prefix(DRAFT).and_then(|name| name.strip_suffix(".dat"));
    number.is_some_and(|number| number.parse::<u32>().is_ok())
}

impl Editor {
    /// Adds a part and shows it.
    pub(crate) fn add(&mut self, home: Home, is_saved: bool, document: Document) -> PartId {
        self.opened += 1;
        let id = PartId(self.opened);
        tracing::debug!(?id, lines = document.len(), is_saved, "opened a part");
        self.parts.push(Part::new(id, home, is_saved, document));
        self.show(id);
        self.publish(id);
        id
    }

    /// The open part of a file.
    pub fn find_open(&self, file: &FileKey) -> Option<PartId> {
        self.parts.iter().find(|part| part.file() == Some(file)).map(Part::id)
    }

    /// Opens a file and shows it. If it is open already, it stays as it is.
    pub fn open_at(&mut self, home: Home, document: Document) -> PartId {
        if let Some(open) = self.find_open(&home.key()) {
            self.show(open);
            return open;
        }
        self.add(home, true, document)
    }

    /// Adds a part that isn't in a file yet and shows it.
    pub fn create(&mut self, home: Home, document: Document) -> Result<PartId, Problem> {
        self.check_free(&home, None)?;
        Ok(self.add(home, false, document))
    }

    /// Whether no file of a library or a project has this name, except for a part's own one.
    fn check_free(&self, home: &Home, own: Option<&Home>) -> Result<(), Problem> {
        check_name(home.name())?;
        let (path, own) = (home.key().path, own.map(Home::key));
        let layers = [Layer::Beside, Layer::Project, Layer::Unofficial, Layer::Official];
        let is_taken = layers.iter().any(|layer| {
            let file = FileKey { layer: *layer, path: Arc::clone(&path) };
            self.find_open(&file).is_some() || own.as_ref() != Some(&file) && self.library().title(&file).is_some()
        });
        if is_taken { Err(Problem::NameTaken(home.name().to_owned())) } else { Ok(()) }
    }

    /// The first draft name that nobody uses.
    pub(crate) fn free_draft(&self) -> Option<Home> {
        let homes = (1..=1000).map(|number| Home::new(Layer::Project, Kind::Part, &format!("{DRAFT}{number}.dat")));
        homes.into_iter().find(|home| self.check_free(home, None).is_ok())
    }

    /// The first name like this one, with a number at its end, that nobody uses. It is in the project.
    pub(crate) fn free_beside(&self, home: &Home) -> Option<Home> {
        let stem = home.name().strip_suffix(".dat").unwrap_or(home.name());
        let homes = (2..=1000).map(|number| Home::new(Layer::Project, home.kind(), &format!("{stem}-{number}.dat")));
        homes.into_iter().find(|home| self.check_free(home, None).is_ok())
    }

    pub(crate) fn get_mut(&mut self, id: PartId) -> Result<&mut Part, Problem> {
        self.parts.iter_mut().find(|part| part.id() == id).ok_or(Problem::NoPart)
    }

    /// Lets the parts that use another one see what it says.
    pub(crate) fn publish(&mut self, id: PartId) {
        if let Some(part) = self.get(id) {
            let (file, document) = (part.home().key(), part.document().clone());
            // Views paint everything again after the library has changed.
            if self.library().content(&file) != Some(&document) {
                self.update_library(|library| library.insert(file, document));
            }
        }
    }

    /// Gives a part another name or place, as a step that can be undone. Its header follows, and its file as soon as it
    /// is saved. Open parts that refer to it follow at once; the others that do are in the answer, for [`Editor::refer`].
    pub fn rename(&mut self, id: PartId, home: Home) -> Result<Renaming, Problem> {
        let part = self.get(id).ok_or(Problem::NoPart)?;
        if home == *part.home() {
            return Ok(Renaming::default());
        }
        // Some systems take names that differ only in capitals for the same file.
        if home.key() == part.home().key() {
            return Err(Problem::OnlyCapitals);
        }
        let edit = renamed(part.document(), home.kind(), home.name());
        self.place_at(id, home, &edit)
    }

    /// Changes a part together with where its file is, as one step.
    fn place_at(&mut self, id: PartId, home: Home, edit: &Edit) -> Result<Renaming, Problem> {
        let part = self.get(id).ok_or(Problem::NoPart)?;
        let old = part.home().key();
        // An own version of a library's file may have its name.
        if home.key().path != old.path {
            self.check_free(&home, part.saved())?;
        }
        let part = self.get_mut(id)?;
        let document = part.document().apply(edit).map_or_else(|_| part.document().clone(), |new| new.document);
        part.let_go();
        part.move_to(home);
        part.change(document, part.selection().clone(), Step::New);
        Ok(self.note_moved(id, &old))
    }

    /// Lets others find a part where it is now, and no longer where it was.
    fn note_moved(&mut self, id: PartId, old: &FileKey) -> Renaming {
        // What is being written may refer to it, too.
        if let Some(active) = self.current().filter(|active| *active != id) {
            self.publish(active);
        }
        let Some(part) = self.get(id).filter(|part| part.file() != Some(old)) else { return Renaming::default() };
        // The file of another layer stays there and says what it said.
        let left = part.saved().filter(|saved| saved.key() == *old && saved.layer != part.home().layer);
        let left = left.and_then(|_| part.saved_document()).cloned();
        let path = part.home().key().path;
        let renaming = if left.is_none() { Renaming::new(self.library(), old, &path) } else { Renaming::default() };
        self.update_library(|library| match left {
            Some(document) => library.insert(old.clone(), document),
            None => library.remove(old),
        });
        self.publish(id);
        let open: Vec<_> = renaming.users.iter().filter_map(|user| self.find_open(user)).collect();
        for user in open {
            // One that can't be changed says itself that the file is missing.
            let _ = self.refer(user, &renaming);
        }
        renaming
    }

    /// Lets an open part refer to a file by its new name, as a step that can be undone.
    pub fn refer(&mut self, user: PartId, renaming: &Renaming) -> Result<(), Problem> {
        let edit = renaming.edit(self.get(user).ok_or(Problem::NoPart)?.document());
        if edit.is_empty() { Ok(()) } else { self.edit_part(user, &edit, Step::New) }
    }

    /// Takes back the last step of the shown part, or makes it again. Says whether there was one.
    pub(crate) fn travel(&mut self, go: fn(&mut History) -> bool) -> Result<bool, Problem> {
        let part = self.part_mut()?;
        let (id, old, went) = (part.id(), part.home().key(), part.travel(go));
        let home = part.history.home().clone();
        // Somebody else may have the name that it had then.
        if home.key() != old && self.check_free(&home, self.shown()?.saved()).is_ok() {
            self.part_mut()?.move_to(home);
            self.note_moved(id, &old);
        }
        Ok(went)
    }

    /// Lets a part be as its file, which can be undone.
    pub fn revert(&mut self, id: PartId) -> Result<(), Problem> {
        let part = self.get(id).ok_or(Problem::NoPart)?;
        let saved = part.saved().cloned().zip(part.saved_document().cloned());
        let (home, document) = saved.ok_or(Problem::Nothing("saved version"))?;
        self.place_at(id, home, &difference(part.document(), &document)).map(drop)
    }

    /// Opens a copy of a part under another name. The part itself stays as it is.
    pub fn copy_as(&mut self, id: PartId, home: Home) -> Result<PartId, Problem> {
        let document = self.get_mut(id)?.document().clone();
        let edit = renamed(&document, home.kind(), home.name());
        let document = document.apply(&edit).map(|applied| applied.document).unwrap_or(document);
        self.create(home, document)
    }

    /// Changes a part that isn't necessarily the one that is worked on.
    pub(crate) fn edit_part(&mut self, id: PartId, edit: &Edit, step: Step) -> Result<(), Problem> {
        let active = self.active;
        self.active = self.parts.iter().position(|part| part.id() == id).ok_or(Problem::NoPart)?;
        let result = self.edit(edit, Select::Same, step);
        if self.active != active {
            self.publish(id);
        }
        self.active = active;
        result
    }

    /// Lets a part say what another document says, as one step that can be undone.
    pub fn replace_document(&mut self, id: PartId, document: &Document) -> Result<(), Problem> {
        let edit = difference(self.get_mut(id)?.document(), document);
        self.edit_part(id, &edit, Step::New)
    }

    /// Puts the blocks of the shown part that begin with `0 !LPE INLINE` into the files they are made from, which are
    /// open then. A file that doesn't exist is made only if `makes_new` says so. Answers how many files changed, and
    /// the lines of the blocks that can't be read.
    pub fn update_subfiles(&mut self, makes_new: bool) -> Result<(usize, Vec<usize>), Problem> {
        let part = self.shown()?;
        let (id, layer) = (part.id(), part.home().layer);
        let layer = if layer == Layer::Official { Layer::Project } else { layer };
        let (files, wrong) = ldraw::spread(part.document(), self.library());
        let mut changed = 0;
        for Spread { path, document } in files {
            let path = if layer == Layer::Beside { path.rsplit('/').next().unwrap_or(&path).to_owned() } else { path };
            let home = Home { layer, path };
            let file = home.key();
            let known = self.library().document(&file).cloned();
            if known.as_ref() == Some(&document) {
                continue;
            }
            let open = self.find_open(&file);
            match open.or_else(|| known.map(|known| self.add(home.clone(), true, known))) {
                Some(open) => self.replace_document(open, &document)?,
                None if makes_new => drop(self.add(home, false, document)),
                None => continue,
            }
            changed += 1;
        }
        self.show(id);
        Ok((changed, wrong))
    }

    /// Closes a part, with everything in it that isn't saved. [`Editor::reopen`] brings it back.
    pub fn close(&mut self, id: PartId) {
        let Some(at) = self.parts.iter().position(|part| part.id() == id) else { return };
        let mut part = self.parts.remove(at);
        part.let_go();
        // What isn't saved is gone, so others don't see it any more either.
        let (file, saved) = (part.home().key(), part.saved().map(Home::key));
        let document = part.saved_document().cloned();
        self.update_library(|library| {
            library.remove(&file);
            if let (Some(saved), Some(document)) = (saved, document)
                && saved.layer != Layer::Beside
            {
                library.insert(saved, document);
            }
        });
        if at < self.active || self.active == self.parts.len() {
            self.active = self.active.saturating_sub(1);
        }
        if part.is_changed() {
            self.closed.push(part);
            let too_many = self.closed.len().saturating_sub(MOST_CLOSED);
            self.closed.drain(..too_many);
        }
    }

    /// Whether a part was closed with changes.
    pub fn can_reopen(&self) -> bool {
        !self.closed.is_empty()
    }

    /// Brings back the part that was closed last with changes, together with its past. If its file was opened again
    /// meanwhile, that one gets the changes.
    pub fn reopen(&mut self) -> Result<(), Problem> {
        let Some(part) = self.closed.pop() else { return Ok(()) };
        let id = part.id();
        if let Some(open) = part.file().and_then(|file| self.find_open(file)) {
            self.show(open);
            return self.replace_document(open, part.document());
        }
        self.parts.push(part);
        self.show(id);
        self.publish(id);
        Ok(())
    }

    /// Moves a part to another position among the open ones.
    pub fn move_part(&mut self, id: PartId, to: usize) {
        let shown = self.current();
        if let Some(at) = self.parts.iter().position(|part| part.id() == id) {
            let part = self.parts.remove(at);
            self.parts.insert(to.min(self.parts.len()), part);
        }
        self.active = self.parts.iter().position(|part| Some(part.id()) == shown).unwrap_or_default();
    }

    /// What has to be written so that the file of a part has what the part says now.
    pub fn saving(&self, id: PartId) -> Option<Saving> {
        let part = self.get(id)?;
        let known = part.saved().cloned().zip(part.saved_document().cloned());
        Some(Saving {
            part: id,
            home: part.home().clone(),
            document: part.settled().clone(),
            // In another layer it is a version of its own.
            known: known.filter(|(saved, _)| saved.layer == part.home().layer),
            replaced: Vec::new(),
        })
    }

    /// Notes that a part was written.
    pub fn note_written(&mut self, saving: &Saving) {
        self.note_saved(saving.part, saving.home.clone(), saving.document.clone());
    }

    /// Notes which file a part has, and what it says.
    pub fn note_saved(&mut self, id: PartId, home: Home, document: Document) {
        if let Ok(part) = self.get_mut(id) {
            part.note_saved(home, document);
        }
    }

    /// Notes that a part belongs to no file any more, so that all of it has to be saved.
    pub fn note_gone(&mut self, id: PartId) {
        if let Ok(part) = self.get_mut(id) {
            part.note_gone();
        }
    }

    /// The files of all open parts that anybody may change, for [`Shelves::changed`](super::Shelves::changed).
    pub fn filed(&self) -> Vec<Filed> {
        let filed = self.parts.iter().filter_map(|part| {
            let home = part.followed().filter(|home| home.layer != Layer::Official)?.clone();
            Some(Filed { part: part.id(), home, known: part.saved_document().cloned() })
        });
        filed.collect()
    }

    /// Takes what the file of a part says now, after another program may have changed it. A part with changes of its own
    /// keeps them, and saving asks what to do. Without a file it isn't saved, until the file comes back. Says whether
    /// something of the part isn't in the file. If the part was saved since somebody looked, the news is old and means
    /// nothing.
    pub fn note_file(&mut self, file: &Filed, there: Option<&Document>) -> Result<bool, Problem> {
        let part = self.get_mut(file.part)?;
        let is_same = match (part.saved_document(), &file.known) {
            (Some(now), Some(known)) => now.is_same(known),
            (now, known) => now.is_none() && known.is_none(),
        };
        if part.followed() != Some(&file.home) || !is_same {
            return Ok(false);
        }
        part.note_there(there.is_some());
        let Some((there, known)) = there.zip(part.saved_document()) else { return Ok(true) };
        if file_content(known) == file_content(there) {
            return Ok(part.is_changed());
        }
        if part.is_changed() {
            return Ok(true);
        }
        self.replace_document(file.part, there)?;
        let part = self.get_mut(file.part)?;
        part.note_saved(file.home.clone(), part.document().clone());
        Ok(false)
    }

    /// Notes what is new, gone or different in the folders. Open parts keep what they say.
    pub fn note_news(&mut self, news: &News) {
        let open: Vec<(FileKey, Document)> =
            self.parts.iter().map(|part| (part.home().key(), part.document().clone())).collect();
        self.update_library(|library| {
            news.gone.iter().for_each(|file| library.remove(file));
            news.new.iter().for_each(|(file, title)| library.list_titled(file.clone(), Arc::clone(title)));
            let known = news.rewritten.iter().cloned().chain(open);
            known.for_each(|(file, document)| library.insert(file, document));
        });
    }
}
