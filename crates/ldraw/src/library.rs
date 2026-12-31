mod categories;
mod kind;
mod pattern;

use std::collections::BTreeSet;
use std::sync::{Arc, OnceLock};

use imbl::OrdMap;
use serde::{Deserialize, Serialize};

use crate::Document;
use crate::outline::Outline;
use crate::texture::{Picture, Pictures};

pub use categories::{Category, primitive_categories, reference_name};
pub use kind::Kind;
pub use pattern::Pattern;

/// Where files come from. When several places have a file of the same name, the first of these wins.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Layer {
    /// The folder of the part itself, if that is outside of all the others.
    Beside,
    /// The project that is open.
    Project,
    /// Parts that wait for their release.
    Unofficial,
    /// The released library.
    Official,
}

/// A file that others can refer to.
#[derive(Debug)]
pub struct Definition {
    document: Document,
    outline: OnceLock<Outline>,
}

impl Definition {
    /// Its text.
    pub const fn document(&self) -> &Document {
        &self.document
    }

    /// What it draws.
    pub fn outline(&self) -> &Outline {
        self.outline.get_or_init(|| Outline::new(&self.document))
    }
}

impl From<Document> for Definition {
    fn from(document: Document) -> Self {
        Self { document, outline: OnceLock::new() }
    }
}

/// A file name in one [`Layer`], in lower case and with `/` between folders.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct FileKey {
    /// Where it is.
    pub layer: Layer,
    /// The path from there.
    pub path: Arc<str>,
}

impl FileKey {
    /// Names a file by its path in any spelling.
    pub fn new(layer: Layer, path: &str) -> Self {
        Self { layer, path: normalized(path).into() }
    }

    /// Whether it is a picture and not a part.
    pub fn is_picture(&self) -> bool {
        self.path.ends_with(".png")
    }
}

pub(crate) fn normalized(path: &str) -> String {
    path.trim().to_lowercase().replace('\\', "/")
}

/// What a search for a file found.
#[derive(Clone, Debug)]
pub enum Found {
    /// The file.
    Here(FileKey, Arc<Definition>),
    /// It exists, but its content has to be loaded first.
    NotLoaded(FileKey),
    /// No layer has it.
    Missing,
}

/// All files that a part can refer to. It knows which files exist and their titles; their contents arrive when
/// somebody needs them. A copy costs nothing, as both share what is equal.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(from = "Sent", into = "Sent")]
pub struct Library {
    files: OrdMap<FileKey, File>,
    /// The pictures that textures refer to. Jobs don't get them.
    pub pictures: Pictures,
}

/// What is known about a file.
#[derive(Clone, Debug, Default)]
struct File {
    title: Arc<str>,
    content: Option<Arc<Definition>>,
}

impl From<Document> for File {
    fn from(document: Document) -> Self {
        Self { title: title(&document).into(), content: Some(Arc::new(document.into())) }
    }
}

/// What a file of a [`Library`] holds.
#[derive(Clone, Debug)]
pub enum Content {
    /// Lines.
    Part(Document),
    /// A picture. Nothing if it can't be read.
    Picture(Option<Arc<Picture>>),
}

impl Content {
    /// Reads a file.
    pub fn read(file: &FileKey, bytes: &[u8]) -> Self {
        if file.is_picture() {
            Self::Picture(Picture::read(bytes).map(Arc::new))
        } else {
            Self::Part(Document::read(bytes))
        }
    }
}

impl From<Document> for Content {
    fn from(document: Document) -> Self {
        Self::Part(document)
    }
}

/// What the first line of a part says it is.
pub fn title(document: &Document) -> &str {
    let first = document.line_at(0).map_or("", |line| line.text().trim());
    first.strip_prefix('0').filter(|rest| rest.starts_with(char::is_whitespace)).map_or("", str::trim)
}

/// A [`Library`] on its way to another program.
type Sent = Vec<(FileKey, Option<Document>)>;

impl From<Library> for Sent {
    fn from(library: Library) -> Self {
        let content = |file: File| file.content.map(|definition| definition.document.clone());
        library.files.into_iter().map(|(key, file)| (key, content(file))).collect()
    }
}

impl From<Sent> for Library {
    fn from(sent: Sent) -> Self {
        let file = |document: Option<Document>| document.map(File::from).unwrap_or_default();
        Self { files: sent.into_iter().map(|(key, document)| (key, file(document))).collect(), ..Self::default() }
    }
}

impl Library {
    /// The folders of a layer in which references are looked up.
    const FOLDERS: [&str; 3] = ["", "parts/", "p/"];

    /// Notes that a file or a picture exists.
    pub fn list(&mut self, file: FileKey) {
        self.list_titled(file, Arc::default());
    }

    /// Notes that a file or a picture exists and what its title is. A title and a content that are known already stay.
    pub fn list_titled(&mut self, file: FileKey, title: Arc<str>) {
        if file.is_picture() {
            return self.pictures.list(file);
        }
        let known = &mut self.files.entry(file).or_default().title;
        if known.is_empty() {
            *known = title;
        }
    }

    /// The files whose titles aren't known.
    pub fn untitled(&self) -> impl Iterator<Item = &FileKey> {
        self.files.iter().filter(|(_, known)| known.title.is_empty()).map(|(file, _)| file)
    }

    /// The title of a file, empty if it isn't known. Nothing if there is no such file.
    pub fn title(&self, file: &FileKey) -> Option<&str> {
        self.files.get(file).map(|file| &*file.title)
    }

    /// What a file says, if its content is loaded.
    pub fn document(&self, file: &FileKey) -> Option<&Document> {
        self.files.get(file)?.content.as_ref().map(|definition| &definition.document)
    }

    /// Adds or replaces the content of a file.
    pub fn insert(&mut self, file: FileKey, content: impl Into<Content>) {
        match content.into() {
            Content::Part(document) => drop(self.files.insert(file, document.into())),
            Content::Picture(picture) => self.pictures.insert(file, picture),
        }
    }

    /// Adds or replaces a file or a picture as it was read.
    pub fn fill(&mut self, file: FileKey, bytes: &[u8]) {
        let content = Content::read(&file, bytes);
        self.insert(file, content);
    }

    /// Adds the contents of files that were only listed until now, and forgets those that have none. Whatever else
    /// happened to a file meanwhile stays.
    pub fn complete<C: Into<Content>>(&mut self, loaded: impl IntoIterator<Item = (FileKey, Option<C>)>) {
        for (file, content) in loaded {
            let is_waiting = self.files.get(&file).is_some_and(|known| known.content.is_none());
            if is_waiting || self.pictures.is_waiting(&file) {
                match content {
                    Some(content) => self.insert(file, content),
                    None => self.remove(&file),
                }
            }
        }
    }

    /// Forgets a file.
    pub fn remove(&mut self, file: &FileKey) {
        self.files.remove(file);
        self.pictures.remove(file);
    }

    /// Forgets all files of a layer.
    pub fn clear(&mut self, layer: Layer) {
        self.files = std::mem::take(&mut self.files).into_iter().filter(|(file, _)| file.layer != layer).collect();
        self.pictures.clear(layer);
    }

    /// The same with only those files that a part and its files refer to.
    pub fn used_by(&self, document: &Document) -> Self {
        let mut used = Self::default();
        let mut open = vec![document.clone()];
        while let Some(document) = open.pop() {
            for reference in document.references() {
                match self.find(&reference.name) {
                    Found::Here(file, definition) if !used.files.contains_key(&file) => {
                        open.push(definition.document.clone());
                        used.files.insert(file, File { title: Arc::default(), content: Some(definition) });
                    }
                    Found::NotLoaded(file) => used.list(file),
                    _ => {}
                }
            }
        }
        used
    }

    /// The files whose content has to be loaded before a part is complete, as far as that is known already.
    pub fn wanted_by(&self, document: &Document) -> BTreeSet<FileKey> {
        let used = self.used_by(document);
        let inside = used.files.values().filter_map(|known| known.content.as_ref());
        let inside = inside.flat_map(|file| self.pictures.wanted_by(file.document()));
        let mut pictures: BTreeSet<_> = inside.collect();
        pictures.extend(self.pictures.wanted_by(document));
        let files = used.files.into_iter().filter_map(|(file, known)| known.content.is_none().then_some(file));
        files.chain(pictures).collect()
    }

    /// All files that exist, by layer and path.
    pub fn files(&self) -> impl Iterator<Item = &FileKey> {
        self.files.keys()
    }

    /// What a file says, if that is loaded.
    pub fn content(&self, file: &FileKey) -> Option<&Document> {
        self.files.get(file)?.content.as_deref().map(Definition::document)
    }

    /// The files with their titles in whose name or title a [`Pattern`] occurs. What is no pattern counts as words. The
    /// best fits come first: files whose name or title is or begins with what was typed, and at the end what only
    /// others use.
    pub fn search(&self, wanted: &str) -> Vec<(&FileKey, &str)> {
        let pattern = Pattern::new(wanted).unwrap_or_else(|| Pattern::plain(wanted));
        let fits = |file: &FileKey, title: &str| pattern.finds(&format!("{} {title}", file.path));
        let wanted = wanted.to_lowercase();
        let words: Vec<&str> = wanted.split_whitespace().collect();
        let mut found: Vec<(&FileKey, &str)> = self
            .files
            .iter()
            .map(|(file, known)| (file, &*known.title))
            .filter(|(file, title)| fits(file, title))
            .collect();
        let phrase = words.join(" ");
        found.sort_by_cached_key(|(file, title)| {
            let name = file.path.rsplit('/').next().unwrap_or_default();
            let words: Vec<&str> = title.split_whitespace().collect();
            let title = words.join(" ").to_lowercase();
            let begins = [name.strip_suffix(".dat").unwrap_or(name), &title].map(|text| text.strip_prefix(&*phrase));
            let rest = begins.iter().flatten().map(|rest| if rest.is_empty() { 0 } else { 1 }).min();
            (title.starts_with(['~', '=', '_']), rest.unwrap_or(2))
        });
        found
    }

    /// The files whose content is loaded.
    pub fn contents(&self) -> impl Iterator<Item = (&FileKey, &Arc<Definition>)> {
        self.files.iter().filter_map(|(file, known)| Some((file, known.content.as_ref()?)))
    }

    /// Finds the file that a reference names.
    pub fn find(&self, name: &str) -> Found {
        let name = normalized(name);
        for layer in [Layer::Beside, Layer::Project, Layer::Unofficial, Layer::Official] {
            for folder in Self::FOLDERS {
                // Authors also keep a subpart right beside its part, without the folder `s`.
                for name in std::iter::once(&*name).chain(name.strip_prefix("s/")) {
                    let file = FileKey { layer, path: format!("{folder}{name}").into() };
                    match self.files.get(&file).map(|known| &known.content) {
                        Some(Some(definition)) => return Found::Here(file, definition.clone()),
                        Some(None) => return Found::NotLoaded(file),
                        None => {}
                    }
                }
            }
        }
        Found::Missing
    }
}
