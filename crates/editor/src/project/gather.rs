use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use ldraw::{Content, Document, FileKey, Layer, Library, title};

use super::{Home, Shelves, file_content, needed_files, users};
use crate::Copying;
use store::{Store, StoreError, all, zip};

/// A part and all files it needs in one file.
#[derive(Clone, Debug)]
pub struct Archive {
    /// A ZIP archive.
    pub content: Vec<u8>,
    /// How many files are in it.
    pub files: usize,
    /// Files that nobody has, each with one that needs it.
    pub missing: BTreeMap<String, String>,
}

/// Where pictures are in a layer.
const PICTURES: [&str; 4] = ["parts/textures", "p/textures", "textures", ""];

impl<S: Store> Shelves<S> {
    /// Reads the parts of a layer that a library only lists until now.
    pub async fn unread(&self, library: &Library, layer: Layer) -> Vec<(FileKey, Option<Document>)> {
        let files = library.files().filter(|file| file.layer == layer && file.path.ends_with(".dat"));
        self.documents(files.filter(|file| library.document(file).is_none()).cloned()).await
    }

    /// Reads many files at once. One that is gone comes without a content, and one that can't be read not at all.
    pub async fn documents(&self, files: impl IntoIterator<Item = FileKey>) -> Vec<(FileKey, Option<Document>)> {
        self.contents(files, |_, bytes| Document::read(bytes)).await
    }

    async fn contents<C>(
        &self,
        files: impl IntoIterator<Item = FileKey>,
        read: fn(&FileKey, &[u8]) -> C,
    ) -> Vec<(FileKey, Option<C>)> {
        all(files.into_iter().map(async |file| {
            let content = self.read(&file).await;
            let content = content.inspect_err(|error| tracing::warn!(%error, path = %file.path, "can't read a file"));
            match content {
                Ok(content) => Some((file.clone(), Some(read(&file, &content)))),
                Err(StoreError::Missing(_)) => Some((file, None)),
                Err(_) => None,
            }
        }))
        .await
        .into_iter()
        .flatten()
        .collect()
    }

    /// The titles of many files, for [`Library::list_titled`]. One that can't be read has an empty one.
    pub async fn titles(&self, files: impl IntoIterator<Item = FileKey>) -> Vec<(FileKey, Arc<str>)> {
        all(files.into_iter().map(async |file| {
            let content = self.read(&file).await.unwrap_or_default();
            let end = content.iter().position(|byte| matches!(byte, b'\r' | b'\n')).unwrap_or(content.len());
            let title = title(&Document::read(&content[..end])).into();
            (file, title)
        }))
        .await
    }

    /// Reads files, and all that they need and a library doesn't have yet, for [`Library::complete`].
    pub async fn load(&self, library: &Library, mut wanted: BTreeSet<FileKey>) -> Vec<(FileKey, Option<Content>)> {
        let mut library = library.clone();
        let mut loaded = Vec::new();
        while !wanted.is_empty() {
            let new = self.contents(wanted, Content::read).await;
            library.complete(new.iter().cloned());
            let parts = new.iter().filter_map(|(_, content)| match content {
                Some(Content::Part(part)) => Some(library.wanted_by(part)),
                _ => None,
            });
            wanted = parts.flatten().collect();
            loaded.extend(new);
        }
        loaded
    }

    /// A library with everything that a part needs.
    async fn completed(&self, library: &Library, part: &Document) -> Library {
        let mut completed = library.clone();
        completed.complete(self.load(library, library.wanted_by(part)).await);
        completed
    }

    /// Packs a part with everything it needs that isn't released. `library` knows the files that exist.
    pub async fn archive(&self, library: &Library, home: &Home, part: &Document) -> Archive {
        let library = self.completed(library, part).await;
        let mut needed = needed_files(home.name(), part, &library, |layer| layer != Layer::Official);
        let mut files = BTreeMap::from([(home.usual_path(), file_content(part))]);
        for (file, document) in &needed.files {
            files.entry(self.home(file).usual_path()).or_insert_with(|| file_content(document));
        }
        for picture in &needed.pictures {
            match self.picture(picture).await {
                Some((path, content)) => drop(files.insert(path, content)),
                None => drop(needed.missing.insert(picture.clone(), home.name().to_owned())),
            }
        }
        Archive { files: files.len(), content: zip(&files.into_iter().collect::<Vec<_>>()), missing: needed.missing }
    }

    /// A picture by its name, which may have folders of somebody's computer in front, and where it goes in an archive.
    async fn picture(&self, name: &str) -> Option<(String, Vec<u8>)> {
        let name = name.rsplit(['/', '\\']).next()?;
        for layer in [Layer::Beside, Layer::Project, Layer::Unofficial] {
            for folder in PICTURES {
                let file = FileKey::new(layer, format!("{folder}/{name}").trim_start_matches('/'));
                if let Ok(content) = self.read(&file).await {
                    return Some((format!("parts/textures/{name}"), content));
                }
            }
        }
        None
    }

    /// What has to be written to copy a part of the project to the unofficial library.
    pub async fn copies(&self, library: &Library, home: &Home, part: &Document, with: Copying) -> Vec<(Home, Vec<u8>)> {
        let library = self.completed(library, part).await;
        let in_project = |layer| matches!(layer, Layer::Project | Layer::Beside);
        let mut files = BTreeMap::from([(home.key(), part.clone())]);
        if with != Copying::Alone {
            files.extend(needed_files(home.name(), part, &library, in_project).files);
        }
        if with == Copying::WithRelated {
            files.extend(users(&library, home.layer, &home.key()));
        }
        let copy = |(file, document): (FileKey, Document)| {
            let from = if file == home.key() { home.clone() } else { self.home(&file) };
            (Home { layer: Layer::Unofficial, path: from.usual_path() }, file_content(&document))
        };
        files.into_iter().map(copy).collect()
    }

    /// Those of some files that are there with other content.
    pub async fn replaced<'a>(&self, files: &'a [(Home, Vec<u8>)]) -> Vec<&'a Home> {
        let there = all(files
            .iter()
            .map(async |(home, content)| self.read(&home.key()).await.is_ok_and(|there| there != *content)));
        files.iter().zip(there.await).filter_map(|((home, _), is_other)| is_other.then_some(home)).collect()
    }

    /// The place of a file as it is spelled there.
    pub fn home(&self, file: &FileKey) -> Home {
        Home { layer: file.layer, path: self.find(file).map_or_else(|| file.path.to_string(), |(_, path)| path) }
    }
}
