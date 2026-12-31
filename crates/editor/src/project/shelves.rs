use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::sync::Arc;

use futures_util::lock::{Mutex, OwnedMutexGuard};
use ldraw::{Document, FileKey, Layer, Library};

use super::{Filed, Home, Saved, Saving};
use store::{Store, StoreError, all};

/// Which [`Store`] has the files of which [`Layer`], and how their names are spelled there. A layer may have several,
/// for example an own folder in front of a pack.
///
/// A copy costs nothing and knows the same files as the original, whoever writes or looks. Whoever waits for files
/// takes one along, and goes on with the same stores if the layers get others meanwhile.
#[derive(Debug)]
pub struct Shelves<S>(Vec<Rc<Shelf<S>>>);

#[derive(Debug)]
struct Shelf<S> {
    layer: Layer,
    store: Rc<S>,
    is_writable: bool,
    files: RefCell<Files>,
    /// Whose turn it is to write a file. What is written last must be what somebody saved last, however long the store
    /// takes for each.
    turns: RefCell<BTreeMap<FileKey, Arc<Mutex<()>>>>,
}

/// Paths as others name them, and as they are spelled.
type Files = BTreeMap<FileKey, String>;

/// What is different after files were added or looked for again, for [`Editor::note_news`](crate::Editor::note_news).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct News {
    /// Files that weren't there before, with their titles as far as those are known.
    pub new: BTreeMap<FileKey, Arc<str>>,
    /// Files that are gone.
    pub gone: Vec<FileKey>,
    /// Files that say something else.
    pub rewritten: Vec<(FileKey, Document)>,
}

impl<S> Shelf<S> {
    /// Waits until nobody else writes these files.
    async fn turn(&self, files: BTreeSet<FileKey>) -> Vec<OwnedMutexGuard<()>> {
        let turns: Vec<Arc<Mutex<()>>> = {
            let mut turns = self.turns.borrow_mut();
            turns.retain(|_, turn| Arc::strong_count(turn) > 1);
            files.into_iter().map(|file| Arc::clone(turns.entry(file).or_default())).collect()
        };
        let mut guards = Vec::with_capacity(turns.len());
        // Always in the same order, so that nobody waits for each other.
        for turn in turns {
            guards.push(turn.lock_owned().await);
        }
        guards
    }
}

impl<S> Clone for Shelves<S> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<S> Default for Shelves<S> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<S> Shelves<S> {
    /// Takes all stores away from a layer.
    pub fn clear(&mut self, layer: Layer) {
        self.0.retain(|shelf| shelf.layer != layer);
    }

    /// Where a file is, and its path there.
    pub fn find(&self, file: &FileKey) -> Option<(Rc<S>, String)> {
        let mut shelves = self.0.iter().filter(|shelf| shelf.layer == file.layer);
        shelves.find_map(|shelf| Some((Rc::clone(&shelf.store), shelf.files.borrow().get(file)?.clone())))
    }

    /// Whether these are still the same stores.
    pub fn is_same(&self, other: &Self) -> bool {
        self.0.len() == other.0.len() && self.0.iter().zip(&other.0).all(|(one, other)| Rc::ptr_eq(one, other))
    }

    /// All stores with their layers.
    pub fn all(&self) -> impl Iterator<Item = (Layer, &S)> {
        self.0.iter().map(|shelf| (shelf.layer, &*shelf.store))
    }

    fn to_write(&self, layer: Layer) -> Option<&Shelf<S>> {
        self.0.iter().map(|shelf| &**shelf).find(|shelf| shelf.layer == layer && shelf.is_writable)
    }

    /// Where files of a layer can be written.
    pub fn writable(&self, layer: Layer) -> Option<&S> {
        self.to_write(layer).map(|shelf| &*shelf.store)
    }

    /// Notes that there is a file which nobody wrote or found here.
    pub fn note(&self, home: &Home) {
        if let Some(shelf) = self.to_write(home.layer) {
            shelf.files.borrow_mut().insert(home.key(), home.path.clone());
        }
    }
}

impl<S: Store> Shelves<S> {
    /// One store for a layer. When two names in it differ only in capitals, the first one counts.
    pub async fn with(layer: Layer, store: S, is_writable: bool) -> Result<Self, StoreError> {
        let files = RefCell::new(list(layer, &store).await?);
        Ok(Self(vec![Rc::new(Shelf { layer, store: Rc::new(store), is_writable, files, turns: RefCell::default() })]))
    }

    /// Adds stores behind those that are there already.
    pub fn append(&mut self, more: &Self) -> News {
        self.0.extend(more.0.iter().cloned());
        let mut news = News::default();
        for shelf in &more.0 {
            let title = |path: &String| shelf.store.title(path).unwrap_or_default();
            news.new.extend(shelf.files.borrow().iter().map(|(file, path)| (file.clone(), title(path))));
        }
        news
    }

    /// Looks again which files there are, wherever other programs may write, and what those say that a library has
    /// loaded. Places with single files have none that weren't chosen.
    pub async fn look(&self, inside: Option<&Library>) -> News {
        let mut news = News::default();
        for shelf in self.0.iter().filter(|shelf| shelf.is_writable && shelf.layer != Layer::Beside) {
            let before = shelf.files.borrow().clone();
            let files = match list(shelf.layer, &*shelf.store).await {
                Ok(files) => files,
                Err(error) => {
                    tracing::debug!(%error, "can't look into a folder");
                    continue;
                }
            };
            let new = files.keys().filter(|file| !before.contains_key(*file));
            news.new.extend(new.map(|file| (file.clone(), Arc::default())));
            // What was written while it looked may not be in the list.
            let known = shelf.files.replace(files).into_iter().filter(|(file, _)| !before.contains_key(file));
            shelf.files.borrow_mut().extend(known);
            // Another store of the layer may have it as well.
            news.gone.extend(before.into_keys().filter(|file| self.find(file).is_none()));
            if let Some(library) = inside {
                let loaded = library.contents().map(|(file, _)| file).filter(|file| file.layer == shelf.layer);
                let there = self.documents(loaded.cloned()).await.into_iter();
                let there = there.filter_map(|(file, there)| Some((file, there?)));
                news.rewritten.extend(there.filter(|(file, there)| library.document(file) != Some(there)));
            }
        }
        news
    }

    /// What the files of open parts say now, wherever that isn't what they said the last time, for
    /// [`Editor::note_file`](crate::Editor::note_file). Nothing if a file is gone.
    pub async fn changed(&self, files: Vec<Filed>) -> Vec<(Filed, Option<Document>)> {
        let contents = all(files.iter().map(async |file| self.read(&file.home.key()).await)).await;
        let there = files.into_iter().zip(contents).filter_map(|(file, content)| match content {
            Ok(content) => Some((file, Some(Document::read(&content)))),
            Err(StoreError::Missing(_)) => Some((file, None)),
            Err(error) => {
                tracing::debug!(%error, "can't look into the file of an open part");
                None
            }
        });
        there.filter(|(file, there)| *there != file.known).collect()
    }

    /// The content of a file.
    pub async fn read(&self, file: &FileKey) -> Result<Vec<u8>, StoreError> {
        let (store, path) = self.find(file).ok_or_else(|| StoreError::Missing(file.path.to_string()))?;
        store.read(&path).await
    }

    /// Creates or replaces a file of a layer. One that is there keeps its spelling.
    pub async fn write(&self, home: &Home, content: &[u8]) -> Result<(), StoreError> {
        let shelf = self.to_write(home.layer).ok_or_else(|| StoreError::Forbidden(home.path.clone()))?;
        let _turn = shelf.turn(BTreeSet::from([home.key()])).await;
        let known = shelf.files.borrow().get(&home.key()).cloned();
        shelf.store.write(known.as_ref().unwrap_or(&home.path), content).await?;
        shelf.files.borrow_mut().entry(home.key()).or_insert_with(|| home.path.clone());
        Ok(())
    }

    /// Writes a part into its file, see [`Saving::run`].
    pub async fn save(&self, saving: &Saving) -> Result<Saved, StoreError> {
        let shelf = self.to_write(saving.home.layer).ok_or_else(|| StoreError::Forbidden(saving.home.path.clone()))?;
        let _turn = shelf.turn(std::iter::once(&saving.home).chain(saving.old()).map(Home::key).collect()).await;
        let saved = saving.run(&*shelf.store).await?;
        if matches!(saved, Saved::Written) {
            if let Some(old) = saving.old() {
                shelf.files.borrow_mut().remove(&old.key());
            }
            self.note(&saving.home);
        }
        Ok(saved)
    }
}

async fn list<S: Store>(layer: Layer, store: &S) -> Result<Files, StoreError> {
    let mut files = Files::new();
    for path in store.list().await? {
        files.entry(FileKey::new(layer, &path)).or_insert(path);
    }
    Ok(files)
}
